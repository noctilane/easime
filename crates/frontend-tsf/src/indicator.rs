//! The small box that says which language is on, next to the text cursor, for a
//! moment after the user switches (the same decision as on Linux: it is shown
//! only when the user switches, never because a text field got the focus, and it
//! never takes the focus).
//!
//! It is a window of the application's own thread, because that is where the
//! text service runs and where the application's coordinates (and its idea of
//! the screen's scale) are the ones the cursor rectangle is in. The window has
//! no activation, ignores the mouse, and is hidden by a timer; the application's
//! message loop runs both. Where the box goes is [`crate::placement`].

use crate::placement::{self, Rect};
use crate::theme::{colorref, system_palette};
use ime_core::Language;
use ime_session::Palette;
use ime_session::indicator::language_glyph;
use std::cell::RefCell;
use windows::Win32::Foundation::{COLORREF, HMODULE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, CreateFontW, CreatePen, CreateRoundRectRgn, CreateSolidBrush,
    DT_CENTER, DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawTextW, EndPaint, FF_DONTCARE, FW_BOLD,
    GET_DEVICE_CAPS_INDEX, GetDC, GetDeviceCaps, GetMonitorInfoW, HGDIOBJ,
    MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, PAINTSTRUCT, PS_SOLID, ReleaseDC,
    RoundRect, SelectObject, SetBkMode, SetTextColor, SetWindowRgn, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleHandleExW,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_PER_MONITOR_AWARE, GetAwarenessFromDpiAwarenessContext, GetDpiForMonitor,
    GetThreadDpiAwarenessContext, MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GUITHREADINFO, GetGUIThreadInfo, HWND_TOPMOST,
    KillTimer, LWA_ALPHA, RegisterClassExW, SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    SetLayeredWindowAttributes, SetTimer, SetWindowPos, ShowWindow, UnregisterClassW, WM_PAINT,
    WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{PCWSTR, w};

/// The window class, which the tests look for.
pub const CLASS_NAME: &str = "EasimeIndicator";

/// The box's size at 96 dpi. Smaller than the 48 px box of the Linux daemon,
/// because this one is then multiplied by the display scale (a 150% display
/// made 48 px into 72 px, too big next to the text; real-PC feedback).
const SIZE: i32 = 32;
/// Slightly see-through, like the Linux box (0xE0 of 0xFF).
const ALPHA: u8 = 0xE0;
const TIMER: usize = 1;

/// What the window procedure draws.
struct Face {
    glyph: String,
    language: Language,
    /// Pixel height of the glyph.
    glyph_height: i32,
    corner: i32,
    palette: Palette,
}

thread_local! {
    static FACE: RefCell<Option<Face>> = const { RefCell::new(None) };
}

/// A font that has the glyph of the language, by the names Windows ships with.
pub(crate) fn face_name(language: Language) -> PCWSTR {
    match language {
        Language::Korean => w!("Malgun Gothic"),
        Language::Japanese => w!("Yu Gothic UI"),
        Language::ChineseSimplified => w!("Microsoft YaHei UI"),
        Language::ChineseTraditional => w!("Microsoft JhengHei UI"),
        Language::English => w!("Segoe UI"),
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            // SAFETY: the standard paint sequence on this window.
            unsafe {
                let dc = BeginPaint(window, &mut paint);
                FACE.with(|face| {
                    let face_ref = face.borrow();
                    let (glyph, language, glyph_height, corner, palette) = match face_ref.as_ref() {
                        Some(face) => (
                            face.glyph.as_str(),
                            face.language,
                            face.glyph_height,
                            face.corner,
                            face.palette,
                        ),
                        None => ("", Language::English, 24, 8, Palette::dark()),
                    };
                    let mut area = RECT::default();
                    let _ =
                        windows::Win32::UI::WindowsAndMessaging::GetClientRect(window, &mut area);
                    let border_w = if palette.high_contrast { 2 } else { 1 };
                    let brush = CreateSolidBrush(colorref(palette.surface));
                    let pen = CreatePen(PS_SOLID, border_w, colorref(palette.border));
                    let prev_brush = SelectObject(dc, HGDIOBJ(brush.0));
                    let prev_pen = SelectObject(dc, HGDIOBJ(pen.0));
                    let _ = RoundRect(dc, 0, 0, area.right, area.bottom, corner, corner);
                    SelectObject(dc, prev_brush);
                    SelectObject(dc, prev_pen);
                    let _ = DeleteObject(HGDIOBJ(brush.0));
                    let _ = DeleteObject(HGDIOBJ(pen.0));

                    let font = CreateFontW(
                        -glyph_height,
                        0,
                        0,
                        0,
                        FW_BOLD.0 as i32,
                        0,
                        0,
                        0,
                        windows::Win32::Graphics::Gdi::DEFAULT_CHARSET,
                        windows::Win32::Graphics::Gdi::OUT_DEFAULT_PRECIS,
                        windows::Win32::Graphics::Gdi::CLIP_DEFAULT_PRECIS,
                        windows::Win32::Graphics::Gdi::CLEARTYPE_QUALITY,
                        FF_DONTCARE.0 as u32,
                        face_name(language),
                    );
                    let previous = SelectObject(dc, HGDIOBJ(font.0));
                    let mut fallback_font = None;
                    let mut label = glyph.to_owned();
                    let mut probe_utf16: Vec<u16> = glyph.encode_utf16().collect();
                    if language != Language::English && probe_utf16.len() == 1 {
                        let mut index = [0u16; 1];
                        let missing = windows::Win32::Graphics::Gdi::GetGlyphIndicesW(
                            dc,
                            windows::core::PCWSTR(probe_utf16.as_ptr()),
                            1,
                            index.as_mut_ptr(),
                            windows::Win32::Graphics::Gdi::GGI_MARK_NONEXISTING_GLYPHS,
                        );
                        if missing == u32::MAX || index[0] == 0xFFFF {
                            let latin = CreateFontW(
                                -(glyph_height * 4 / 5),
                                0,
                                0,
                                0,
                                FW_BOLD.0 as i32,
                                0,
                                0,
                                0,
                                windows::Win32::Graphics::Gdi::DEFAULT_CHARSET,
                                windows::Win32::Graphics::Gdi::OUT_DEFAULT_PRECIS,
                                windows::Win32::Graphics::Gdi::CLIP_DEFAULT_PRECIS,
                                windows::Win32::Graphics::Gdi::CLEARTYPE_QUALITY,
                                FF_DONTCARE.0 as u32,
                                face_name(Language::English),
                            );
                            SelectObject(dc, HGDIOBJ(latin.0));
                            fallback_font = Some(latin);
                            label = ime_session::indicator::language_fallback_label(language)
                                .to_owned();
                        }
                    }
                    probe_utf16.clear();
                    SetBkMode(dc, TRANSPARENT);
                    SetTextColor(dc, colorref(palette.text));
                    let mut text: Vec<u16> = label.encode_utf16().collect();
                    if !text.is_empty() {
                        DrawTextW(
                            dc,
                            &mut text,
                            &mut area,
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                        );
                    }
                    SelectObject(dc, previous);
                    let _ = DeleteObject(HGDIOBJ(font.0));
                    if let Some(latin) = fallback_font {
                        let _ = DeleteObject(HGDIOBJ(latin.0));
                    }
                });
                let _ = EndPaint(window, &paint);
            }
            LRESULT(0)
        }
        WM_TIMER => {
            // SAFETY: this window's own timer.
            unsafe {
                let _ = KillTimer(Some(window), TIMER);
                let _ = ShowWindow(window, SW_HIDE);
            }
            LRESULT(0)
        }
        // SAFETY: the default processing of a window of ours.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

/// The box of one thread.
#[derive(Default)]
pub struct Indicator {
    window: Option<HWND>,
}

impl Indicator {
    /// Show `language`'s glyph with its top-left near `caret`, applying
    /// `appearance` (duration, theme override, and box size preset).
    /// Returns where the box went, or `None` if no window could be made.
    pub fn show(
        &mut self,
        language: Language,
        caret: Rect,
        appearance: &easime_config::Appearance,
    ) -> Option<Rect> {
        let window = self.window()?;
        let palette = Palette::resolve(appearance.theme, system_palette());
        let scale = (dpi_at(caret) as f32 / 96.0) * appearance.indicator_size.factor();
        let size = (SIZE as f32 * scale).round().max(16.0) as i32;
        let corner = (size as f32 * 0.25).round() as i32;
        FACE.with(|face| {
            *face.borrow_mut() = Some(Face {
                glyph: language_glyph(language).to_string(),
                language,
                glyph_height: (size as f32 * 0.52).round() as i32,
                corner,
                palette,
            });
        });
        let work = work_area_of(caret);
        let (x, y) = placement::box_position(caret, size, work);
        // SAFETY: our own window; plain numbers.
        unsafe {
            let _ = SetLayeredWindowAttributes(
                window,
                COLORREF(0),
                if palette.high_contrast { 0xFF } else { ALPHA },
                LWA_ALPHA,
            );
            let _ = SetWindowRgn(
                window,
                Some(CreateRoundRectRgn(0, 0, size + 1, size + 1, corner, corner)),
                true,
            );
            let _ = SetWindowPos(
                window,
                Some(HWND_TOPMOST),
                x,
                y,
                size,
                size,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            // Repaint with the new glyph even if the box was still showing.
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(window), None, true);
            SetTimer(Some(window), TIMER, appearance.indicator_ms.max(100), None);
        }
        Some(Rect {
            left: x,
            top: y,
            right: x + size,
            bottom: y + size,
        })
    }

    /// Hide it now.
    pub fn hide(&mut self) {
        if let Some(window) = self.window {
            // SAFETY: our own window.
            unsafe {
                let _ = KillTimer(Some(window), TIMER);
                let _ = ShowWindow(window, SW_HIDE);
            }
        }
    }

    /// Destroy the window on the thread that created it (called on TSF
    /// `Deactivate` as well as `Drop`).
    pub fn destroy(&mut self) {
        if let Some(window) = self.window.take() {
            // SAFETY: our own window, on the thread that made it.
            unsafe {
                let _ = KillTimer(Some(window), TIMER);
                let _ = DestroyWindow(window);
            }
        }
    }

    fn window(&mut self) -> Option<HWND> {
        if self.window.is_none() {
            self.window = create_window();
        }
        self.window
    }
}

impl Drop for Indicator {
    fn drop(&mut self) {
        self.destroy();
        // The class points into this DLL, which may be unloaded after the last
        // service goes: take it away. It fails while another thread's window
        // still uses it, and that thread's drop takes it then.
        let class = CLASS_NAME
            .encode_utf16()
            .chain(Some(0))
            .collect::<Vec<u16>>();
        if let Some(instance) = own_module() {
            // SAFETY: the class name lives for the call.
            unsafe {
                let _ = UnregisterClassW(PCWSTR(class.as_ptr()), Some(instance.into()));
            }
        }
    }
}

/// This DLL's own module handle (a handle found from an address in it).
pub(crate) fn own_module() -> Option<HMODULE> {
    let mut module = HMODULE::default();
    // SAFETY: an address inside this DLL; the reference count is left alone.
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(procedure as *const () as *const u16),
            &mut module,
        )
    }
    .ok()?;
    Some(module)
}

