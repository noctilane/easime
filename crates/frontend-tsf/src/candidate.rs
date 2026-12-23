//! The candidate window (Windows): the page of [`crate::page`] next to the text
//! cursor while a conversion (Hanja, kanji) is going on.
//!
//! Like the mode box ([`crate::indicator`]) it is a window of the
//! application's own thread that never takes the focus. It is drawn with GDI
//! in the system colours, with the Windows font of the
//! language being converted, because the same Han character has a different
//! shape in Japanese and in Korean. The chosen candidate is marked by a sign
//! (`>`) as well as its background. Its size follows the screen's scale; a
//! long candidate makes it wider up to a limit, past which the text ends in an
//! ellipsis, so what is cut off is seen to be.

use crate::indicator::{dpi_at, face_name, own_module, work_area_of};
use crate::page::Page;
use crate::placement::{self, Rect};
use crate::theme::{colorref, system_palette};
use ime_core::Language;
use ime_session::Palette;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, CreateSolidBrush,
    DEFAULT_CHARSET, DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteObject,
    DrawTextW, EndPaint, FF_DONTCARE, FW_NORMAL, FillRect, FrameRect, GetDC, GetTextExtentPoint32W,
    HDC, HFONT, HGDIOBJ, InvalidateRect, OUT_DEFAULT_PRECIS, PAINTSTRUCT, ReleaseDC, SelectObject,
    SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetForegroundWindow,
    GetWindowRect, HWND_TOPMOST, MA_NOACTIVATE, RegisterClassExW, SW_HIDE, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, SetWindowPos, ShowWindow, UnregisterClassW, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEWHEEL, WM_PAINT, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, w};

/// The window class, which the tests look for.
pub const CLASS_NAME: &str = "EasimeCandidates";

// Sizes at 96 dpi, multiplied by the display scale. Smaller than the Linux
// window (400 px wide, 34 px rows, 23 px candidates), which is not multiplied:
// at 125-150% the same numbers were too big (real-PC feedback). A page is
// still nine rows, so it is about 300 px high at 100%.
const MIN_WIDTH: i32 = 260;
const MAX_WIDTH: i32 = 720;
const MARGIN: i32 = 10;
const HEADER: i32 = 26;
const ROW: i32 = 28;
const FOOTER: i32 = 24;
const PREVIEW_LINE: i32 = 20;
const NOTICE_LINE: i32 = 18;
const EXTRA_PAD: i32 = 8;
/// Where the candidate starts, after the number.
const CANDIDATE_LEFT: i32 = 40;
const TEXT_SIZE: i32 = 14;
const CANDIDATE_SIZE: i32 = 18;
const FOOTER_SIZE: i32 = 12;

/// What the window procedure draws.
struct Shown {
    page: Page,
    language: Language,
    scale: f32,
    palette: Palette,
    preview_lines: Vec<String>,
    notice_lines: Vec<String>,
}

type ClickHandler = Rc<dyn Fn(usize)>;
type WheelHandler = Rc<dyn Fn(bool)>;

#[derive(Default)]
struct WindowState {
    shown: Option<Shown>,
    on_click: Option<ClickHandler>,
    on_wheel: Option<WheelHandler>,
}

thread_local! {
    static WINDOWS: RefCell<HashMap<usize, WindowState>> = RefCell::new(HashMap::new());
}

fn scaled(value: i32, scale: f32) -> i32 {
    (value as f32 * scale).round() as i32
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// A font of the language at `height` pixels. Deleted by the caller.
fn font(language: Language, height: i32) -> HFONT {
    // SAFETY: plain numbers and a static name.
    unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            FF_DONTCARE.0 as u32,
            face_name(language),
        )
    }
}

/// The width of `text` in `font` on `dc`.
fn measure(dc: HDC, font: HFONT, text: &str) -> i32 {
    // An empty slice's pointer is not an address Windows may read: an empty
    // footer (the reading alone, `Candidates::reading`) took Excel down with
    // an access violation (2026-12-04). Nothing to measure anyway.
    if text.is_empty() {
        return 0;
    }
    let mut size = SIZE::default();
    // SAFETY: a live device context and font; the text lives for the call.
    unsafe {
        let previous = SelectObject(dc, HGDIOBJ(font.0));
        let _ = GetTextExtentPoint32W(dc, &wide(text), &mut size);
        SelectObject(dc, previous);
    }
    size.cx
}

