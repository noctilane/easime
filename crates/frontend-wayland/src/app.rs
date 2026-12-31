//! The input method client: talks `zwp_input_method_v1` with KWin.
//!
//! Flow (see the protocol XML for details):
//! 1. KWin sends `activate` when a text field gets focus, handing us a
//!    `zwp_input_method_context_v1`.
//! 2. We `grab_keyboard`, so every key goes to us first.
//! 3. For each key we either consume it (engine composes, we send
//!    `commit_string` / `preedit_string`) or forward it back with `key`.
//!
//! **OS-specific: Linux/Wayland.** The protocol, the keyboard grab, the keymap and our own
//! key repeat live here. What decides what happens to a key (the engines, the
//! language cycle, the switch key) is shared, in `ime-session`. See
//! `docs/platforms.md` for what another OS has to provide instead.

use crate::clipboard::ClipboardWatcher;
use crate::control;
use crate::log;
use crate::log_key;
use crate::panel::Panel;
use crate::protocol::client::zwp_input_method_context_v1::{self, ZwpInputMethodContextV1};
use crate::protocol::client::zwp_input_method_v1::{self, ZwpInputMethodV1};
use crate::protocol::client::zwp_input_panel_surface_v1::ZwpInputPanelSurfaceV1;
use crate::protocol::client::zwp_input_panel_v1::ZwpInputPanelV1;
use crate::protocol::data_control::ext_data_control_manager_v1::ExtDataControlManagerV1;
use crate::repeat::RepeatInfo;
use crate::timer::Timer;
use crate::translate::{
    KEY_BACKSPACE, KEY_CAPS_LOCK, KEY_CONTROL_R, KEY_DELETE, KEY_DOWN, KEY_ESCAPE, KEY_F9,
    KEY_KP_ENTER, KEY_PAGE_DOWN, KEY_PAGE_UP, KEY_RETURN, KEY_SPACE, KEY_UP, case_from_shift,
    is_modifier_keysym, toggle_role, translate,
};
use crate::watch::ConfigWatcher;
use easime_config::{Config, Shortcuts};
use ime_core::{EngineOutput, Key, KeyEvent, Language, Modifiers};
use ime_session::clipboard::{ClipboardHistory, ClipboardPopup, ClipboardStrings, PopupAction};
use ime_session::{Decision, Dictionaries, Held, Session, ToggleTracker};
use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::Errno;
use std::collections::HashMap;
use std::error::Error;
use std::fs::File;
use std::io::ErrorKind;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;
use wayland_client::backend::WaylandError;
use wayland_client::globals::{GlobalList, GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_keyboard::{self, KeyState, KeymapFormat, WlKeyboard};
use wayland_client::protocol::wl_output::{self, WlOutput};
use wayland_client::protocol::wl_region::WlRegion;
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::protocol::wl_shm::WlShm;
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_surface::{self, WlSurface};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, event_created_child,
};
use xkbcommon::xkb;

/// Preedit style value for "underline" (see text-input-v1 `preedit_style`).
const PREEDIT_STYLE_UNDERLINE: u32 = 5;

/// evdev keycodes are offset by 8 in XKB.
const EVDEV_OFFSET: u32 = 8;

/// Upper bound on repeats replayed after one timer wakeup.
const MAX_REPEATS_PER_WAKEUP: u64 = 8;

/// Who is told when the active language changes (the tray icon).
type LanguageObserver = Box<dyn Fn(Language, &[Language]) + Send + Sync>;

static LANGUAGE_OBSERVER: OnceLock<LanguageObserver> = OnceLock::new();

/// Ask to be told the active language and the cycle it belongs to: once when
/// the input method starts serving, and every time the language changes (the
/// switch key, new settings). Called on the input thread, so it must return
/// quickly; do not block in it. One observer per process: returns `false` and
/// keeps the first if one is already set.
pub fn observe_language(observer: impl Fn(Language, &[Language]) + Send + Sync + 'static) -> bool {
    LANGUAGE_OBSERVER.set(Box::new(observer)).is_ok()
}

fn notify_language(session: &Session) {
    if let Some(observer) = LANGUAGE_OBSERVER.get() {
        observer(session.language(), session.cycle());
    }
}

/// What happened to a key. `Repeated` (wl_keyboard key state 2, since
/// version 10) is sent by KWin when it repeats keys on the client's behalf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyAction {
    Pressed,
    Released,
    Repeated,
}

impl KeyAction {
    fn from_wire(state: WEnum<KeyState>) -> Option<Self> {
        match state {
            WEnum::Value(KeyState::Pressed) => Some(Self::Pressed),
            WEnum::Value(KeyState::Released) => Some(Self::Released),
            // wl_keyboard v10 `repeated`.
            WEnum::Value(KeyState::Repeated) => Some(Self::Repeated),
            // Defensive: the same value as raw wire data.
            WEnum::Unknown(2) => Some(Self::Repeated),
            _ => None,
        }
    }
}

struct Xkb {
    keymap: xkb::Keymap,
    state: xkb::State,
}

/// A key whose press we consumed, so its release must be dropped too.
#[derive(Debug, Clone, Copy)]
struct Swallowed {
    /// The engine input to replay when the key repeats. `None` for keys that
    /// must not repeat (the language toggle).
    event: Option<KeyEvent>,
    /// Serial and time of the original press, reused if the key is later
    /// handed over to the application.
    serial: u32,
    time: u32,
}

pub(crate) struct App {
    /// The engines, the active language and the rules around them (shared by
    /// every frontend, in `ime-session`).
    session: Session,
    context: Option<ZwpInputMethodContextV1>,
    keyboard: Option<WlKeyboard>,
    /// Serial of the latest `commit_state`, used for text requests.
    commit_serial: u32,
    xkb_context: xkb::Context,
    xkb: Option<Xkb>,
    swallowed: HashMap<u32, Swallowed>,
    /// From `wl_keyboard.repeat_info`.
    repeat_info: RepeatInfo,
    /// The consumed key our own timer is currently repeating.
    repeating: Option<u32>,
    /// The switch key. The key is the evdev code; the token is what forwarding
    /// a held-back press to the application needs: its serial and time.
    toggle: ToggleTracker<u32, (u32, u32)>,
    shortcuts: Shortcuts,
    /// The right Ctrl key (evdev code) while it is down and nothing else has
    /// been pressed since: released like that, it is a tap and means Hanja.
    hanja_tap: Option<u32>,
    /// Fires when a consumed key should repeat.
    timer: Timer,
    /// Where settings are re-read from when the file changes, if watched.
    settings: Option<Settings>,
    /// The language indicator box; `None` if the compositor cannot show it.
    panel: Option<Panel>,
    outputs: HashMap<u32, WlOutput>,
    indicator: IndicatorSettings,
    /// Fires when the indicator box has been shown long enough.
    indicator_timer: Timer,
    candidates_visible: bool,
    /// The candidates on the screen are offered while typing (Chinese), not a
    /// conversion the user asked for.
    candidates_while_typing: bool,
    notice_visible: bool,
    qh: QueueHandle<App>,
    clipboard_enabled: bool,
    clipboard: ClipboardHistory,
    clipboard_popup: ClipboardPopup,
    pub(crate) clipboard_watcher: ClipboardWatcher,
    clipboard_visible: bool,
    clipboard_strings: ClipboardStrings,
}