fn create_window() -> Option<HWND> {
    let class = CLASS_NAME
        .encode_utf16()
        .chain(Some(0))
        .collect::<Vec<u16>>();
    // SAFETY: registering and creating a window of our own class; the strings
    // live for the calls. Registering twice fails harmlessly: the class exists.
    unsafe {
        // This DLL's own handle (its file name differs: the installer renames it).
        let instance = own_module()?;
        let description = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(procedure),
            hInstance: instance.into(),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..WNDCLASSEXW::default()
        };
        RegisterClassExW(&description);
        let window = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TRANSPARENT,
            PCWSTR(class.as_ptr()),
            w!("easime"),
            WS_POPUP,
            0,
            0,
            SIZE,
            SIZE,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .ok()?;
        let _ = SetLayeredWindowAttributes(window, COLORREF(0), ALPHA, LWA_ALPHA);
        Some(window)
    }
}

/// The screen's scale in dots per inch (96 is 100%), as this process sees it.
pub(crate) fn dpi() -> i32 {
    // SAFETY: the screen's device context, released at once.
    unsafe {
        let dc = GetDC(None);
        let dpi = GetDeviceCaps(Some(dc), GET_DEVICE_CAPS_INDEX(88)); // LOGPIXELSX
        ReleaseDC(None, dc);
        if dpi > 0 { dpi } else { 96 }
    }
}