/// Draw `text` in `area`, on one line, cut with an ellipsis if it is too long.
fn draw(dc: HDC, font: HFONT, text: &str, mut area: RECT) {
    // As in `measure`: never hand Windows an empty slice.
    if text.is_empty() {
        return;
    }
    let mut text = wide(text);
    // SAFETY: a live device context and font; the text and area live for the call.
    unsafe {
        let previous = SelectObject(dc, HGDIOBJ(font.0));
        DrawTextW(
            dc,
            &mut text,
            &mut area,
            DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        SelectObject(dc, previous);
    }
}

/// Draw pre-wrapped `text` in `area` without adding an ellipsis.
fn draw_plain(dc: HDC, font: HFONT, text: &str, mut area: RECT) {
    if text.is_empty() {
        return;
    }
    let mut text = wide(text);
    // SAFETY: a live device context and font; the text and area live for the call.
    unsafe {
        let previous = SelectObject(dc, HGDIOBJ(font.0));
        DrawTextW(
            dc,
            &mut text,
            &mut area,
            DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
        );
        SelectObject(dc, previous);
    }
}

fn extra_lines(
    dc: HDC,
    text_font: HFONT,
    candidate_font: HFONT,
    footer_font: HFONT,
    page: &Page,
    width: i32,
    s: impl Fn(i32) -> i32,
) -> (Vec<String>, Vec<String>) {
    let margin = s(MARGIN);
    let inner_w = (width - 2 * margin).max(1) as u32;
    let right_limit = width - margin;
    let mut preview_lines = Vec::new();
    if let Some(selected) = page.rows.iter().find(|row| row.selected) {
        let candidate_end = s(CANDIDATE_LEFT) + measure(dc, candidate_font, &selected.text);
        let text_cut = candidate_end > right_limit;
        let ann_cut = selected.annotation.as_deref().is_some_and(|ann| {
            let left = (candidate_end + margin).max(s(80));
            left + measure(dc, text_font, ann) > right_limit
        });
        if text_cut {
            preview_lines.extend(ime_session::candidate::wrap_text(
                &selected.text,
                inner_w,
                |chunk| measure(dc, text_font, chunk).max(0) as u32,
            ));
        }
        if ann_cut && let Some(ann) = selected.annotation.as_deref() {
            preview_lines.extend(ime_session::candidate::wrap_text(ann, inner_w, |chunk| {
                measure(dc, text_font, chunk).max(0) as u32
            }));
        }
    }
    let notice_lines = page
        .notice
        .as_deref()
        .filter(|text| !text.is_empty())
        .map(|text| {
            ime_session::candidate::wrap_text(text, inner_w, |chunk| {
                measure(dc, footer_font, chunk).max(0) as u32
            })
        })
        .unwrap_or_default();
    (preview_lines, notice_lines)
}

fn paint(dc: HDC, window: HWND, shown: &Shown) {
    let s = |value: i32| scaled(value, shown.scale);
    let palette = &shown.palette;
    let muted = if palette.high_contrast {
        palette.text
    } else {
        palette.muted
    };
    let selected_muted = if palette.high_contrast {
        palette.selected_text
    } else {
        palette.selected_muted
    };
    let border_w = scaled(1, shown.scale).max(1) * if palette.high_contrast { 2 } else { 1 };
    let mut client = RECT::default();
    // SAFETY: our own window and device context.
    unsafe {
        let _ = GetClientRect(window, &mut client);
        let background = CreateSolidBrush(colorref(palette.surface));
        FillRect(dc, &client, background);
        let _ = DeleteObject(HGDIOBJ(background.0));
        let border = CreateSolidBrush(colorref(palette.border));
        for inset in 0..border_w {
            let frame = RECT {
                left: client.left + inset,
                top: client.top + inset,
                right: client.right - inset,
                bottom: client.bottom - inset,
            };
            let _ = FrameRect(dc, &frame, border);
        }
        let _ = DeleteObject(HGDIOBJ(border.0));
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, colorref(muted));
    }
    let width = client.right;
    let text_font = font(shown.language, s(TEXT_SIZE));
    let candidate_font = font(shown.language, s(CANDIDATE_SIZE));
    let footer_font = font(shown.language, s(FOOTER_SIZE));
    let line = |top: i32, height: i32, left: i32, right: i32| RECT {
        left,
        top,
        right,
        bottom: top + height,
    };

    draw(
        dc,
        text_font,
        &shown.page.reading,
        line(0, s(HEADER), s(MARGIN), width - s(MARGIN)),
    );
    for (index, row) in shown.page.rows.iter().enumerate() {
        let top = s(HEADER) + index as i32 * s(ROW);
        if row.selected {
            // SAFETY: as above.
            unsafe {
                let brush = CreateSolidBrush(colorref(palette.selected_bg));
                FillRect(dc, &line(top, s(ROW), s(4), width - s(4)), brush);
                let _ = DeleteObject(HGDIOBJ(brush.0));
            }
        }
        let row_text = if row.selected {
            palette.selected_text
        } else {
            palette.text
        };
        let row_muted = if row.selected { selected_muted } else { muted };
        // SAFETY: setting GDI text color on our own device context.
        unsafe {
            SetTextColor(dc, colorref(row_text));
        }
        draw(
            dc,
            text_font,
            &row.label(),
            line(top, s(ROW), s(8), s(CANDIDATE_LEFT)),
        );
        let candidate_right = match &row.annotation {
            None => width - s(MARGIN),
            Some(_) => {
                (s(CANDIDATE_LEFT) + measure(dc, candidate_font, &row.text)).min(width - s(MARGIN))
            }
        };
        draw(
            dc,
            candidate_font,
            &row.text,
            line(top, s(ROW), s(CANDIDATE_LEFT), candidate_right),
        );
        if let Some(annotation) = &row.annotation {
            let left = (candidate_right + s(MARGIN)).max(s(80));
            // SAFETY: setting GDI text color on our own device context.
            unsafe {
                SetTextColor(dc, colorref(row_muted));
            }
            draw(
                dc,
                text_font,
                annotation,
                line(top, s(ROW), left, width - s(MARGIN)),
            );
        }
    }
    let rows_bottom = s(HEADER) + shown.page.rows.len() as i32 * s(ROW);
    let has_extra = !shown.preview_lines.is_empty() || !shown.notice_lines.is_empty();
    let mut cursor_y = rows_bottom;
    if has_extra {
        // SAFETY: our own device context.
        unsafe {
            let divider = CreateSolidBrush(colorref(palette.border));
            let divider_rect = RECT {
                left: border_w,
                top: rows_bottom,
                right: width - border_w,
                bottom: rows_bottom + scaled(1, shown.scale).max(1),
            };
            FillRect(dc, &divider_rect, divider);
            let _ = DeleteObject(HGDIOBJ(divider.0));
            SetTextColor(dc, colorref(palette.text));
        }
        cursor_y += s(EXTRA_PAD / 2);
        for text in &shown.preview_lines {
            draw_plain(
                dc,
                text_font,
                text,
                line(cursor_y, s(PREVIEW_LINE), s(MARGIN), width - s(MARGIN)),
            );
            cursor_y += s(PREVIEW_LINE);
        }
        for text in &shown.notice_lines {
            draw_plain(
                dc,
                footer_font,
                text,
                line(cursor_y, s(NOTICE_LINE), s(MARGIN), width - s(MARGIN)),
            );
            cursor_y += s(NOTICE_LINE);
        }
        cursor_y += s(EXTRA_PAD / 2);
    }
    if !shown.page.footer.is_empty() {
        // SAFETY: setting GDI text color on our own device context.
        unsafe {
            SetTextColor(dc, colorref(muted));
        }
        draw(
            dc,
            footer_font,
            &shown.page.footer,
            line(cursor_y, s(FOOTER), s(MARGIN), width - s(MARGIN)),
        );
    }
    for font in [text_font, candidate_font, footer_font] {
        // SAFETY: fonts made above, no longer selected.
        unsafe {
            let _ = DeleteObject(HGDIOBJ(font.0));
        }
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
            let mut paint_info = PAINTSTRUCT::default();
            // SAFETY: the standard paint sequence on this window.
            unsafe {
                let dc = BeginPaint(window, &mut paint_info);
                WINDOWS.with(|windows| {
                    if let Some(shown) = windows
                        .borrow()
                        .get(&(window.0 as usize))
                        .and_then(|state| state.shown.as_ref())
                    {
                        paint(dc, window, shown);
                    }
                });
                let _ = EndPaint(window, &paint_info);
            }
            LRESULT(0)
        }
        // A click must not take the focus from the text being converted.
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDOWN => LRESULT(0),
        WM_LBUTTONUP => {
            let x = (lparam.0 & 0xffff) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
            let mut client = RECT::default();
            // SAFETY: our own window.
            let inside = unsafe { GetClientRect(window, &mut client) }.is_ok()
                && x >= client.left
                && x < client.right
                && y >= client.top
                && y < client.bottom;
            let hit = if inside {
                WINDOWS.with(|windows| {
                    windows
                        .borrow()
                        .get(&(window.0 as usize))
                        .and_then(|state| {
                            let shown = state.shown.as_ref()?;
                            let row = crate::page::row_at(
                                y,
                                scaled(HEADER, shown.scale),
                                scaled(ROW, shown.scale),
                                shown.page.rows.len(),
                            )?;
                            let index = shown.page.rows.get(row)?.index;
                            Some((index, state.on_click.clone()?))
                        })
                })
            } else {
                None
            };
            if let Some((index, handler)) = hit {
                handler(index);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xffff) as i16;
            if delta != 0 {
                let forward = delta < 0;
                let handler = WINDOWS.with(|windows| {
                    windows
                        .borrow()
                        .get(&(window.0 as usize))
                        .and_then(|state| state.on_wheel.clone())
                });
                if let Some(handler) = handler {
                    handler(forward);
                }
            }
            LRESULT(0)
        }
        // SAFETY: the default processing of a window of ours.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

/// Somewhere to put the window when the application says nothing about its
/// cursor: near the top left of the window in front, so the candidates are
/// seen rather than chosen blind.
pub fn fallback_anchor() -> Option<Rect> {
    let mut area = RECT::default();
    // SAFETY: plain queries.
    unsafe {
        let window = GetForegroundWindow();
        if window.is_invalid() {
            return None;
        }
        GetWindowRect(window, &mut area).ok()?;
    }
    Some(Rect {
        left: area.left + 16,
        top: area.top + 16,
        right: area.left + 18,
        bottom: area.top + 36,
    })
}

/// The candidate window of one thread.
#[derive(Default)]
pub struct CandidateWindow {
    window: Option<HWND>,
    on_click: Option<ClickHandler>,
    on_wheel: Option<WheelHandler>,
}

impl CandidateWindow {
    /// Show `page` (candidates of `language`) next to `caret`, applying the
    /// configured theme override and candidate size preset. Returns where the
    /// window went, or `None` if it could not be shown.
    pub fn show(
        &mut self,
        page: &Page,
        language: Language,
        caret: Rect,
        theme: easime_config::ThemeMode,
        size_scale: easime_config::UiScale,
    ) -> Option<Rect> {
        let window = self.window()?;
        let scale = (dpi_at(caret) as f32 / 96.0) * size_scale.factor();
        let s = |value: i32| scaled(value, scale);

        // As wide as the widest line needs, within the limits.
        // SAFETY: the window's own device context, released below.
        let dc = unsafe { GetDC(Some(window)) };
        let (text_font, candidate_font, footer_font) = (
            font(language, s(TEXT_SIZE)),
            font(language, s(CANDIDATE_SIZE)),
            font(language, s(FOOTER_SIZE)),
        );
        let mut widest =
            measure(dc, text_font, &page.reading).max(measure(dc, footer_font, &page.footer));
        for row in &page.rows {
            let mut needed = s(CANDIDATE_LEFT) + measure(dc, candidate_font, &row.text);
            if let Some(annotation) = &row.annotation {
                needed = needed.max(s(80) - s(MARGIN)) + s(MARGIN);
                needed += measure(dc, text_font, annotation);
            }
            widest = widest.max(needed);
        }
        let width = (widest + 2 * s(MARGIN)).clamp(s(MIN_WIDTH), s(MAX_WIDTH));
        let (preview_lines, notice_lines) =
            extra_lines(dc, text_font, candidate_font, footer_font, page, width, s);
        // SAFETY: fonts made above; the device context taken above.
        unsafe {
            for font in [text_font, candidate_font, footer_font] {
                let _ = DeleteObject(HGDIOBJ(font.0));
            }
            ReleaseDC(Some(window), dc);
        }
        let has_extra = !preview_lines.is_empty() || !notice_lines.is_empty();
        let extra_h = if has_extra {
            s(EXTRA_PAD)
                + preview_lines.len() as i32 * s(PREVIEW_LINE)
                + notice_lines.len() as i32 * s(NOTICE_LINE)
        } else {
            0
        };
        let footer_h = if page.footer.is_empty() { 0 } else { s(FOOTER) };
        let height = s(HEADER) + page.rows.len() as i32 * s(ROW) + extra_h + footer_h;
        let palette = Palette::resolve(theme, system_palette());

        WINDOWS.with(|windows| {
            let mut windows = windows.borrow_mut();
            let state = windows.entry(window.0 as usize).or_default();
            state.shown = Some(Shown {
                page: page.clone(),
                language,
                scale,
                palette,
                preview_lines,
                notice_lines,
            });
            state.on_click = self.on_click.clone();
            state.on_wheel = self.on_wheel.clone();
        });
        let (x, y) = placement::window_position(caret, width, height, work_area_of(caret));
        // SAFETY: our own window; plain numbers.
        unsafe {
            SetWindowPos(
                window,
                Some(HWND_TOPMOST),
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
            .ok()?;
            // Repaint with the new page even if the window was showing.
            let _ = InvalidateRect(Some(window), None, true);
        }
        Some(Rect {
            left: x,
            top: y,
            right: x + width,
            bottom: y + height,
        })
    }

    /// Hide it (the conversion is over).
    pub fn hide(&mut self) {
        if let Some(window) = self.window {
            // SAFETY: our own window.
            unsafe {
                let _ = ShowWindow(window, SW_HIDE);
            }
            WINDOWS.with(|windows| {
                if let Some(state) = windows.borrow_mut().get_mut(&(window.0 as usize)) {
                    state.shown = None;
                }
            });
        }
    }

    /// Set the callback run when a candidate row is clicked (with its
    /// zero-based index in the active candidate list).
    pub fn set_click_handler(&mut self, handler: Option<ClickHandler>) {
        self.on_click = handler.clone();
        if let Some(window) = self.window {
            WINDOWS.with(|windows| {
                windows
                    .borrow_mut()
                    .entry(window.0 as usize)
                    .or_default()
                    .on_click = handler;
            });
        }
    }

    /// Set the callback run when the mouse wheel scrolls over the window
    /// (`true` = next page, `false` = previous page).
    pub fn set_wheel_handler(&mut self, handler: Option<WheelHandler>) {
        self.on_wheel = handler.clone();
        if let Some(window) = self.window {
            WINDOWS.with(|windows| {
                windows
                    .borrow_mut()
                    .entry(window.0 as usize)
                    .or_default()
                    .on_wheel = handler;
            });
        }
    }

    /// Destroy the window on the thread that made it (TSF `Deactivate`, drop).
    pub fn destroy(&mut self) {
        self.on_click = None;
        self.on_wheel = None;
        if let Some(window) = self.window.take() {
            WINDOWS.with(|windows| windows.borrow_mut().remove(&(window.0 as usize)));
            // SAFETY: our own window, on the thread that made it.
            unsafe {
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

impl Drop for CandidateWindow {
    fn drop(&mut self) {
        self.destroy();
        // As for the mode box: the class points into this DLL; it fails while
        // another thread's window still uses it, and that thread takes it then.
        let class: Vec<u16> = CLASS_NAME.encode_utf16().chain(Some(0)).collect();
        if let Some(instance) = own_module() {
            // SAFETY: the class name lives for the call.
            unsafe {
                let _ = UnregisterClassW(PCWSTR(class.as_ptr()), Some(instance.into()));
            }
        }
    }
}

fn create_window() -> Option<HWND> {
    let class: Vec<u16> = CLASS_NAME.encode_utf16().chain(Some(0)).collect();
    // SAFETY: registering and creating a window of our own class; the strings
    // live for the calls. Registering twice fails harmlessly: the class exists.
    unsafe {
        let instance = own_module()?;
        let description = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(procedure),
            hInstance: instance.into(),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..WNDCLASSEXW::default()
        };
        RegisterClassExW(&description);
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            PCWSTR(class.as_ptr()),
            w!("easime"),
            WS_POPUP,
            0,
            0,
            MIN_WIDTH,
            HEADER + ROW + FOOTER,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .ok()
    }
}