/// The `[appearance]` settings the indicator box needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct IndicatorSettings {
    enabled: bool,
    duration: Duration,
    hide_on_type: bool,
}

impl IndicatorSettings {
    fn from_config(config: &Config) -> Self {
        Self {
            enabled: config.appearance.indicator_box,
            duration: Duration::from_millis(u64::from(config.appearance.indicator_ms)),
            hide_on_type: config.appearance.hide_indicator_on_type,
        }
    }
}

/// A settings file we reload when it changes.
struct Settings {
    path: PathBuf,
    watcher: ConfigWatcher,
}

impl App {
    fn new(
        config: &Config,
        dictionary: Dictionaries,
        learning_path: Option<PathBuf>,
        qh: QueueHandle<App>,
    ) -> std::io::Result<Self> {
        crate::log::set_debug_key_log(config.general.debug_key_log);
        let session = Session::with_system_languages_and_learning(
            config,
            dictionary,
            Box::new(|message| log!("{message}")),
            &easime_config::system_languages(),
            learning_path,
        );
        let tags = easime_config::system_language_tags();
        let locale = tags.first().map(String::as_str).unwrap_or("en");
        let mut clipboard = ClipboardHistory::with_limit(config.clipboard.clamped_max_items());
        clipboard.set_exclude_password_hints(config.clipboard.exclude_password_hints);
        let mut clipboard_watcher = ClipboardWatcher::default();
        clipboard_watcher.set_exclude_password_hints(config.clipboard.exclude_password_hints);
        Ok(Self {
            session,
            context: None,
            keyboard: None,
            commit_serial: 0,
            xkb_context: xkb::Context::new(xkb::CONTEXT_NO_FLAGS),
            xkb: None,
            swallowed: HashMap::new(),
            repeat_info: RepeatInfo::default(),
            repeating: None,
            toggle: ToggleTracker::with_setting(config.shortcuts.toggle_key),
            shortcuts: config.shortcuts.clone(),
            hanja_tap: None,
            timer: Timer::new()?,
            settings: None,
            panel: None,
            outputs: HashMap::new(),
            indicator: IndicatorSettings::from_config(config),
            indicator_timer: Timer::new()?,
            candidates_visible: false,
            candidates_while_typing: false,
            notice_visible: false,
            qh,
            clipboard_enabled: config.clipboard.enabled,
            clipboard,
            clipboard_popup: ClipboardPopup::new(),
            clipboard_watcher,
            clipboard_visible: false,
            clipboard_strings: ClipboardStrings::for_locale(locale),
        })
    }

    /// Switch to new settings while running. Text in progress is committed
    /// first only when engines rebuild, and the current language is kept if it
    /// is still enabled.
    fn apply_config(&mut self, config: &Config) {
        log!("applying new settings");
        crate::log::set_debug_key_log(config.general.debug_key_log);
        self.toggle.set_setting(config.shortcuts.toggle_key);
        self.shortcuts = config.shortcuts.clone();
        if !self.shortcuts.right_ctrl_hanja {
            self.hanja_tap = None;
        }
        if let Some(panel) = &mut self.panel {
            panel.set_appearance(
                config.appearance.theme,
                config.appearance.indicator_size,
                config.appearance.candidate_scale,
            );
        }
        self.set_indicator(IndicatorSettings::from_config(config));
        self.clipboard
            .set_max_items(config.clipboard.clamped_max_items());
        self.clipboard
            .set_exclude_password_hints(config.clipboard.exclude_password_hints);
        self.clipboard_watcher
            .set_exclude_password_hints(config.clipboard.exclude_password_hints);
        self.set_clipboard_enabled(config.clipboard.enabled);
        if let Some(leftover) = self.session.apply_config(config) {
            self.stop_repeat();
            if self.clipboard_popup.is_open() {
                self.clipboard_popup.apply_search_composition(&leftover, "");
                self.render_clipboard();
            } else {
                self.apply(EngineOutput {
                    commit: leftover,
                    ..EngineOutput::default()
                });
            }
        }
        notify_language(&self.session);
    }

    fn set_clipboard_enabled(&mut self, enabled: bool) {
        if self.clipboard_enabled == enabled {
            return;
        }
        self.clipboard_enabled = enabled;
        self.clipboard_watcher.set_enabled(enabled, &self.qh);
        if !enabled {
            self.close_clipboard();
            self.clipboard.clear();
            self.clipboard.set_paused(false);
            self.clipboard_watcher.set_paused(false);
        }
    }

    /// Take new indicator settings: turning it off hides a visible box.
    fn set_indicator(&mut self, settings: IndicatorSettings) {
        self.indicator = settings;
        if !settings.enabled {
            self.hide_indicator();
        } else if let Some(panel) = &mut self.panel {
            panel.prepare();
        }
    }

    /// Flash the box for the current language next to the text cursor, if
    /// that is enabled, possible, and a text field has focus.
    fn show_indicator(&mut self) {
        if !self.indicator.enabled
            || self.context.is_none()
            || self.candidates_visible
            || self.notice_visible
            || self.clipboard_visible
        {
            return;
        }
        let Some(panel) = &mut self.panel else {
            return;
        };
        panel.show(self.session.language());
        // A zero duration would disarm the timer; show it for a moment anyway.
        let duration = self.indicator.duration.max(Duration::from_millis(1));
        if self.indicator_timer.arm(duration, Duration::ZERO).is_err() {
            // Without a timer the box could never go away.
            panel.hide();
        }
    }

    fn hide_indicator(&mut self) {
        let _ = self.indicator_timer.disarm();
        if !self.candidates_visible
            && !self.notice_visible
            && !self.clipboard_visible
            && let Some(panel) = &mut self.panel
        {
            panel.hide();
        }
    }

