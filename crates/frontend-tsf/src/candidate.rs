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

use crate::indicator::{dpi_at, work_area_of};
use crate::page::Page;
use crate::placement::{self, Rect};
use crate::theme::system_palette;
use crate::window::{Class, Font, buffered, fill};
use ime_core::Language;
use ime_session::Palette;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, EndPaint, FW_NORMAL,
    GetDC, HDC, InvalidateRect, PAINTSTRUCT, ReleaseDC, SetBkMode, TRANSPARENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DestroyWindow, GetClientRect, GetForegroundWindow, GetWindowRect, HWND_TOPMOST,
    MA_NOACTIVATE, SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowPos, ShowWindow,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEWHEEL, WM_PAINT, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::w;

/// The class of the window. The tests look for its name.
const CLASS: Class = Class {
    name: w!("EasimeCandidates"),
    procedure,
};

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
/// Where the annotation starts at the earliest.
const ANNOTATION_LEFT: i32 = 80;
const TEXT_SIZE: i32 = 14;
const CANDIDATE_SIZE: i32 = 18;
const FOOTER_SIZE: i32 = 12;

/// The fonts of a window. Kept from one key to the next: they change only with
/// the language, the screen's scale and the size the user chose.
struct Fonts {
    language: Language,
    scale: f32,
    text: Font,
    candidate: Font,
    footer: Font,
}

impl Fonts {
    fn new(language: Language, scale: f32) -> Self {
        let font = |size| Font::new(language, scaled(size, scale), FW_NORMAL);
        Self {
            language,
            scale,
            text: font(TEXT_SIZE),
            candidate: font(CANDIDATE_SIZE),
            footer: font(FOOTER_SIZE),
        }
    }

    fn px(&self, value: i32) -> i32 {
        scaled(value, self.scale)
    }

    /// Where the annotation starts after a candidate that ends at `end`.
    fn annotation_left(&self, end: i32) -> i32 {
        (end + self.px(MARGIN)).max(self.px(ANNOTATION_LEFT))
    }

    /// As wide as the widest line of `page` needs, within the limits.
    fn width_for(&self, dc: HDC, page: &Page) -> i32 {
        let margin = self.px(MARGIN);
        let mut right = margin
            + self
                .text
                .width(dc, &page.reading)
                .max(self.footer.width(dc, &page.footer));
        for row in &page.rows {
            let mut end = self.px(CANDIDATE_LEFT) + self.candidate.width(dc, &row.text);
            if let Some(annotation) = &row.annotation {
                end = self.annotation_left(end) + self.text.width(dc, annotation);
            }
            right = right.max(margin + end);
        }
        (right + margin).clamp(self.px(MIN_WIDTH), self.px(MAX_WIDTH))
    }

    /// The selected candidate and its annotation in full, when the row of a
    /// window of `width` cuts them; and the notice. Both in lines that fit.
    fn extra_lines(&self, dc: HDC, page: &Page, width: i32) -> (Vec<String>, Vec<String>) {
        let limit = width - self.px(MARGIN);
        let inside = (width - 2 * self.px(MARGIN)).max(1) as u32;
        let wrap = |font: &Font, text: &str| {
            ime_session::candidate::wrap_text(text, inside, |chunk| {
                font.width(dc, chunk).max(0) as u32
            })
        };
        let mut preview = Vec::new();
        if let Some(row) = page.rows.iter().find(|row| row.selected) {
            let end = self.px(CANDIDATE_LEFT) + self.candidate.width(dc, &row.text);
            if end > limit {
                preview.extend(wrap(&self.text, &row.text));
            }
            if let Some(annotation) = &row.annotation
                && self.annotation_left(end) + self.text.width(dc, annotation) > limit
            {
                preview.extend(wrap(&self.text, annotation));
            }
        }
        let notice = page
            .notice
            .as_deref()
            .filter(|text| !text.is_empty())
            .map(|text| wrap(&self.footer, text))
            .unwrap_or_default();
        (preview, notice)
    }
}

/// What the window procedure draws.
struct Shown {
    page: Page,
    fonts: Rc<Fonts>,
    palette: Palette,
    preview_lines: Vec<String>,
    notice_lines: Vec<String>,
}

impl Shown {
    /// The height of the preview and the notice, zero without either.
    fn extra_height(&self) -> i32 {
        if self.preview_lines.is_empty() && self.notice_lines.is_empty() {
            return 0;
        }
        self.fonts.px(EXTRA_PAD)
            + self.preview_lines.len() as i32 * self.fonts.px(PREVIEW_LINE)
            + self.notice_lines.len() as i32 * self.fonts.px(NOTICE_LINE)
    }