/// The scale in dots per inch of the monitor holding `caret`, when this thread
/// is per-monitor DPI aware. Otherwise returns [`dpi()`] so DPI-unaware and
/// system-aware applications keep matching their own coordinate scaling.
pub(crate) fn dpi_at(caret: Rect) -> i32 {
    // SAFETY: plain handles and stack output integers.
    unsafe {
        if GetAwarenessFromDpiAwarenessContext(GetThreadDpiAwarenessContext())
            == DPI_AWARENESS_PER_MONITOR_AWARE
        {
            let monitor = MonitorFromPoint(
                POINT {
                    x: caret.left,
                    y: caret.bottom,
                },
                MONITOR_DEFAULTTONEAREST,
            );
            let mut dpi_x = 0u32;
            let mut dpi_y = 0u32;
            if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_ok()
                && dpi_x > 0
            {
                return dpi_x as i32;
            }
        }
    }
    dpi()
}

/// The usable area of the monitor `caret` is on.
pub(crate) fn work_area_of(caret: Rect) -> Rect {
    // SAFETY: plain numbers and a struct we size ourselves.
    unsafe {
        let monitor = MonitorFromPoint(
            POINT {
                x: caret.left,
                y: caret.bottom,
            },
            MONITOR_DEFAULTTONEAREST,
        );
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..MONITORINFO::default()
        };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            return Rect {
                left: info.rcWork.left,
                top: info.rcWork.top,
                right: info.rcWork.right,
                bottom: info.rcWork.bottom,
            };
        }
    }
    // No answer: a generous area, so only the cursor decides.
    Rect {
        left: i32::MIN / 2,
        top: i32::MIN / 2,
        right: i32::MAX / 2,
        bottom: i32::MAX / 2,
    }
}

/// The text cursor of the foreground window, when it keeps a system caret.
/// Many applications draw their own and have none; then there is no answer.
pub fn system_caret() -> Option<Rect> {
    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..GUITHREADINFO::default()
    };
    // SAFETY: the struct is sized and lives for the call.
    unsafe { GetGUIThreadInfo(0, &mut info) }.ok()?;
    if info.hwndCaret.0.is_null() {
        return None;
    }
    let mut corner = POINT {
        x: info.rcCaret.left,
        y: info.rcCaret.top,
    };
    let mut far = POINT {
        x: info.rcCaret.right,
        y: info.rcCaret.bottom,
    };
    // SAFETY: the window handle came from the system just now.
    unsafe {
        if !ClientToScreen(info.hwndCaret, &mut corner).as_bool()
            || !ClientToScreen(info.hwndCaret, &mut far).as_bool()
        {
            return None;
        }
    }
    Some(Rect {
        left: corner.x,
        top: corner.y,
        right: far.x.max(corner.x + 1),
        bottom: far.y.max(corner.y + 1),
    })
}