    fn open_clipboard(&mut self) {
        if !self.clipboard_enabled || self.context.is_none() {
            return;
        }
        if !self.panel.as_ref().is_some_and(Panel::can_show_candidates) {
            return;
        }
        // Finish any active typing composition first so nothing is lost when
        // opening the clipboard popup.
        self.stop_repeat();
        self.hanja_tap = None;
        let leftover = self.session.flush();
        self.candidates_visible = false;
        self.notice_visible = false;
        self.apply(EngineOutput {
            commit: leftover,
            ..EngineOutput::default()
        });
        let _ = self.indicator_timer.disarm();
        self.clipboard_popup.open();
        self.clipboard_visible = true;
        self.render_clipboard();
    }

    fn close_clipboard(&mut self) {
        if !self.clipboard_popup.is_open() && !self.clipboard_visible {
            return;
        }
        self.clipboard_popup.close();
        self.clipboard_visible = false;
        self.session.reset();
        if !self.candidates_visible
            && !self.notice_visible
            && let Some(panel) = &mut self.panel
        {
            panel.hide();
        }
    }

    fn toggle_clipboard(&mut self) {
        if self.clipboard_popup.is_open() {
            self.close_clipboard();
        } else {
            self.open_clipboard();
        }
    }

    fn toggle_clipboard_pause(&mut self) {
        let paused = self.clipboard.toggle_paused();
        self.clipboard_watcher.set_paused(paused);
        if self.clipboard_popup.is_open() {
            self.render_clipboard();
        }
    }

    fn clear_clipboard(&mut self) {
        self.clipboard.clear();
        self.clipboard_popup.clamp_selection(&self.clipboard);
        if self.clipboard_popup.is_open() {
            self.render_clipboard();
        }
    }

    fn render_clipboard(&mut self) {
        let items: Vec<String> = self
            .clipboard
            .filtered(self.clipboard_popup.query())
            .into_iter()
            .map(|(_, text)| text.to_owned())
            .collect();
        let language = self.session.language();
        let shown = self.panel.as_mut().is_some_and(|panel| {
            panel.show_clipboard(
                &items,
                self.clipboard_popup.selected(),
                self.clipboard_popup.query(),
                self.clipboard_popup.composing(),
                self.clipboard.is_paused(),
                &self.clipboard_strings,
                language,
            )
        });
        if !shown {
            self.close_clipboard();
        }
    }

    /// The indicator timer fired.
    fn on_indicator_timer(&mut self) {
        if self.indicator_timer.take_expirations().unwrap_or(0) > 0 {
            self.hide_indicator();
        }
    }

    /// The settings file changed: reload it and apply the result.
    fn on_settings_event(&mut self) {
        let Some(settings) = &mut self.settings else {
            return;
        };
        match settings.watcher.take_changed() {
            Ok(true) => {}
            Ok(false) => return,
            Err(e) => {
                log!("settings watcher failed: {e}");
                return;
            }
        }
        match Config::load_from(&settings.path) {
            Ok(config) => self.apply_config(&config),
            // Keep what we have: a half-edited file must not break typing.
            Err(e) => log!("ignoring unreadable settings: {e}"),
        }
    }

    /// The repeat timer fired: replay the repeating key once per expiration.
    fn on_timer(&mut self) {
        let expirations = self.timer.take_expirations().unwrap_or(0);
        // A long stall must not turn into a burst of hundreds of characters.
        for _ in 0..expirations.min(MAX_REPEATS_PER_WAKEUP) {
            match self.repeating {
                Some(key) => self.repeat_key(key),
                None => break,
            }
        }
    }

    /// Start repeating a consumed key with our own timer, if the compositor
    /// wants us to (rate > 0) and the key repeats at all.
    fn start_repeat(&mut self, key: u32) {
        self.stop_repeat();
        let repeats = self.xkb.as_ref().is_some_and(|xkb| {
            xkb.keymap
                .key_repeats(xkb::Keycode::new(key + EVDEV_OFFSET))
        });
        let Some((delay, interval)) = self.repeat_info.timings() else {
            return;
        };
        if repeats && self.timer.arm(delay, interval).is_ok() {
            self.repeating = Some(key);
        }
    }

    fn stop_repeat(&mut self) {
        if self.repeating.take().is_some() {
            let _ = self.timer.disarm();
        }
    }

    /// Replay a consumed key. If the engine no longer wants it (for example
    /// Backspace once the syllable is gone), hand the key to the application,
    /// which then repeats it by itself.
    fn repeat_key(&mut self, key: u32) {
        let Some(sw) = self.swallowed.get(&key).copied() else {
            return;
        };
        let Some(event) = sw.event else {
            return;
        };
        let Some(output) = self.session.process_key(event) else {
            return;
        };
        let handled = output.handled;
        self.apply(output);
        if !handled {
            self.swallowed.remove(&key);
            self.stop_repeat();
            self.forward_key(sw.serial, sw.time, key, KeyAction::Pressed);
        }
    }

    fn activate(&mut self, context: ZwpInputMethodContextV1) {
        log!("activate");
        self.release_focus();
        self.context = Some(context);
        self.session.reset();
        self.swallowed.clear();
        self.toggle.clear();
        self.hanja_tap = None;
        self.stop_repeat();
    }

    fn grab_active_keyboard(&mut self) {
        // KWin can activate and deactivate a context in the same batch. It
        // ignores a grab on the inactive context, leaving no keyboard object
        // for `release_focus` to release.
        if self.keyboard.is_none()
            && let Some(context) = &self.context
        {
            self.keyboard = Some(context.grab_keyboard(&self.qh, ()));
        }
    }

    fn deactivate(&mut self) {
        log!("deactivate");
        self.release_focus();
        // Without a focused field KWin has no cursor to put the box next to.
        self.hide_indicator();
    }

    /// Finish any composition and drop the current context and keyboard grab.
    fn release_focus(&mut self) {
        let was_clipboard = self.clipboard_popup.is_open();
        self.clipboard_popup.close();
        self.clipboard_visible = false;
        self.candidates_visible = false;
        self.notice_visible = false;
        self.hide_indicator();
        self.stop_repeat();
        let leftover = if was_clipboard {
            self.session.reset();
            String::new()
        } else {
            self.session.flush()
        };
        // Release the grab first. The proxy reports version 1 (it inherits the
        // context's), but the compositor's wl_keyboard is newer and the client
        // library does not enforce `since` on requests.
        if let Some(keyboard) = self.keyboard.take() {
            keyboard.release();
        }
        if let Some(context) = self.context.take() {
            // KWin usually ignores text after `deactivate`; the `commit` argument
            // of the last `preedit_string` is what keeps the text. This is a
            // harmless fallback for compositors that do honour it.
            if !leftover.is_empty() {
                context.commit_string(self.commit_serial, leftover);
            }
            context.destroy();
        }
    }

