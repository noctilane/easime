//! Wayland clipboard watcher using `ext-data-control-v1`.
//!
//! Only binds a data device when clipboard history is enabled in settings.
//! Offers carrying password-manager hints (`x-kde-passwordManagerHint` etc.) or
//! without plain text are destroyed immediately without calling `receive`.
//! Reading from the transfer pipe happens on a short-lived background thread
//! with a bounded size and deadline so a stalled source client can never block
//! typing on the input thread.

use crate::app::App;
use crate::control;
use crate::log;
use crate::protocol::data_control::ext_data_control_device_v1::{self, ExtDataControlDeviceV1};
use crate::protocol::data_control::ext_data_control_manager_v1::ExtDataControlManagerV1;
use crate::protocol::data_control::ext_data_control_offer_v1::{self, ExtDataControlOfferV1};
use ime_session::clipboard::{MAX_CLIPBOARD_ITEM_BYTES, preferred_text_mime_with_policy};
use rustix::event::{PollFd, PollFlags, poll};
use rustix::pipe::{PipeFlags, pipe_with};
use rustix::time::Timespec;
use std::collections::HashMap;
use std::io::Read;
use std::os::fd::{AsFd, OwnedFd};
use std::time::{Duration, Instant};
use wayland_client::backend::ObjectId;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, event_created_child};

/// Maximum time to wait for a source client to send clipboard bytes.
const READ_DEADLINE: Duration = Duration::from_secs(2);

/// Tracks the compositor's `ext_data_control_v1` objects and active offers.
pub(crate) struct ClipboardWatcher {
    manager: Option<ExtDataControlManagerV1>,
    seat: Option<WlSeat>,
    device: Option<ExtDataControlDeviceV1>,
    /// MIME types advertised for offers that have not yet been assigned to a
    /// selection event.
    pending_mimes: HashMap<ObjectId, Vec<String>>,
    /// The current regular clipboard selection offer (destroyed when replaced).
    selection_offer: Option<ExtDataControlOfferV1>,
    enabled: bool,
    paused: bool,
    exclude_password_hints: bool,
}

impl Default for ClipboardWatcher {
    fn default() -> Self {
        Self {
            manager: None,
            seat: None,
            device: None,
            pending_mimes: HashMap::new(),
            selection_offer: None,
            enabled: false,
            paused: false,
            exclude_password_hints: true,
        }
    }
}

impl ClipboardWatcher {
    pub fn set_manager(&mut self, manager: ExtDataControlManagerV1, qh: &QueueHandle<App>) {
        self.manager = Some(manager);
        self.sync_device(qh);
    }

    pub fn set_seat(&mut self, seat: WlSeat, qh: &QueueHandle<App>) {
        self.seat = Some(seat);
        self.sync_device(qh);
    }

