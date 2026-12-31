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
use crate::window::{Class, Font};
use ime_core::Language;
use ime_session::Palette;
use ime_session::indicator::{language_fallback_label, language_glyph};
use std::cell::RefCell;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, CreatePen, CreateRoundRectRgn, CreateSolidBrush, DT_CENTER,
    DT_SINGLELINE, DT_VCENTER, DeleteObject, EndPaint, FW_BOLD, GET_DEVICE_CAPS_INDEX,
    GGI_MARK_NONEXISTING_GLYPHS, GetDC, GetDeviceCaps, GetGlyphIndicesW, GetMonitorInfoW, HDC,
    HGDIOBJ, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, PAINTSTRUCT,
    PS_SOLID, ReleaseDC, RoundRect, SelectObject, SetBkMode, SetWindowRgn, TRANSPARENT,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_PER_MONITOR_AWARE, GetAwarenessFromDpiAwarenessContext, GetDpiForMonitor,
    GetThreadDpiAwarenessContext, MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DestroyWindow, GUITHREADINFO, GetClientRect, GetGUIThreadInfo, HWND_TOPMOST,
    KillTimer, LWA_ALPHA, SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetLayeredWindowAttributes,
    SetTimer, SetWindowPos, ShowWindow, WM_PAINT, WM_TIMER, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{PCWSTR, w};

/// The class of the window. The tests look for its name.
const CLASS: Class = Class {
    name: w!("EasimeIndicator"),
    procedure,
};

/// The box's size at 96 dpi. Smaller than the 48 px box of the Linux daemon,
/// because this one is then multiplied by the display scale (a 150% display
/// made 48 px into 72 px, too big next to the text; real-PC feedback).
const SIZE: i32 = 32;
/// Slightly see-through, like the Linux box (0xE0 of 0xFF).
const ALPHA: u8 = 0xE0;
const TIMER: usize = 1;

/// What the window procedure draws.
struct Face {
    language: Language,
    /// Pixel height of the glyph.
    glyph_height: i32,
    corner: i32,
    palette: Palette,
}

thread_local! {
    static FACE: RefCell<Option<Face>> = const { RefCell::new(None) };
}

/// Whether the font of `language` really has `glyph` (Windows takes another
/// font when that one is not installed, and it may not).
fn has_glyph(dc: HDC, font: &Font, glyph: char) -> bool {
    let mut units = [0u16; 2];
    // A letter of two units is asked for by neither index: taken as there.
    if glyph.encode_utf16(&mut units).len() != 1 {
        return true;
    }
    let mut index = 0u16;
    let found = font.on(dc, || {
        // SAFETY: one unit in, one index out, both live for the call.
        unsafe {
            GetGlyphIndicesW(
                dc,
                PCWSTR(units.as_ptr()),
                1,
                &mut index,
                GGI_MARK_NONEXISTING_GLYPHS,
            )
        }
    });
    found != u32::MAX && index != 0xFFFF
}

fn draw(dc: HDC, window: HWND, face: &Face) {
    let palette = &face.palette;
    let mut area = RECT::default();
    // SAFETY: our own window and device context; what is made here is freed.
    unsafe {
        let _ = GetClientRect(window, &mut area);
        let brush = CreateSolidBrush(colorref(palette.surface));
        let thickness = if palette.high_contrast { 2 } else { 1 };
        let pen = CreatePen(PS_SOLID, thickness, colorref(palette.border));
        let previous = [
            SelectObject(dc, HGDIOBJ(brush.0)),
            SelectObject(dc, HGDIOBJ(pen.0)),
        ];
        let corner = face.corner;
        let _ = RoundRect(dc, 0, 0, area.right, area.bottom, corner, corner);
        for object in previous {
            SelectObject(dc, object);
        }
        let _ = DeleteObject(HGDIOBJ(brush.0));
        let _ = DeleteObject(HGDIOBJ(pen.0));
        SetBkMode(dc, TRANSPARENT);
    }
    let mut font = Font::new(face.language, face.glyph_height, FW_BOLD);
    let glyph = language_glyph(face.language);
    let label = if has_glyph(dc, &font, glyph) {
        glyph.to_string()
    } else {
        font = Font::new(Language::English, face.glyph_height * 4 / 5, FW_BOLD);
        language_fallback_label(face.language).to_owned()
    };
    let format = DT_CENTER | DT_VCENTER | DT_SINGLELINE;
    font.draw(dc, &label, area, palette.text, format);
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
                    if let Some(face) = face.borrow().as_ref() {
                        draw(dc, window, face);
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
            // The region belongs to Windows once the window has it.
            let region = CreateRoundRectRgn(0, 0, size + 1, size + 1, corner, corner);
            if SetWindowRgn(window, Some(region), true) == 0 {
                let _ = DeleteObject(HGDIOBJ(region.0));
            }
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
            let _ = InvalidateRect(Some(window), None, true);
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
            self.window = CLASS.window(
                WS_EX_TOPMOST
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW
                    | WS_EX_LAYERED
                    | WS_EX_TRANSPARENT,
                WS_POPUP,
                None,
            );
        }
        self.window
    }
}

impl Drop for Indicator {
    fn drop(&mut self) {
        self.destroy();
        CLASS.unregister();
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