    fn set_keymap(&mut self, file: File, size: u32) {
        let mut buf = vec![0u8; size as usize];
        if let Err(e) = file.read_exact_at(&mut buf, 0) {
            log!("keymap read failed: {e}");
            return;
        }
        // The keymap is a NUL-terminated string.
        while buf.last() == Some(&0) {
            buf.pop();
        }
        let Ok(text) = String::from_utf8(buf) else {
            log!("keymap is not valid UTF-8");
            return;
        };
        let keymap = xkb::Keymap::new_from_string(
            &self.xkb_context,
            text,
            xkb::KEYMAP_FORMAT_TEXT_V1,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        );
        match keymap {
            Some(keymap) => {
                log!("keymap loaded");
                self.xkb = Some(Xkb {
                    state: xkb::State::new(&keymap),
                    keymap,
                });
            }
            None => log!("keymap compile failed"),
        }
    }

    fn on_modifiers(&mut self, serial: u32, depressed: u32, latched: u32, locked: u32, group: u32) {
        if let Some(xkb) = &mut self.xkb {
            xkb.state
                .update_mask(depressed, latched, locked, 0, 0, group);
        }
        // Applications must see the modifier state for keys we forward.
        if let Some(context) = &self.context {
            context.modifiers(serial, depressed, latched, locked, group);
        }
    }

    /// True if a Shift key is physically held (Caps Lock does not count).
    /// What the key is with no modifier held (its first level). Which key it
    /// is must not depend on Shift: the right Alt key of the usual keymaps
    /// gives `Alt_R`, and `Meta_R` with Shift.
    fn base_keysym(&self, key: u32) -> Option<u32> {
        let xkb = self.xkb.as_ref()?;
        let keycode = xkb::Keycode::new(key + EVDEV_OFFSET);
        let layout = xkb.state.key_get_layout(keycode);
        xkb.keymap
            .key_get_syms_by_level(keycode, layout, 0)
            .first()
            .map(|sym| sym.raw())
    }

    fn shift_held(&self) -> bool {
        self.xkb.as_ref().is_some_and(|xkb| {
            xkb.state.mod_name_is_active(
                xkb::MOD_NAME_SHIFT,
                xkb::STATE_MODS_DEPRESSED | xkb::STATE_MODS_LATCHED,
            )
        })
    }

    fn current_modifiers(&self) -> Modifiers {
        let Some(xkb) = &self.xkb else {
            return Modifiers::NONE;
        };
        let active = |name| {
            xkb.state
                .mod_name_is_active(name, xkb::STATE_MODS_EFFECTIVE)
        };
        Modifiers {
            ctrl: active(xkb::MOD_NAME_CTRL),
            alt: active(xkb::MOD_NAME_ALT),
            meta: active(xkb::MOD_NAME_LOGO),
        }
    }

    fn on_key(&mut self, serial: u32, time: u32, key: u32, action: KeyAction) {
        match action {
            KeyAction::Released => {
                if self.hanja_tap.take() == Some(key) {
                    self.hanja_by_tap();
                }
                let released = self.toggle.on_release(key);
                if released == Decision::Toggle {
                    self.toggle_language();
                } else if released == Decision::Next {
                    self.next_language();
                } else if self.swallowed.remove(&key).is_none() {
                    self.forward_key(serial, time, key, KeyAction::Released);
                }
                if self.repeating == Some(key) {
                    self.stop_repeat();
                }
                return;
            }
            KeyAction::Repeated => {
                // Held down, it is a modifier and not a tap.
                if self.hanja_tap == Some(key) {
                    self.hanja_tap = None;
                }
                // The compositor repeats for us only when our own timer is off.
                if self.swallowed.contains_key(&key) {
                    if self.repeating != Some(key) {
                        self.repeat_key(key);
                    }
                } else if !self.toggle.holds(key) {
                    self.forward_key(serial, time, key, KeyAction::Repeated);
                }
                return;
            }
            KeyAction::Pressed => {
                // The most recently pressed key is the one that repeats.
                self.stop_repeat();
                // Any other key pressed after right Ctrl: it was a modifier.
                self.hanja_tap = None;
            }
        }

        let keysym = match &self.xkb {
            Some(xkb) => xkb
                .state
                .key_get_one_sym(xkb::Keycode::new(key + EVDEV_OFFSET))
                .raw(),
            None => {
                self.forward_key(serial, time, key, KeyAction::Pressed);
                return;
            }
        };

        let role = match toggle_role(self.base_keysym(key).unwrap_or(keysym)) {
            // With Shift held, a right Alt tap is the other gesture (the next
            // language); any other modifier means it is being used as one.
            ime_session::KeyRole::RightAlt if self.current_modifiers().any() => {
                ime_session::KeyRole::Other
            }
            role => role,
        };
        let shift = self.shift_held();
        let (held_back, decision) = self.toggle.on_press(key, role, shift, (serial, time));
        if let Some(Held {
            key,
            token: (serial, time),
        }) = held_back
        {
            self.forward_key(serial, time, key, KeyAction::Pressed);
        }
        match decision {
            Decision::Toggle | Decision::Next => {
                if decision == Decision::Next {
                    self.next_language();
                } else {
                    self.toggle_language();
                }
                self.swallowed.insert(
                    key,
                    Swallowed {
                        event: None,
                        serial,
                        time,
                    },
                );
                return;
            }
            Decision::Swallow => return,
            Decision::Pass => {}
        }
        let mods = self.current_modifiers();
        log_key!("key press evdev={key} keysym={keysym:#x} mods={mods:?}");

        if self.shortcuts.caps_lock_toggle && keysym == KEY_CAPS_LOCK && !mods.any() {
            if self.shift_held() {
                self.next_language();
            } else {
                self.toggle_language();
            }
            self.swallowed.insert(
                key,
                Swallowed {
                    event: None,
                    serial,
                    time,
                },
            );
            return;
        }
        if is_modifier_keysym(keysym) {
            // Right Ctrl alone, with no modifier held: it may turn out to be a
            // tap. It is forwarded as always, so Ctrl shortcuts keep working.
            if self.shortcuts.right_ctrl_hanja
                && !self.clipboard_popup.is_open()
                && keysym == KEY_CONTROL_R
                && !mods.any()
                && !self.shift_held()
            {
                self.hanja_tap = Some(key);
            }
            self.forward_key(serial, time, key, KeyAction::Pressed);
            return;
        }

        if self.shortcuts.shift_space_toggle
            && keysym == KEY_SPACE
            && self.shift_held()
            && !mods.any()
        {
            self.toggle_language();
            self.swallowed.insert(
                key,
                Swallowed {
                    event: None,
                    serial,
                    time,
                },
            );
            return;
        }
        if self.shortcuts.ctrl_space_toggle
            && keysym == KEY_SPACE
            && mods.ctrl
            && !mods.alt
            && !mods.meta
        {
            if self.shift_held() {
                self.next_language();
            } else {
                self.toggle_language();
            }
            self.swallowed.insert(
                key,
                Swallowed {
                    event: None,
                    serial,
                    time,
                },
            );
            return;
        }

        if self.clipboard_enabled
            && mods.meta
            && !mods.ctrl
            && !mods.alt
            && matches!(keysym, 0x76 | 0x56)
        {
            self.toggle_clipboard();
            self.swallowed.insert(
                key,
                Swallowed {
                    event: None,
                    serial,
                    time,
                },
            );
            return;
        }
        if self.clipboard_popup.is_open() {
            self.on_clipboard_key(keysym, mods);
            self.swallowed.insert(
                key,
                Swallowed {
                    event: None,
                    serial,
                    time,
                },
            );
            return;
        }

        self.type_key(key, keysym, mods, serial, time);
        // The user has seen which language it is and goes on typing: the box
        // does not wait for its time when hide_indicator_on_type is enabled.
        // After the key, so that a candidate window takes the box's place on
        // the same surface instead of the surface going away and coming back.
        if self.indicator.hide_on_type {
            self.hide_indicator();
        }
    }