    pub fn set_enabled(&mut self, enabled: bool, qh: &QueueHandle<App>) {
        if self.enabled == enabled {
            return;
        }
        self.enabled = enabled;
        self.sync_device(qh);
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    pub fn set_exclude_password_hints(&mut self, exclude: bool) {
        self.exclude_password_hints = exclude;
    }

    fn sync_device(&mut self, qh: &QueueHandle<App>) {
        if self.enabled {
            if self.device.is_none()
                && let (Some(manager), Some(seat)) = (&self.manager, &self.seat)
            {
                let device = manager.get_data_device(seat, qh, ());
                self.device = Some(device);
                log!("bound ext_data_control_device_v1");
            }
        } else {
            self.destroy_device();
        }
    }

    fn destroy_device(&mut self) {
        if let Some(offer) = self.selection_offer.take() {
            offer.destroy();
        }
        self.pending_mimes.clear();
        if let Some(device) = self.device.take() {
            device.destroy();
            log!("destroyed ext_data_control_device_v1");
        }
    }

    fn on_data_offer(&mut self, offer: &ExtDataControlOfferV1) {
        self.pending_mimes.insert(offer.id(), Vec::new());
    }

    fn on_offer_mime(&mut self, offer: &ExtDataControlOfferV1, mime: String) {
        if let Some(list) = self.pending_mimes.get_mut(&offer.id()) {
            list.push(mime);
        }
    }

    fn on_primary_selection(&mut self, offer: Option<ExtDataControlOfferV1>) {
        if let Some(offer) = offer {
            self.pending_mimes.remove(&offer.id());
            offer.destroy();
        }
    }

    fn on_selection(&mut self, offer: Option<ExtDataControlOfferV1>, conn: &Connection) {
        if let Some(previous) = self.selection_offer.take() {
            previous.destroy();
        }
        let Some(offer) = offer else {
            return;
        };
        let mimes = self.pending_mimes.remove(&offer.id()).unwrap_or_default();
        if !self.enabled || self.paused {
            offer.destroy();
            return;
        }
        let refs: Vec<&str> = mimes.iter().map(String::as_str).collect();
        let Some(mime) = preferred_text_mime_with_policy(&refs, self.exclude_password_hints) else {
            offer.destroy();
            return;
        };
        self.selection_offer = Some(offer.clone());
        let Ok((read_fd, write_fd)) = pipe_with(PipeFlags::CLOEXEC | PipeFlags::NONBLOCK) else {
            log!("clipboard pipe creation failed");
            return;
        };
        offer.receive(mime.to_owned(), write_fd.as_fd());
        drop(write_fd);
        // Push the receive request out promptly so the source writes before the
        // reader deadline expires.
        let _ = conn.flush();
        spawn_pipe_reader(read_fd, mimes);
    }

    fn on_finished(&mut self) {
        self.destroy_device();
    }
}

fn spawn_pipe_reader(read_fd: OwnedFd, mimes: Vec<String>) {
    std::thread::spawn(move || {
        let mut file = std::fs::File::from(read_fd);
        let mut buf = Vec::new();
        let mut chunk = [0u8; 8192];
        let deadline = Instant::now() + READ_DEADLINE;
        loop {
            let now = Instant::now();
            if now >= deadline {
                return;
            }
            let remaining = (deadline - now).min(Duration::from_millis(200));
            let timeout = Timespec {
                tv_sec: remaining.as_secs() as _,
                tv_nsec: remaining.subsec_nanos() as _,
            };
            let mut fds = [PollFd::new(&file, PollFlags::IN)];
            match poll(&mut fds, Some(&timeout)) {
                Ok(0) => continue,
                Ok(_) => {}
                Err(_) => return,
            }
            match file.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    if buf.len() + n > MAX_CLIPBOARD_ITEM_BYTES {
                        return;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
                Err(_) => return,
            }
        }
        if buf.is_empty() {
            return;
        }
        let Ok(text) = String::from_utf8(buf) else {
            return;
        };
        control::send(control::Command::ClipboardCaptured { text, mimes });
    });
}

impl Dispatch<ExtDataControlManagerV1, ()> for App {
    fn event(
        _: &mut Self,
        _: &ExtDataControlManagerV1,
        _: <ExtDataControlManagerV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlSeat, ()> for App {
    fn event(
        _: &mut Self,
        _: &WlSeat,
        _: <WlSeat as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtDataControlDeviceV1, ()> for App {
    fn event(
        app: &mut Self,
        _: &ExtDataControlDeviceV1,
        event: ext_data_control_device_v1::Event,
        _: &(),
        conn: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_data_control_device_v1::Event::DataOffer { id } => {
                app.clipboard_watcher.on_data_offer(&id);
            }
            ext_data_control_device_v1::Event::Selection { id } => {
                app.clipboard_watcher.on_selection(id, conn);
            }
            ext_data_control_device_v1::Event::PrimarySelection { id } => {
                app.clipboard_watcher.on_primary_selection(id);
            }
            ext_data_control_device_v1::Event::Finished => {
                app.clipboard_watcher.on_finished();
            }
        }
    }

    event_created_child!(App, ExtDataControlDeviceV1, [
        ext_data_control_device_v1::EVT_DATA_OFFER_OPCODE => (ExtDataControlOfferV1, ()),
    ]);
}

impl Dispatch<ExtDataControlOfferV1, ()> for App {
    fn event(
        app: &mut Self,
        offer: &ExtDataControlOfferV1,
        event: ext_data_control_offer_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_data_control_offer_v1::Event::Offer { mime_type } => {
                app.clipboard_watcher.on_offer_mime(offer, mime_type);
            }
        }
    }
}
