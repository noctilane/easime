//! Running something of the service's *after* what the thread is doing now.
//!
//! Changing the Windows keyboard stops the text service and starts it again,
//! which must not happen in the middle of a key or a focus change that Windows
//! or the application is still handling. So the service asks for it here: a
//! message is posted to a window nobody sees, and the thread runs it when it
//! gets back to its message loop. Windows hands out posted messages before
//! key presses, so it is done before the next key.

use crate::indicator::own_module;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_MESSAGE, PostMessageW, RegisterClassExW,
    UnregisterClassW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WNDCLASSEXW,
};
use windows::core::{PCWSTR, w};

const CLASS_NAME: PCWSTR = w!("EasimeKeyboard");
const RUN: u32 = WM_APP + 1;

type Handler = Rc<dyn Fn()>;

struct State {
    handler: Handler,
    /// A message is on its way.
    asked: bool,
}

thread_local! {
    static WINDOWS: RefCell<HashMap<usize, State>> = RefCell::new(HashMap::new());
}

/// The window of one service. Dropped or destroyed, it runs nothing more.
#[derive(Default)]
pub struct Switcher {
    window: Option<HWND>,
}

impl Switcher {
    /// What to run. Without a window (Windows would not make one) nothing ever
    /// runs, and the service works as it does without changing keyboards.
    pub fn set_handler(&mut self, handler: Handler) {
        self.window = self.window.or_else(create_window);
        if let Some(window) = self.window {
            let state = State {
                handler,
                asked: false,
            };
            WINDOWS.with(|windows| windows.borrow_mut().insert(window.0 as usize, state));
        }
    }

    /// Run the handler soon, once however often this is asked before it runs.
    pub fn ask(&mut self) {
        let Some(window) = self.window else {
            return;
        };
        WINDOWS.with(|windows| {
            if let Some(state) = windows.borrow_mut().get_mut(&(window.0 as usize))
                && !state.asked
            {
                // SAFETY: a message to our own window, of plain numbers.
                state.asked =
                    unsafe { PostMessageW(Some(window), RUN, WPARAM(0), LPARAM(0)) }.is_ok();
            }
        });
    }

    /// Take the window away, on the thread that made it.
    pub fn destroy(&mut self) {
        if let Some(window) = self.window.take() {
            let state = WINDOWS.with(|windows| windows.borrow_mut().remove(&(window.0 as usize)));
            // Outside the borrow: the handler holds the service.
            drop(state);
            // SAFETY: our own window; the class goes with the last one (it
            // fails while another thread's window uses it).
            unsafe {
                let _ = DestroyWindow(window);
                if let Some(instance) = own_module() {
                    let _ = UnregisterClassW(CLASS_NAME, Some(instance.into()));
                }
            }
        }
    }
}

impl Drop for Switcher {
    fn drop(&mut self) {
        self.destroy();
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message != RUN {
        // SAFETY: the default processing of a window of ours.
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    }
    // The handler may destroy this window, so nothing is borrowed while it runs.
    let handler = WINDOWS.with(|windows| {
        windows
            .borrow_mut()
            .get_mut(&(window.0 as usize))
            .map(|state| {
                state.asked = false;
                state.handler.clone()
            })
    });
    if let Some(handler) = handler {
        handler();
    }
    LRESULT(0)
}

fn create_window() -> Option<HWND> {
    // SAFETY: registering and creating a window of our own class; the names are
    // static. Registering twice fails harmlessly: the class exists.
    unsafe {
        let instance = own_module()?;
        let description = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(procedure),
            hInstance: instance.into(),
            lpszClassName: CLASS_NAME,
            ..WNDCLASSEXW::default()
        };
        RegisterClassExW(&description);
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS_NAME,
            w!("easime"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance.into()),
            None,
        )
        .ok()
    }
}