    fn height(&self) -> i32 {
        let footer = if self.page.footer.is_empty() {
            0
        } else {
            self.fonts.px(FOOTER)
        };
        self.fonts.px(HEADER)
            + self.page.rows.len() as i32 * self.fonts.px(ROW)
            + self.extra_height()
            + footer
    }
}

type ClickHandler = Rc<dyn Fn(usize)>;
type WheelHandler = Rc<dyn Fn(bool)>;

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

/// Draw the window, `width` by `height` pixels, on `dc`.
fn paint(dc: HDC, width: i32, height: i32, shown: &Shown) {
    let fonts = &*shown.fonts;
    let s = |value: i32| fonts.px(value);
    let palette = &shown.palette;
    // High contrast has no muted text.
    let (muted, selected_muted) = if palette.high_contrast {
        (palette.text, palette.selected_text)
    } else {
        (palette.muted, palette.selected_muted)
    };
    let line = |top: i32, height: i32, left: i32, right: i32| RECT {
        left,
        top,
        right,
        bottom: top + height,
    };
    let hairline = s(1).max(1);
    let border = hairline * if palette.high_contrast { 2 } else { 1 };
    // The frame, and the inside on top of it.
    fill(dc, line(0, height, 0, width), palette.border);
    let inside = line(border, height - 2 * border, border, width - border);
    fill(dc, inside, palette.surface);
    // SAFETY: a live device context.
    unsafe { SetBkMode(dc, TRANSPARENT) };

    // A line that does not fit ends in an ellipsis; wrapped ones always fit.
    let wrapped = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX;
    let cut = wrapped | DT_END_ELLIPSIS;
    let (left, right) = (s(MARGIN), width - s(MARGIN));

    let reading = line(0, s(HEADER), left, right);
    fonts
        .text
        .draw(dc, &shown.page.reading, reading, muted, cut);
    let mut y = s(HEADER);
    for row in &shown.page.rows {
        let (text, muted) = if row.selected {
            fill(dc, line(y, s(ROW), s(4), width - s(4)), palette.selected_bg);
            (palette.selected_text, selected_muted)
        } else {
            (palette.text, muted)
        };
        let number = line(y, s(ROW), s(8), s(CANDIDATE_LEFT));
        fonts.text.draw(dc, &row.label(), number, text, cut);
        let end = match &row.annotation {
            None => right,
            Some(_) => right.min(s(CANDIDATE_LEFT) + fonts.candidate.width(dc, &row.text)),
        };
        let candidate = line(y, s(ROW), s(CANDIDATE_LEFT), end);
        fonts.candidate.draw(dc, &row.text, candidate, text, cut);
        if let Some(annotation) = &row.annotation {
            let area = line(y, s(ROW), fonts.annotation_left(end), right);
            fonts.text.draw(dc, annotation, area, muted, cut);
        }
        y += s(ROW);
    }
    let footer_top = y + shown.extra_height();
    if footer_top > y {
        fill(
            dc,
            line(y, hairline, border, width - border),
            palette.border,
        );
        y += s(EXTRA_PAD / 2);
        for (lines, font, height) in [
            (&shown.preview_lines, &fonts.text, s(PREVIEW_LINE)),
            (&shown.notice_lines, &fonts.footer, s(NOTICE_LINE)),
        ] {
            for text in lines {
                font.draw(
                    dc,
                    text,
                    line(y, height, left, right),
                    palette.text,
                    wrapped,
                );
                y += height;
            }
        }
    }
    let footer = line(footer_top, s(FOOTER), left, right);
    fonts
        .footer
        .draw(dc, &shown.page.footer, footer, muted, cut);
}

/// Change what is kept of `window`, if it is still there.
/// (Nothing is, for a window that goes when its thread ends.) What `change`
/// takes out and returns is dropped outside the borrow.
fn with_state<R>(window: HWND, change: impl FnOnce(&mut WindowState) -> R) -> Option<R> {
    WINDOWS
        .try_with(|windows| {
            windows
                .borrow_mut()
                .get_mut(&(window.0 as usize))
                .map(change)
        })
        .ok()
        .flatten()
}