    /// A key that types, for the engine or the application.
    fn type_key(&mut self, key: u32, keysym: u32, mods: Modifiers, serial: u32, time: u32) {
        let keysym = case_from_shift(keysym, self.shift_held());
        let event =
            if self.shortcuts.f9_hanja && keysym == KEY_F9 && !mods.any() && !self.shift_held() {
                KeyEvent::new(Key::Hanja)
            } else {
                translate(keysym, mods)
            };
        if event.key == Key::Hanja && !self.panel.as_ref().is_some_and(Panel::can_show_candidates) {
            // Keep the composition intact when conversion cannot be shown.
            self.forward_key(serial, time, key, KeyAction::Pressed);
            return;
        }
        let ends_choice = self.candidates_visible
            && ime_session::candidate::ends_choice(event.key, self.candidates_while_typing);
        let Some(output) = self.session.process_key(event) else {
            // English: the application gets the key untouched.
            self.forward_key(serial, time, key, KeyAction::Pressed);
            return;
        };
        let handled = output.handled;
        self.apply(output);
        if handled {
            self.swallowed.insert(
                key,
                Swallowed {
                    event: if matches!(
                        event.key,
                        Key::Hanja
                            | Key::ConvertHiragana
                            | Key::ConvertKatakana
                            | Key::ConvertHalfwidthAscii
                    ) || ends_choice
                    {
                        None
                    } else {
                        Some(event)
                    },
                    serial,
                    time,
                },
            );
            self.start_repeat(key);
        } else {
            self.forward_key(serial, time, key, KeyAction::Pressed);
        }
    }