/// The candidate at the client position (`x`, `y`) of `window`, and who is to
/// hear about a click on it. Called after the borrow: the handler changes the
/// candidates, and with them what is kept of the window.
fn clicked(window: HWND, x: i32, y: i32) -> Option<(usize, ClickHandler)> {
    let mut client = RECT::default();
    // SAFETY: our own window.
    unsafe { GetClientRect(window, &mut client) }.ok()?;
    if !(client.left..client.right).contains(&x) || !(client.top..client.bottom).contains(&y) {
        return None;
    }
    with_state(window, |state| {
        let shown = state.shown.as_ref()?;
        let row = crate::page::row_at(
            y,
            shown.fonts.px(HEADER),
            shown.fonts.px(ROW),
            shown.page.rows.len(),
        )?;
        Some((shown.page.rows.get(row)?.index, state.on_click.clone()?))
    })?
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
                let mut client = RECT::default();
                let _ = GetClientRect(window, &mut client);
                let (width, height) = (client.right, client.bottom);
                with_state(window, |state| {
                    if let Some(shown) = &state.shown {
                        buffered(dc, width, height, |dc| paint(dc, width, height, shown));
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
            if let Some((index, handler)) = clicked(window, x, y) {
                handler(index);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xffff) as i16;
            let handler = with_state(window, |state| state.on_wheel.clone()).flatten();
            if delta != 0
                && let Some(handler) = handler
            {
                handler(delta < 0);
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
    fonts: Option<Rc<Fonts>>,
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
        let fonts = self.fonts(language, scale);
        // SAFETY: the window's own device context, released below.
        let dc = unsafe { GetDC(Some(window)) };
        let width = fonts.width_for(dc, page);
        let (preview_lines, notice_lines) = fonts.extra_lines(dc, page, width);
        // SAFETY: the device context taken above.
        unsafe { ReleaseDC(Some(window), dc) };
        let shown = Shown {
            page: page.clone(),
            fonts,
            palette: Palette::resolve(theme, system_palette()),
            preview_lines,
            notice_lines,
        };
        let height = shown.height();
        with_state(window, |state| state.shown = Some(shown));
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
            // Repaint with the new page even if the window was showing. All of
            // it is drawn, so nothing is to be erased first.
            let _ = InvalidateRect(Some(window), None, false);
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
            with_state(window, |state| state.shown = None);
        }
    }

    /// Set the callback run when a candidate row is clicked (with its
    /// zero-based index in the active candidate list).
    pub fn set_click_handler(&mut self, handler: Option<ClickHandler>) {
        self.on_click = handler.clone();
        if let Some(window) = self.window {
            // The old handler holds the service.
            drop(with_state(window, |state| {
                std::mem::replace(&mut state.on_click, handler)
            }));
        }
    }

    /// Set the callback run when the mouse wheel scrolls over the window
    /// (`true` = next page, `false` = previous page).
    pub fn set_wheel_handler(&mut self, handler: Option<WheelHandler>) {
        self.on_wheel = handler.clone();
        if let Some(window) = self.window {
            drop(with_state(window, |state| {
                std::mem::replace(&mut state.on_wheel, handler)
            }));
        }
    }

    /// Destroy the window on the thread that made it (TSF `Deactivate`, drop).
    pub fn destroy(&mut self) {
        self.on_click = None;
        self.on_wheel = None;
        self.fonts = None;
        if let Some(window) = self.window.take() {
            let state =
                WINDOWS.try_with(|windows| windows.borrow_mut().remove(&(window.0 as usize)));
            drop(state);
            // SAFETY: our own window, on the thread that made it.
            unsafe {
                let _ = DestroyWindow(window);
            }
        }
    }

    fn window(&mut self) -> Option<HWND> {
        if self.window.is_none() {
            let extended = WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
            self.window = CLASS.window(extended, WS_POPUP, None);
            if let Some(window) = self.window {
                let state = WindowState {
                    shown: None,
                    on_click: self.on_click.clone(),
                    on_wheel: self.on_wheel.clone(),
                };
                WINDOWS.with(|windows| windows.borrow_mut().insert(window.0 as usize, state));
            }
        }
        self.window
    }

    fn fonts(&mut self, language: Language, scale: f32) -> Rc<Fonts> {
        match &self.fonts {
            Some(fonts) if fonts.language == language && fonts.scale == scale => fonts.clone(),
            _ => self
                .fonts
                .insert(Rc::new(Fonts::new(language, scale)))
                .clone(),
        }
    }
}

impl Drop for CandidateWindow {
    fn drop(&mut self) {
        self.destroy();
        CLASS.unregister();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::page;
    use easime_config::{ThemeMode, UiScale};
    use ime_core::CandidateList;
    use windows::Win32::Graphics::Gdi::{CLR_INVALID, GetPixel};
    use windows::Win32::System::Threading::{GR_GDIOBJECTS, GetCurrentProcess, GetGuiResources};
    use windows::Win32::UI::WindowsAndMessaging::SendMessageW;

    fn list(selected: usize) -> CandidateList {
        CandidateList {
            items: ["你好", "你", "尼"].map(String::from).to_vec(),
            annotations: vec![String::new(), "a note".into()],
            selected,
            while_typing: true,
            ..CandidateList::default()
        }
    }

    const CARET: Rect = Rect {
        left: 100,
        top: 100,
        right: 102,
        bottom: 120,
    };

    fn show(window: &mut CandidateWindow, language: Language, selected: usize) -> Rect {
        let page = page(&list(selected), "ni'hao").unwrap();
        window
            .show(&page, language, CARET, ThemeMode::Dark, UiScale::default())
            .expect("a candidate window")
    }

    /// Typing Chinese draws this window with every key, in a program that may
    /// run for weeks: nothing of what Windows lends for it is kept.
    #[test]
    fn drawing_over_and_over_keeps_nothing() {
        let mut window = CandidateWindow::default();
        let count = || {
            // SAFETY: a plain query about this process.
            unsafe { GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS) }
        };
        let mut draw = |times: usize| {
            for n in 0..times {
                let language = [Language::ChineseSimplified, Language::Japanese][n / 4 % 2];
                show(&mut window, language, n % 3);
                // SAFETY: our own window, painted now.
                unsafe { SendMessageW(window.window.unwrap(), WM_PAINT, None, None) };
            }
        };
        draw(20);
        let before = count();
        draw(400);
        // Other tests of this process make windows at the same time.
        let after = count();
        assert!(after < before + 100, "{before} objects, then {after}");
    }

    #[test]
    fn the_fonts_are_made_again_only_for_another_language_or_scale() {
        let mut window = CandidateWindow::default();
        let first = window.fonts(Language::ChineseSimplified, 1.5);
        assert!(Rc::ptr_eq(
            &first,
            &window.fonts(Language::ChineseSimplified, 1.5)
        ));
        let other = window.fonts(Language::ChineseTraditional, 1.5);
        assert!(!Rc::ptr_eq(&first, &other));
        assert!(!Rc::ptr_eq(
            &other,
            &window.fonts(Language::ChineseTraditional, 1.0)
        ));
    }

    #[test]
    fn the_marked_row_the_frame_and_the_text_are_drawn() {
        let mut window = CandidateWindow::default();
        let area = show(&mut window, Language::ChineseSimplified, 1);
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        let hwnd = window.window.unwrap();
        let palette = Palette::resolve(ThemeMode::Dark, system_palette());
        // SAFETY: the window's own device context, released below.
        let screen = unsafe { GetDC(Some(hwnd)) };
        buffered(screen, width, height, |dc| {
            with_state(hwnd, |state| {
                let shown = state.shown.as_ref().expect("the page");
                paint(dc, width, height, shown);
                // SAFETY: a live device context of this size.
                let at = |x, y| unsafe { GetPixel(dc, x, y) };
                assert_ne!(at(0, 0).0, CLR_INVALID);
                let color = |rgb| crate::theme::colorref(rgb).0;
                assert_eq!(at(0, 0).0, color(palette.border));
                assert_eq!(at(width - 1, height - 1).0, color(palette.border));
                let middle = |row: i32| {
                    shown.fonts.px(HEADER) + row * shown.fonts.px(ROW) + shown.fonts.px(ROW) / 2
                };
                let beside = width - shown.fonts.px(MARGIN) / 2 - 1;
                assert_eq!(at(beside, middle(0)).0, color(palette.surface));
                assert_eq!(at(beside, middle(1)).0, color(palette.selected_bg));
                assert_eq!(at(beside, middle(2)).0, color(palette.surface));
                for row in 0..3 {
                    let background = at(beside, middle(row));
                    let from = shown.fonts.px(CANDIDATE_LEFT);
                    let ink = (from..from + shown.fonts.px(CANDIDATE_SIZE))
                        .any(|x| at(x, middle(row)) != background);
                    assert!(ink, "row {row} has a candidate");
                }
            });
        });
        // SAFETY: the device context taken above.
        unsafe { ReleaseDC(Some(hwnd), screen) };
    }
}