    /// Every key while the clipboard popup is open stays inside the popup so
    /// search text and temporary selection never leak to the target app.
    fn on_clipboard_key(&mut self, keysym: u32, mods: Modifiers) {
        if mods.ctrl && !mods.alt && !mods.meta && matches!(keysym, 0x70 | 0x50) {
            self.toggle_clipboard_pause();
            return;
        }
        if mods.ctrl && self.shift_held() && keysym == KEY_DELETE {
            self.clear_clipboard();
            return;
        }
        match keysym {
            KEY_ESCAPE => {
                if self.clipboard_popup.is_search_composing() {
                    self.session.reset();
                }
                match self.clipboard_popup.escape() {
                    PopupAction::Closed => self.close_clipboard(),
                    PopupAction::Updated => self.render_clipboard(),
                    _ => {}
                }
            }
            KEY_RETURN | KEY_KP_ENTER => {
                if self.clipboard_popup.is_search_composing() {
                    let commit = self
                        .session
                        .process_key_without_window(KeyEvent::new(Key::Enter))
                        .map(|out| out.commit)
                        .unwrap_or_default();
                    if !commit.is_empty() {
                        self.clipboard_popup.apply_search_composition(&commit, "");
                    } else {
                        let _ = self.clipboard_popup.confirm(&self.clipboard);
                    }
                    self.session.reset();
                    self.render_clipboard();
                    return;
                }
                if let PopupAction::Paste(text) = self.clipboard_popup.confirm(&self.clipboard) {
                    self.close_clipboard();
                    if let Some(context) = &self.context {
                        context.commit_string(self.commit_serial, text);
                    }
                }
            }
            KEY_UP => {
                if self.clipboard_popup.move_selection(-1, &self.clipboard) == PopupAction::Updated
                {
                    self.render_clipboard();
                }
            }
            KEY_DOWN => {
                if self.clipboard_popup.move_selection(1, &self.clipboard) == PopupAction::Updated {
                    self.render_clipboard();
                }
            }
            KEY_PAGE_UP => {
                if self.clipboard_popup.move_selection(-9, &self.clipboard) == PopupAction::Updated
                {
                    self.render_clipboard();
                }
            }
            KEY_PAGE_DOWN => {
                if self.clipboard_popup.move_selection(9, &self.clipboard) == PopupAction::Updated {
                    self.render_clipboard();
                }
            }
            KEY_DELETE => {
                if self.clipboard_popup.delete_selected(&mut self.clipboard) == PopupAction::Updated
                {
                    self.render_clipboard();
                }
            }
            KEY_BACKSPACE => {
                if self.clipboard_popup.is_search_composing() {
                    if let Some(out) = self
                        .session
                        .process_key_without_window(KeyEvent::new(Key::Backspace))
                    {
                        self.clipboard_popup
                            .apply_search_composition(&out.commit, &out.preedit.text);
                    } else {
                        self.clipboard_popup.apply_search_composition("", "");
                    }
                    self.render_clipboard();
                } else if self.clipboard_popup.backspace_search() == PopupAction::Updated {
                    self.render_clipboard();
                }
            }
            _ if !mods.ctrl && !mods.alt && !mods.meta => {
                let keysym = case_from_shift(keysym, self.shift_held());
                let event = translate(keysym, mods);
                match event.key {
                    Key::Char(c) => {
                        if let Some(out) = self.session.process_key_without_window(event) {
                            self.clipboard_popup
                                .apply_search_composition(&out.commit, &out.preedit.text);
                            if !out.handled {
                                let mut buf = [0u8; 4];
                                self.clipboard_popup
                                    .push_search_text(c.encode_utf8(&mut buf));
                            }
                        } else {
                            let mut buf = [0u8; 4];
                            self.clipboard_popup
                                .push_search_text(c.encode_utf8(&mut buf));
                        }
                        self.render_clipboard();
                    }
                    Key::Space => {
                        if let Some(out) = self.session.process_key_without_window(event) {
                            self.clipboard_popup
                                .apply_search_composition(&out.commit, &out.preedit.text);
                            if !out.handled {
                                self.clipboard_popup.push_search_text(" ");
                            }
                        } else {
                            self.clipboard_popup.push_search_text(" ");
                        }
                        self.render_clipboard();
                    }
                    Key::ConvertHiragana | Key::ConvertKatakana | Key::ConvertHalfwidthAscii
                        if self.clipboard_popup.is_search_composing() =>
                    {
                        if let Some(out) = self.session.process_key_without_window(event)
                            && out.handled
                        {
                            self.clipboard_popup
                                .apply_search_composition(&out.commit, &out.preedit.text);
                            self.render_clipboard();
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// Right Ctrl was tapped: the same as the Hanja key.
    fn hanja_by_tap(&mut self) {
        if self.clipboard_popup.is_open()
            || !self.panel.as_ref().is_some_and(Panel::can_show_candidates)
        {
            return;
        }
        // English, or nothing to convert: nothing happens (there is no key to forward).
        if let Some(output) = self.session.process_key(KeyEvent::new(Key::Hanja))
            && output.handled
        {
            self.apply(output);
        }
    }

    /// The plain switch key: English and the last language, or the next one,
    /// as the settings say.
    fn toggle_language(&mut self) {
        // Finishes the text in progress before switching.
        let (leftover, language) = self.session.switch_language();
        self.language_changed(leftover, language);
    }

    /// Shift with the switch key: the next language of the cycle.
    fn next_language(&mut self) {
        let (leftover, language) = self.session.next_language();
        self.language_changed(leftover, language);
    }

    /// The language changed because the user asked: say so, put the text that
    /// was in progress into the application, and flash the box.
    fn language_changed(&mut self, leftover: String, language: Language) {
        log!("language -> {language:?}");
        notify_language(&self.session);
        if self.clipboard_popup.is_open() {
            self.clipboard_popup.apply_search_composition(&leftover, "");
            self.render_clipboard();
            return;
        }
        self.apply(EngineOutput {
            commit: leftover,
            ..EngineOutput::default()
        });
        self.show_indicator();
    }

    /// Things asked of us from another thread (the tray icon, clipboard reader).
    fn on_commands(&mut self) {
        for command in control::take() {
            match command {
                control::Command::Select(language) => {
                    if let Some((leftover, language)) = self.session.select_language(language) {
                        self.language_changed(leftover, language);
                    }
                }
                control::Command::Next => self.toggle_language(),
                control::Command::ToggleClipboard => self.toggle_clipboard(),
                control::Command::ToggleClipboardPause => self.toggle_clipboard_pause(),
                control::Command::ClearClipboard => self.clear_clipboard(),
                control::Command::ClipboardCaptured { text, mimes } => {
                    if self.clipboard_enabled {
                        let refs: Vec<&str> = mimes.iter().map(String::as_str).collect();
                        if self.clipboard.record(&text, &refs) && self.clipboard_popup.is_open() {
                            self.render_clipboard();
                        }
                    }
                }
            }
        }
    }

    fn forward_key(&self, serial: u32, time: u32, key: u32, action: KeyAction) {
        if let Some(context) = &self.context {
            let state = match action {
                KeyAction::Pressed => u32::from(KeyState::Pressed),
                KeyAction::Released => u32::from(KeyState::Released),
                KeyAction::Repeated => 2,
            };
            context.key(serial, time, key, state);
        }
    }

    /// Send the engine's result to the application.
    fn apply(&mut self, mut output: EngineOutput) {
        let notice = self.session.notice();
        if let Some(list) = output.candidates.as_ref() {
            let language = self.session.language();
            // Korean keeps the Hangul on screen while converting, so the preedit
            // is the reading; Japanese shows the chosen candidate there.
            let reading = if list.reading.is_empty() {
                output.preedit.text.as_str()
            } else {
                list.reading.as_str()
            };
            let shown = self
                .panel
                .as_mut()
                .is_some_and(|panel| panel.show_candidates(list, reading, language, notice));
            if shown {
                let _ = self.indicator_timer.disarm();
                self.candidates_visible = true;
                self.candidates_while_typing = list.while_typing;
                self.notice_visible = false;
            } else {
                // Never allow a selection that the user could not see.
                output = self.session.without_candidates(output);
                self.candidates_visible = false;
                self.notice_visible = false;
                if let Some(panel) = &mut self.panel {
                    panel.hide();
                }
            }
        } else if let Some(notice) = notice {
            let language = self.session.language();
            let reading = output.preedit.text.as_str();
            let shown = self
                .panel
                .as_mut()
                .is_some_and(|panel| panel.show_notice(reading, notice, language));
            self.candidates_visible = false;
            if shown {
                let _ = self.indicator_timer.disarm();
                self.notice_visible = true;
            } else if self.notice_visible {
                self.notice_visible = false;
                if let Some(panel) = &mut self.panel {
                    panel.hide();
                }
            }
        } else if self.candidates_visible || self.notice_visible {
            self.candidates_visible = false;
            self.notice_visible = false;
            if let Some(panel) = &mut self.panel {
                panel.hide();
            }
        }
        let Some(context) = &self.context else {
            return;
        };
        let serial = self.commit_serial;
        if !output.commit.is_empty() {
            context.commit_string(serial, output.commit);
        }
        // Styling and cursor must precede the `preedit_string` they apply to.
        let text = output.preedit.text;
        if !text.is_empty() {
            context.preedit_styling(0, text.len() as u32, PREEDIT_STYLE_UNDERLINE);
        }
        context.preedit_cursor(text.len() as i32);
        context.preedit_string(serial, text.clone(), text);
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for App {
    fn event(
        app: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } if interface == WlOutput::interface().name => {
                let output = registry.bind::<WlOutput, _, _>(name, version.min(4), qh, ());
                app.outputs.insert(name, output);
            }
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } if interface == WlSeat::interface().name => {
                let seat = registry.bind::<WlSeat, _, _>(name, version.min(9), qh, ());
                app.clipboard_watcher.set_seat(seat, qh);
            }
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } if interface == ExtDataControlManagerV1::interface().name => {
                let manager =
                    registry.bind::<ExtDataControlManagerV1, _, _>(name, version.min(1), qh, ());
                app.clipboard_watcher.set_manager(manager, qh);
            }
            wl_registry::Event::GlobalRemove { name } => {
                if let Some(output) = app.outputs.remove(&name) {
                    if let Some(panel) = &mut app.panel {
                        panel.remove_output(&output.id());
                    }
                    if output.version() >= 3 {
                        output.release();
                    }
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<WlSurface, ()> for App {
    fn event(
        app: &mut Self,
        _: &WlSurface,
        event: wl_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(panel) = &mut app.panel else {
            return;
        };
        match event {
            wl_surface::Event::PreferredBufferScale { factor } => {
                panel.set_preferred_scale(factor);
            }
            wl_surface::Event::Enter { output } => {
                panel.on_enter_output(output.id());
            }
            wl_surface::Event::Leave { output } => {
                panel.on_leave_output(&output.id());
            }
            _ => {}
        }
    }
}

impl Dispatch<WlOutput, ()> for App {
    fn event(
        app: &mut Self,
        output: &WlOutput,
        event: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Scale { factor } = event
            && let Some(panel) = &mut app.panel
        {
            panel.set_output_scale(output.id(), factor);
        }
    }
}

/// Objects of the indicator box that never send events we care about.
macro_rules! ignore_events {
    ($($interface:ty),* $(,)?) => {$(
        impl Dispatch<$interface, ()> for App {
            fn event(
                _: &mut Self,
                _: &$interface,
                _: <$interface as wayland_client::Proxy>::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
    )*};
}

ignore_events!(
    WlCompositor,
    WlShm,
    WlShmPool,
    WlBuffer,
    WlRegion,
    ZwpInputPanelV1,
    ZwpInputPanelSurfaceV1,
);

impl Dispatch<ZwpInputMethodV1, ()> for App {
    fn event(
        app: &mut Self,
        _: &ZwpInputMethodV1,
        event: zwp_input_method_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwp_input_method_v1::Event::Activate { id } => app.activate(id),
            zwp_input_method_v1::Event::Deactivate { .. } => app.deactivate(),
        }
    }

    event_created_child!(App, ZwpInputMethodV1, [
        zwp_input_method_v1::EVT_ACTIVATE_OPCODE => (ZwpInputMethodContextV1, ()),
    ]);
}

impl Dispatch<ZwpInputMethodContextV1, ()> for App {
    fn event(
        app: &mut Self,
        _: &ZwpInputMethodContextV1,
        event: zwp_input_method_context_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwp_input_method_context_v1::Event::CommitState { serial } => {
                app.commit_serial = serial;
            }
            zwp_input_method_context_v1::Event::Reset => {
                // The application discarded its text state.
                app.stop_repeat();
                app.close_clipboard();
                app.session.reset();
                app.candidates_visible = false;
                app.notice_visible = false;
                app.hide_indicator();
            }
            _ => {}
        }
    }
}

impl Dispatch<WlKeyboard, ()> for App {
    fn event(
        app: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Keymap { format, fd, size } => {
                if format == WEnum::Value(KeymapFormat::XkbV1) {
                    app.set_keymap(File::from(fd), size);
                }
            }
            wl_keyboard::Event::Key {
                serial,
                time,
                key,
                state,
            } => {
                if let Some(action) = KeyAction::from_wire(state) {
                    app.on_key(serial, time, key, action);
                }
            }
            wl_keyboard::Event::Modifiers {
                serial,
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
            } => app.on_modifiers(serial, mods_depressed, mods_latched, mods_locked, group),
            wl_keyboard::Event::RepeatInfo { rate, delay } => {
                log!("repeat_info rate={rate} delay={delay}");
                app.repeat_info = RepeatInfo { rate, delay };
            }
            _ => {}
        }
    }
}

/// Why [`run`] stopped.
#[derive(Debug)]
pub enum RunError {
    /// Could not start (no compositor, or no input method interface because
    /// easime was not launched by KWin). Restarting would not help.
    Startup(String),
    /// Failed after startup (e.g. the connection dropped). The process should
    /// die abnormally so KWin starts it again.
    Runtime(String),
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RunError::Startup(m) | RunError::Runtime(m) => f.write_str(m),
        }
    }
}

impl Error for RunError {}

/// Connect to the compositor and serve input until the connection closes.
///
/// Fails with [`RunError::Startup`] if the compositor does not offer
/// `zwp_input_method_v1`; KWin only does so to the program configured as the
/// virtual keyboard.
pub fn run() -> Result<std::convert::Infallible, RunError> {
    log::init();
    log!("easime starting");
    let config = match Config::load() {
        Ok(config) => config,
        Err(e) => {
            log!("settings not loaded, using defaults: {e}");
            Config::default()
        }
    };
    let connection = Connection::connect_to_env().map_err(|e| RunError::Startup(e.to_string()))?;
    run_watching(
        &connection,
        &config,
        easime_config::config_path().as_deref(),
    )
}

/// Like [`run`], but on an already established connection with default
/// settings (used by tests with a fake compositor).
pub fn run_on(connection: &Connection) -> Result<std::convert::Infallible, RunError> {
    run_with(connection, &Config::default())
}

/// Serve input on `connection` using the given settings.
pub fn run_with(
    connection: &Connection,
    config: &Config,
) -> Result<std::convert::Infallible, RunError> {
    run_watching(connection, config, None)
}

/// Like [`run_with`], and also reload settings from `settings_path` whenever
/// that file changes.
pub fn run_watching(
    connection: &Connection,
    config: &Config,
    settings_path: Option<&Path>,
) -> Result<std::convert::Infallible, RunError> {
    serve(
        connection,
        config,
        settings_path,
        Dictionaries::installed(),
        easime_config::learning_path(),
    )
}

/// Like [`run_watching`], but conversion uses `dictionaries` instead of the
/// files installed on this machine (used by tests, so that they do not depend
/// on what happens to be installed).
pub fn run_with_dictionaries(
    connection: &Connection,
    config: &Config,
    settings_path: Option<&Path>,
    dictionaries: Dictionaries,
) -> Result<std::convert::Infallible, RunError> {
    serve(connection, config, settings_path, dictionaries, None)
}

fn serve(
    connection: &Connection,
    config: &Config,
    settings_path: Option<&Path>,
    dictionary: Dictionaries,
    learning_path: Option<PathBuf>,
) -> Result<std::convert::Infallible, RunError> {
    let startup = |e: &dyn std::fmt::Display| RunError::Startup(e.to_string());
    let (globals, mut queue) = registry_queue_init::<App>(connection).map_err(|e| startup(&e))?;
    let qh = queue.handle();
    let _input_method: ZwpInputMethodV1 = globals.bind(&qh, 1..=1, ()).map_err(|e| {
        RunError::Startup(format!(
            "zwp_input_method_v1 is not available ({e}); start easime via \
             System Settings > Keyboard > Virtual Keyboard"
        ))
    })?;
    log!("bound zwp_input_method_v1");

    let mut app =
        App::new(config, dictionary, learning_path, qh.clone()).map_err(|e| startup(&e))?;
    notify_language(&app.session);
    app.panel = bind_panel(&globals, &qh);
    if let Some(panel) = &mut app.panel {
        panel.set_appearance(
            config.appearance.theme,
            config.appearance.indicator_size,
            config.appearance.candidate_scale,
        );
    }
    let registry = globals.registry();
    for global in globals.contents().clone_list() {
        if global.interface == WlOutput::interface().name {
            let output =
                registry.bind::<WlOutput, _, _>(global.name, global.version.min(4), &qh, ());
            app.outputs.insert(global.name, output);
        } else if global.interface == WlSeat::interface().name {
            let seat = registry.bind::<WlSeat, _, _>(global.name, global.version.min(9), &qh, ());
            app.clipboard_watcher.set_seat(seat, &qh);
        } else if global.interface == ExtDataControlManagerV1::interface().name {
            let manager = registry.bind::<ExtDataControlManagerV1, _, _>(
                global.name,
                global.version.min(1),
                &qh,
                (),
            );
            app.clipboard_watcher.set_manager(manager, &qh);
        }
    }
    app.clipboard_watcher
        .set_enabled(config.clipboard.enabled, &qh);
    if app.indicator.enabled
        && let Some(panel) = &mut app.panel
    {
        panel.prepare();
    }
    if let Some(path) = settings_path {
        match ConfigWatcher::new(path) {
            Ok(watcher) => {
                app.settings = Some(Settings {
                    path: path.to_path_buf(),
                    watcher,
                });
            }
            Err(e) => log!("not watching settings ({e}); changes need a restart"),
        }
    }
    event_loop(&mut queue, &mut app)
}

/// The indicator box, if the compositor offers everything it needs. The
/// daemon works without it.
fn bind_panel(globals: &GlobalList, qh: &QueueHandle<App>) -> Option<Panel> {
    let compositor: Result<WlCompositor, _> = globals.bind(qh, 1..=6, ());
    let shm: Result<WlShm, _> = globals.bind(qh, 1..=1, ());
    let input_panel: Result<ZwpInputPanelV1, _> = globals.bind(qh, 1..=1, ());
    match (compositor, shm, input_panel) {
        (Ok(compositor), Ok(shm), Ok(input_panel)) => {
            log!("bound zwp_input_panel_v1, wl_compositor and wl_shm");
            Some(Panel::new(compositor, shm, input_panel, qh.clone()))
        }
        (c, s, i) => {
            log!(
                "no indicator box: wl_compositor {}, wl_shm {}, zwp_input_panel_v1 {}",
                if c.is_ok() { "ok" } else { "missing" },
                if s.is_ok() { "ok" } else { "missing" },
                if i.is_ok() { "ok" } else { "missing" },
            );
            None
        }
    }
}

/// Dispatch Wayland events and timer expirations until something fails.
fn event_loop(
    queue: &mut EventQueue<App>,
    app: &mut App,
) -> Result<std::convert::Infallible, RunError> {
    let runtime = |e: &dyn std::fmt::Display| RunError::Runtime(e.to_string());
    loop {
        queue.dispatch_pending(app).map_err(|e| runtime(&e))?;
        app.grab_active_keyboard();

        // Push our requests out; if the socket is full, also wait for POLLOUT.
        let want_write = match queue.flush() {
            Ok(()) => false,
            Err(WaylandError::Io(e)) if e.kind() == ErrorKind::WouldBlock => true,
            Err(e) => return Err(runtime(&e)),
        };

        // `None` means events are already queued; dispatch them first.
        let Some(guard) = queue.prepare_read() else {
            continue;
        };

        let mut wayland_flags = PollFlags::IN;
        if want_write {
            wayland_flags |= PollFlags::OUT;
        }
        let (wayland_ready, timer_ready, indicator_ready, settings_ready, commands_ready) = {
            let wayland_fd = guard.connection_fd();
            let timer_fd = app.timer.as_fd();
            let indicator_fd = app.indicator_timer.as_fd();
            let mut fds = vec![
                PollFd::new(&wayland_fd, wayland_flags),
                PollFd::new(&timer_fd, PollFlags::IN),
                PollFd::new(&indicator_fd, PollFlags::IN),
            ];
            let settings_fd = app.settings.as_ref().map(|s| s.watcher.as_fd());
            let settings_at = settings_fd.as_ref().map(|fd| {
                fds.push(PollFd::new(fd, PollFlags::IN));
                fds.len() - 1
            });
            let commands_fd = control::wake_fd();
            let commands_at = commands_fd.as_ref().map(|fd| {
                fds.push(PollFd::new(fd, PollFlags::IN));
                fds.len() - 1
            });
            match poll(&mut fds, None) {
                Ok(_) => {}
                Err(Errno::INTR) => continue,
                Err(e) => return Err(runtime(&e)),
            }
            let ready = PollFlags::IN | PollFlags::ERR | PollFlags::HUP;
            (
                fds[0].revents().intersects(ready),
                fds[1].revents().intersects(PollFlags::IN),
                fds[2].revents().intersects(PollFlags::IN),
                settings_at.is_some_and(|i| fds[i].revents().intersects(PollFlags::IN)),
                commands_at.is_some_and(|i| fds[i].revents().intersects(PollFlags::IN)),
            )
        };

        if wayland_ready {
            match guard.read() {
                Ok(_) => {}
                Err(WaylandError::Io(e)) if e.kind() == ErrorKind::WouldBlock => {}
                Err(e) => return Err(runtime(&e)),
            }
        } else {
            drop(guard);
        }
        if timer_ready {
            app.on_timer();
        }
        if indicator_ready {
            app.on_indicator_timer();
        }
        if settings_ready {
            app.on_settings_event();
        }
        if commands_ready {
            app.on_commands();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_key_states() {
        assert_eq!(
            KeyAction::from_wire(WEnum::Value(KeyState::Pressed)),
            Some(KeyAction::Pressed)
        );
        assert_eq!(
            KeyAction::from_wire(WEnum::Value(KeyState::Released)),
            Some(KeyAction::Released)
        );
        // `repeated` is what the generated enum produces for wire value 2.
        assert_eq!(
            KeyAction::from_wire(WEnum::Value(KeyState::Repeated)),
            Some(KeyAction::Repeated)
        );
        assert_eq!(
            KeyAction::from_wire(WEnum::Unknown(2)),
            Some(KeyAction::Repeated)
        );
        assert_eq!(KeyAction::from_wire(WEnum::Unknown(9)), None);
    }
}
