//! A numbered candidate page drawn into the existing input-panel surface.
//!
//! **OS-specific: drawing.** What is listed (items, selection, page) is shared
//! (`ime_core::CandidateList`); painting it into a pixel buffer is this
//! frontend's. The painter itself needs nothing from Wayland and another frontend
//! could reuse it, but none does yet (`docs/platforms.md`).

use crate::font::{Fonts, SystemFont, font_order};
use crate::indicator::Bitmap;
use ab_glyph::{Font, GlyphId, OutlinedGlyph, PxScale, ScaleFont, point};
use ime_core::{CandidateList, Language};
use ime_session::Palette;
use std::cell::OnceCell;
use std::collections::HashMap;
use std::ops::Range;

/// The narrowest window, and the widest: a long candidate or annotation makes
/// the window wider up to the limit, past which the text ends in an ellipsis,
/// so what is cut off is visible as cut off.
const WIDTH: u32 = 400;
const MAX_WIDTH: u32 = 960;
const CLIPBOARD_WIDTH: u32 = 520;
/// Space left and right of the text.
const MARGIN: f32 = 12.0;
const ROW: u32 = 34;
const HEADER: u32 = 34;
const FOOTER: u32 = 30;
const PREVIEW_LINE: u32 = 24;
const NOTICE_LINE: u32 = 22;
const EXTRA_PAD: u32 = 8;
/// Text sizes: the candidates, the rest of the rows, and notices and keys.
const CANDIDATE: f32 = 23.0;
const BODY: f32 = 17.0;
const SMALL: f32 = 14.0;
#[cfg(test)]
const BACKGROUND: [u8; 3] = [0x20, 0x22, 0x26];
#[cfg(test)]
const SELECTED: [u8; 3] = [0x35, 0x55, 0x75];

/// Draws the windows with the system's fonts.
pub struct Painter {
    /// Looked up when a window first needs them: most people never need the
    /// fonts of all languages, and a search can go through every font.
    fonts: HashMap<Language, OnceCell<Option<SystemFont>>>,
}

impl Painter {
    pub fn new() -> Self {
        Self {
            fonts: font_order(Language::English)
                .into_iter()
                .map(|language| (language, OnceCell::new()))
                .collect(),
        }
    }

    pub fn available(&self) -> bool {
        // Any font will do, and this one is the smallest to load.
        self.ruler(Language::English, 1, 1.0).is_some()
    }

    fn font(&self, language: Language) -> Option<&SystemFont> {
        self.fonts
            .get(&language)?
            .get_or_init(|| Fonts::system().font_of(language))
            .as_ref()
    }

    #[cfg(test)]
    pub fn render(
        &self,
        list: &CandidateList,
        reading: &str,
        language: Language,
    ) -> Option<Bitmap> {
        self.render_scaled(list, reading, language, 1)
    }

    #[cfg(test)]
    pub fn render_scaled(
        &self,
        list: &CandidateList,
        reading: &str,
        language: Language,
        scale: u32,
    ) -> Option<Bitmap> {
        self.render_scaled_with_palette(list, reading, language, scale, &Palette::dark(), None)
    }

    #[cfg(test)]
    pub fn render_scaled_with_palette(
        &self,
        list: &CandidateList,
        reading: &str,
        language: Language,
        scale: u32,
        palette: &Palette,
        notice: Option<&str>,
    ) -> Option<Bitmap> {
        self.render_with_options(list, reading, language, scale, 1.0, palette, notice)
    }

    /// The candidate window: the reading, one page of `list`, the full text of
    /// what does not fit, `notice`, and the keys.
    #[allow(clippy::too_many_arguments)]
    pub fn render_with_options(
        &self,
        list: &CandidateList,
        reading: &str,
        language: Language,
        scale: u32,
        ui_scale: f32,
        palette: &Palette,
        notice: Option<&str>,
    ) -> Option<Bitmap> {
        let ruler = self.ruler(language, scale, ui_scale)?;
        if list.items.is_empty() || list.selected >= list.items.len() {
            return None;
        }
        let s = ruler.s;
        let (header, row_h) = (ruler.px(HEADER), ruler.px(ROW));
        let (start, end) = (list.page_start(), list.page_end());
        let labels: Vec<String> = list.items[start..end]
            .iter()
            .map(|item| ruler.label(item))
            .collect();
        let footer = ime_session::candidate::footer(list);
        let width = ruler.width_for(list, reading, &labels, &footer);
        let preview = ruler.cut_off(list, &labels[list.selected - start], width);
        let notice = notice
            .map(|text| ruler.wrap(text, width, SMALL))
            .unwrap_or_default();
        let has_extra = !preview.is_empty() || !notice.is_empty();
        let extra_h = if has_extra {
            ruler.px(EXTRA_PAD)
                + preview.len() as u32 * ruler.px(PREVIEW_LINE)
                + notice.len() as u32 * ruler.px(NOTICE_LINE)
        } else {
            0
        };
        let rows_bottom = header + (end - start) as u32 * row_h;
        let height = rows_bottom + extra_h + ruler.px(FOOTER);

        let mut canvas = Canvas::new(&ruler, width, height, palette);
        let colors = canvas.colors;
        canvas.text(reading, 12.0 * s, 24.0 * s, BODY, colors.muted);
        let pad = (4 * ruler.su).max(canvas.border);
        for (row, (index, label)) in (start..end).zip(&labels).enumerate() {
            let top = header + row as u32 * row_h;
            let (mark, text, muted) = if index == list.selected {
                canvas.fill(pad..width - pad, top..top + row_h, colors.selected_bg);
                ('>', colors.selected_text, colors.selected_muted)
            } else {
                (' ', colors.text, colors.muted)
            };
            let top = top as f32;
            let number = format!("{mark} {}", row + 1);
            canvas.text(&number, 10.0 * s, top + 24.0 * s, BODY, text);
            let end = canvas.text(label, 52.0 * s, top + 25.0 * s, CANDIDATE, text);
            if let Some(annotation) = list.annotations.get(index) {
                let left = ruler.annotation_left(end);
                canvas.text(annotation, left, top + 24.0 * s, BODY, muted);
            }
        }
        if has_extra {
            canvas.divider(rows_bottom);
            let y = rows_bottom + ruler.px(EXTRA_PAD) / 2;
            let y = canvas.lines(&preview, y, PREVIEW_LINE, BODY, colors.text);
            canvas.lines(&notice, y, NOTICE_LINE, SMALL, colors.text);
        }
        let baseline = height as f32 - 10.0 * s;
        canvas.text(&footer, 12.0 * s, baseline, SMALL, colors.muted);
        Some(canvas.bitmap)
    }

    /// Render a standalone notice box (for example when Hangul Hanja lookup
    /// finds no candidates) while keeping the composition untouched.
    pub fn render_notice_scaled_with_palette(
        &self,
        reading: &str,
        notice: &str,
        language: Language,
        scale: u32,
        palette: &Palette,
    ) -> Option<Bitmap> {
        let ruler = self.ruler(language, scale, 1.0)?;
        if notice.is_empty() {
            return None;
        }
        let s = ruler.s;
        let width = ruler.px(WIDTH);
        let lines = ruler.wrap(notice, width, SMALL);
        let header = if reading.is_empty() {
            0
        } else {
            ruler.px(HEADER)
        };
        let body = lines.len() as u32 * ruler.px(NOTICE_LINE) + ruler.px(EXTRA_PAD);
        let mut canvas = Canvas::new(&ruler, width, header + body, palette);
        let colors = canvas.colors;
        if header > 0 {
            canvas.text(reading, 12.0 * s, 24.0 * s, BODY, colors.muted);
            canvas.divider(header);
        }
        let y = header + ruler.px(EXTRA_PAD) / 2;
        canvas.lines(&lines, y, NOTICE_LINE, SMALL, colors.text);
        Some(canvas.bitmap)
    }

    /// Render the in-memory clipboard history popup inside the shared overlay
    /// surface (reusing the active theme palette and font fallback chain).
    #[allow(clippy::too_many_arguments)]
    pub fn render_clipboard_with_palette(
        &self,
        items: &[String],
        selected: usize,
        query: &str,
        composing: &str,
        paused: bool,
        strings: &ime_session::ClipboardStrings,
        language: Language,
        scale: u32,
        palette: &Palette,
    ) -> Option<Bitmap> {
        const PAGE: usize = 9;
        /// Lines of the selected entry shown in full.
        const PREVIEW: usize = 3;
        let ruler = self.ruler(language, scale, 1.0)?;
        let (s, su, margin) = (ruler.s, ruler.su, ruler.margin);
        let width = ruler.px(CLIPBOARD_WIDTH);
        let row_h = ruler.px(ROW);
        let selected = selected.min(items.len().saturating_sub(1));
        let page = selected / PAGE;
        let page_count = items.len().div_ceil(PAGE).max(1);
        let start = page * PAGE;
        let shown = &items[start..(start + PAGE).min(items.len())];
        let body_h = if shown.is_empty() {
            48 * su
        } else {
            shown.len() as u32 * row_h
        };
        let mut preview = items
            .get(selected)
            .filter(|text| text.contains('\n') || text.chars().count() > 48)
            .map(|text| ruler.wrap(text, width, SMALL))
            .unwrap_or_default();
        if preview.len() > PREVIEW {
            preview.truncate(PREVIEW);
            preview[PREVIEW - 1].push('…');
        }
        let extra_h = if preview.is_empty() {
            0
        } else {
            ruler.px(EXTRA_PAD) + preview.len() as u32 * ruler.px(NOTICE_LINE)
        };
        let search_top = ruler.px(HEADER);
        let list_top = search_top + 32 * su;
        let rows_bottom = list_top + body_h;
        let height = rows_bottom + extra_h + ruler.px(FOOTER);
        let mut canvas = Canvas::new(&ruler, width, height, palette);
        let colors = canvas.colors;

        let title = if paused {
            format!("{} ({})", strings.title, strings.paused)
        } else {
            strings.title.to_owned()
        };
        canvas.text(&title, margin, 24.0 * s, 16.0, colors.text);
        canvas.divider(search_top);

        let searching = !(query.is_empty() && composing.is_empty());
        let search = if composing.is_empty() {
            format!("> {query}")
        } else {
            format!("> {query}[{composing}]")
        };
        let color = if searching { colors.text } else { colors.muted };
        let baseline = (search_top + 22 * su) as f32;
        canvas.text(&search, margin, baseline, 15.0, color);
        canvas.divider(list_top);

        if shown.is_empty() {
            let message = if searching {
                strings.no_match
            } else {
                strings.empty
            };
            let baseline = (list_top + 29 * su) as f32;
            canvas.text(message, margin, baseline, 15.0, colors.muted);
        }
        for (row, item) in shown.iter().enumerate() {
            let top = list_top + row as u32 * row_h;
            let (mark, text, muted) = if start + row == selected {
                let inside = canvas.border..width - canvas.border;
                canvas.fill(inside, top..top + row_h, colors.selected_bg);
                (">", colors.selected_text, colors.selected_text)
            } else {
                (" ", colors.text, colors.muted)
            };
            let baseline = (top + 24 * su) as f32;
            canvas.text(mark, margin, baseline, 16.0, muted);
            let summary = ime_session::clipboard::preview_row(item, 60);
            canvas.text(&summary, margin + 18.0 * s, baseline, 16.0, text);
        }
        if !preview.is_empty() {
            canvas.divider(rows_bottom);
            let y = rows_bottom + ruler.px(EXTRA_PAD) / 2;
            canvas.lines(&preview, y, NOTICE_LINE, SMALL, colors.muted);
        }
        let footer = format!("{}/{page_count}  {}", page + 1, strings.footer);
        let baseline = (height - 10 * su) as f32;
        canvas.text(&footer, margin, baseline, 13.0, colors.muted);
        Some(canvas.bitmap)
    }

    /// The fonts and the scale of one window, or `None` without even a Latin
    /// letter to draw: text nobody can read is never shown.
    fn ruler(&self, language: Language, scale: u32, ui_scale: f32) -> Option<Ruler<'_>> {
        let su = scale.max(1);
        let ui = ui_scale.clamp(0.5, 2.0);
        let s = su as f32 * ui;
        let ruler = Ruler {
            painter: self,
            order: font_order(language),
            su,
            ui,
            s,
            margin: MARGIN * s,
        };
        ruler.glyph('A').is_some().then_some(ruler)
    }
}

/// How text is measured in one window: its fonts and its scale.
struct Ruler<'a> {
    painter: &'a Painter,
    /// The languages whose fonts to try for a character, best first. The same
    /// Han character has a different shape in each, so the language being
    /// converted comes first.
    order: [Language; 5],
    /// The output's scale: every size of the window is a multiple of it.
    su: u32,
    /// The size the user chose.
    ui: f32,
    /// Both together, for text.
    s: f32,
    margin: f32,
}

impl Ruler<'_> {
    /// `base` logical pixels in this window.
    fn px(&self, base: u32) -> u32 {
        ((base as f32 * self.ui).round().max(1.0) as u32) * self.su
    }

    /// `ch` in the first font that has it.
    fn glyph(&self, ch: char) -> Option<(&SystemFont, GlyphId)> {
        self.order.iter().find_map(|&language| {
            let font = self.painter.font(language)?;
            let id = font.glyph_id(ch);
            (id.0 != 0).then_some((font, id))
        })
    }

    /// What is drawn for `ch`: itself, or a question mark.
    fn drawn(&self, ch: char) -> Option<(&SystemFont, GlyphId)> {
        self.glyph(ch).or_else(|| self.glyph('?'))
    }

    /// How wide `ch` is at `size` (which is not scaled yet).
    fn advance(&self, ch: char, size: f32) -> f32 {
        self.drawn(ch).map_or(0.0, |(font, id)| {
            font.as_scaled(PxScale::from(size * self.s)).h_advance(id)
        })
    }

    /// How wide `text` is, the way [`Canvas::text`] draws it.
    fn measure(&self, text: &str, size: f32) -> f32 {
        text.chars().map(|ch| self.advance(ch, size)).sum()
    }

    /// `text` in lines that fit between the margins of a window of `width`.
    fn wrap(&self, text: &str, width: u32, size: f32) -> Vec<String> {
        if text.is_empty() {
            return Vec::new();
        }
        let inside = (width as f32 - 2.0 * self.margin).max(1.0) as u32;
        ime_session::candidate::wrap_text(text, inside, |chunk| {
            self.measure(chunk, size).ceil() as u32
        })
    }

    /// The part of `text` that is drawn in `room`, and whether an ellipsis
    /// follows it. Without room for the ellipsis nothing is drawn: it would
    /// end up on the frame.
    fn fit<'t>(&self, text: &'t str, room: f32, size: f32) -> (&'t str, bool) {
        if self.measure(text, size) <= room {
            return (text, false);
        }
        let ellipsis = self.glyph('…').is_some();
        let room = if ellipsis {
            room - self.advance('…', size)
        } else {
            room
        };
        if room < 0.0 {
            return ("", false);
        }
        let mut width = 0.0;
        let cut = text.char_indices().find_map(|(at, ch)| {
            width += self.advance(ch, size);
            (width > room).then_some(at)
        });
        (&text[..cut.unwrap_or(text.len())], ellipsis)
    }

    /// What is drawn for a candidate: itself, or its code points when a
    /// character has no glyph in any font (never an invisible or wrong glyph).
    fn label(&self, item: &str) -> String {
        if item.chars().all(|ch| self.glyph(ch).is_some()) {
            item.to_owned()
        } else {
            item.chars()
                .map(|ch| format!("U+{:04X}", ch as u32))
                .collect::<Vec<_>>()
                .join(" ")
        }
    }

    /// Where the annotation starts after a candidate that ends at `end`.
    fn annotation_left(&self, end: f32) -> f32 {
        (end + self.margin).max(100.0 * self.s)
    }

    /// The window width that shows the whole page: at least `WIDTH`, at most
    /// `MAX_WIDTH`, always a multiple of the output's scale.
    fn width_for(
        &self,
        list: &CandidateList,
        reading: &str,
        labels: &[String],
        footer: &str,
    ) -> u32 {
        let s = self.s;
        let mut right = 12.0 * s + self.measure(reading, BODY);
        right = right.max(12.0 * s + self.measure(footer, SMALL));
        for (row, label) in labels.iter().enumerate() {
            let end = 52.0 * s + self.measure(label, CANDIDATE);
            right = right.max(end);
            if let Some(annotation) = list.annotations.get(list.page_start() + row) {
                right = right.max(self.annotation_left(end) + self.measure(annotation, BODY));
            }
        }
        let needed = (right + self.margin).ceil() as u32;
        needed
            .div_ceil(self.su)
            .saturating_mul(self.su)
            .clamp(self.px(WIDTH), self.px(MAX_WIDTH))
    }

    /// The selected candidate and its annotation in full, when the row of a
    /// window of `width` cuts them.
    fn cut_off(&self, list: &CandidateList, label: &str, width: u32) -> Vec<String> {
        let limit = width as f32 - self.margin;
        let end = 52.0 * self.s + self.measure(label, CANDIDATE);
        let mut lines = Vec::new();
        if end > limit {
            lines.extend(self.wrap(label, width, BODY));
        }
        if let Some(annotation) = list.annotations.get(list.selected)
            && self.annotation_left(end) + self.measure(annotation, BODY) > limit
        {
            lines.extend(self.wrap(annotation, width, BODY));
        }
        lines
    }
}

/// The colours of a window, as red, green and blue.
#[derive(Clone, Copy)]
struct Colors {
    border: [u8; 3],
    text: [u8; 3],
    muted: [u8; 3],
    selected_bg: [u8; 3],
    selected_text: [u8; 3],
    selected_muted: [u8; 3],
}

impl Colors {
    /// High contrast has no muted text.
    fn new(palette: &Palette) -> Self {
        let (muted, selected_muted) = if palette.high_contrast {
            (palette.text, palette.selected_text)
        } else {
            (palette.muted, palette.selected_muted)
        };
        Self {
            border: palette.border.to_array(),
            text: palette.text.to_array(),
            muted: muted.to_array(),
            selected_bg: palette.selected_bg.to_array(),
            selected_text: palette.selected_text.to_array(),
            selected_muted: selected_muted.to_array(),
        }
    }
}

/// The bytes of an opaque pixel.
fn pixel([r, g, b]: [u8; 3]) -> [u8; 4] {
    [b, g, r, 255]
}

/// A window being drawn. Text sizes are the logical ones; positions are pixels.
struct Canvas<'a> {
    ruler: &'a Ruler<'a>,
    bitmap: Bitmap,
    colors: Colors,
    /// Thickness of the frame.
    border: u32,
}

impl<'a> Canvas<'a> {
    /// An empty window with its frame.
    fn new(ruler: &'a Ruler<'a>, width: u32, height: u32, palette: &Palette) -> Self {
        let mut canvas = Self {
            ruler,
            bitmap: Bitmap {
                width,
                height,
                stride: width * 4,
                data: pixel(palette.surface.to_array()).repeat((width * height) as usize),
            },
            colors: Colors::new(palette),
            border: ruler.su * if palette.high_contrast { 2 } else { 1 },
        };
        let (border, color) = (canvas.border, canvas.colors.border);
        canvas.fill(0..width, 0..border, color);
        canvas.fill(0..width, height - border..height, color);
        canvas.fill(0..border, 0..height, color);
        canvas.fill(width - border..width, 0..height, color);
        canvas
    }

    fn fill(&mut self, columns: Range<u32>, rows: Range<u32>, color: [u8; 3]) {
        let color = pixel(color);
        // Never outside the window, however small it is.
        let columns = columns.start.min(self.bitmap.width)..columns.end.min(self.bitmap.width);
        for y in rows.start..rows.end.min(self.bitmap.height) {
            if columns.is_empty() {
                break;
            }
            let line = (y * self.bitmap.stride) as usize;
            let part = line + columns.start as usize * 4..line + columns.end as usize * 4;
            for target in self.bitmap.data[part].as_chunks_mut::<4>().0 {
                *target = color;
            }
        }
    }

    /// A line across the window, inside the frame.
    fn divider(&mut self, y: u32) {
        let inside = self.border..self.bitmap.width - self.border;
        self.fill(inside, y..y + self.ruler.su, self.colors.border);
    }

    /// `lines` (from [`Ruler::wrap`]) below `y`, each `height` logical pixels
    /// high. Returns where they end.
    fn lines(&mut self, lines: &[String], y: u32, height: u32, size: f32, color: [u8; 3]) -> u32 {
        let mut y = y;
        for line in lines {
            y += self.ruler.px(height);
            self.run(
                line,
                self.ruler.margin,
                y as f32 - 6.0 * self.ruler.s,
                size,
                color,
            );
        }
        y
    }

    /// `text` on one line from `x`. What does not fit before the right margin
    /// ends in an ellipsis, so what is cut off is visible as cut off. Returns
    /// where it ends.
    fn text(&mut self, text: &str, x: f32, baseline: f32, size: f32, color: [u8; 3]) -> f32 {
        let room = self.bitmap.width as f32 - self.ruler.margin - x;
        let (text, cut) = self.ruler.fit(text, room, size);
        let end = self.run(text, x, baseline, size, color);
        if cut {
            self.run("…", end, baseline, size, color)
        } else {
            end
        }
    }

    /// All of `text` from `x`. Returns where it ends.
    fn run(&mut self, text: &str, x: f32, baseline: f32, size: f32, color: [u8; 3]) -> f32 {
        let ruler = self.ruler;
        let size = size * ruler.s;
        let ink = pixel(color);
        let mut x = x;
        for (font, id) in text.chars().filter_map(|ch| ruler.drawn(ch)) {
            if let Some(outline) =
                font.outline_glyph(id.with_scale_and_position(size, point(x, baseline)))
            {
                self.draw(&outline, ink);
            }
            x += font.as_scaled(PxScale::from(size)).h_advance(id);
        }
        x
    }

    fn draw(&mut self, outline: &OutlinedGlyph, ink: [u8; 4]) {
        let bounds = outline.px_bounds();
        let (left, top) = (bounds.min.x.floor() as i32, bounds.min.y.floor() as i32);
        let bitmap = &mut self.bitmap;
        let (width, height) = (bitmap.width as i32, bitmap.height as i32);
        outline.draw(|gx, gy, coverage| {
            let (x, y) = (left + gx as i32, top + gy as i32);
            if coverage <= 0.0 || x < 0 || y < 0 || x >= width || y >= height {
                return;
            }
            let offset = (y as u32 * bitmap.stride + x as u32 * 4) as usize;
            for (old, ink) in bitmap.data[offset..offset + 3].iter_mut().zip(ink) {
                *old = (ink as f32 * coverage + *old as f32 * (1.0 - coverage)).round() as u8;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_changes_pixels_and_each_page_has_the_right_height() {
        let painter = Painter::new();
        assert!(painter.available(), "candidate tests require a system font");
        let mut list = CandidateList {
            items: (0..11).map(|n| format!("{n}")).collect(),
            ..CandidateList::default()
        };
        let first = painter.render(&list, "", Language::Korean).unwrap();
        list.selected = 1;
        let second = painter.render(&list, "", Language::Korean).unwrap();
        assert_ne!(first.data, second.data);
        list.selected = 9;
        let last_page = painter.render(&list, "", Language::Korean).unwrap();
        assert_eq!(first.height - last_page.height, 7 * ROW);
        assert_eq!(
            last_page.data.len(),
            (last_page.stride * last_page.height) as usize
        );
    }

    #[test]
    fn short_candidates_keep_the_usual_width() {
        let painter = Painter::new();
        let list = CandidateList {
            items: vec!["1".into(), "22".into()],
            annotations: vec!["a".into(), "b".into()],
            ..CandidateList::default()
        };
        assert_eq!(
            painter.render(&list, "r", Language::Korean).unwrap().width,
            WIDTH
        );
    }

    #[test]
    fn a_long_candidate_widens_the_window_so_all_of_it_shows() {
        let painter = Painter::new();
        let list = CandidateList {
            items: vec!["W".repeat(30)],
            annotations: vec!["W".repeat(20)],
            ..CandidateList::default()
        };
        let bitmap = painter.render(&list, "r", Language::Korean).unwrap();
        assert!(
            bitmap.width > WIDTH,
            "wider than the usual {WIDTH}: {}",
            bitmap.width
        );
        assert!(bitmap.width <= MAX_WIDTH);
        // The same list at the usual width would have cut it off: nothing is
        // drawn inside the right margin now, and the text reaches past 400.
        let row = HEADER;
        // Untouched pixels: the highlight of the selected row, or the window's own color.
        let background = |x: u32| {
            let offset = ((row + ROW / 2) * bitmap.stride + x * 4) as usize;
            let pixel = &bitmap.data[offset..offset + 3];
            pixel == [SELECTED[2], SELECTED[1], SELECTED[0]]
                || pixel == [BACKGROUND[2], BACKGROUND[1], BACKGROUND[0]]
        };
        assert!(
            (WIDTH..bitmap.width - 12).any(|x| !background(x)),
            "text is drawn beyond the usual width"
        );
        assert!(
            (bitmap.width - 12..bitmap.width - 1).all(background),
            "the right margin inside the border is empty"
        );
    }

    #[test]
    fn a_candidate_beyond_the_limit_ends_in_an_ellipsis_inside_the_margin() {
        let painter = Painter::new();
        let ruler = painter.ruler(Language::Korean, 1, 1.0).unwrap();
        if ruler.glyph('…').is_none() {
            eprintln!("SKIPPED: no installed font has an ellipsis");
            return;
        }
        let long = CandidateList {
            items: vec!["W".repeat(300)],
            ..CandidateList::default()
        };
        let longer = CandidateList {
            items: vec!["W".repeat(400)],
            ..CandidateList::default()
        };
        let bitmap = painter.render(&long, "", Language::Korean).unwrap();
        assert_eq!(bitmap.width, MAX_WIDTH, "never wider than the limit");
        let offset = |x: u32, y: u32| (y * bitmap.stride + x * 4) as usize;
        let middle = HEADER + ROW / 2;
        assert!(
            (bitmap.width - 12..bitmap.width - 1).all(|x| {
                let pixel = &bitmap.data[offset(x, middle)..offset(x, middle) + 3];
                pixel == [SELECTED[2], SELECTED[1], SELECTED[0]]
                    || pixel == [BACKGROUND[2], BACKGROUND[1], BACKGROUND[0]]
            }),
            "nothing is drawn in the right margin inside the border"
        );
        let border = Palette::dark().border;
        assert_eq!(
            &bitmap.data[offset(bitmap.width - 1, middle)..offset(bitmap.width - 1, middle) + 3],
            &[border.b, border.g, border.r]
        );
        // The selected row ends in the same ellipsis regardless of tail length,
        // while the wrapped preview below grows taller to show all of it.
        let other = painter.render(&longer, "", Language::Korean).unwrap();
        assert!(
            bitmap.height > HEADER + ROW + FOOTER,
            "preview area expands height: {}",
            bitmap.height
        );
        assert!(
            other.height >= bitmap.height,
            "longer candidate is at least as tall: {} vs {}",
            other.height,
            bitmap.height
        );
        fn row_bytes(bmp: &Bitmap) -> &[u8] {
            let start = (HEADER * bmp.stride) as usize;
            let end = ((HEADER + ROW) * bmp.stride) as usize;
            &bmp.data[start..end]
        }
        assert_eq!(row_bytes(&bitmap), row_bytes(&other));
        assert_ne!(bitmap.data, other.data, "preview shows the full text");
    }

    #[test]
    fn text_is_cut_to_the_room_there_is() {
        let painter = Painter::new();
        let ruler = painter.ruler(Language::Korean, 1, 1.0).unwrap();
        let all = ruler.measure("WWWW", BODY);
        assert_eq!(ruler.fit("WWWW", all, BODY), ("WWWW", false));
        assert_eq!(ruler.fit("WWWW", -1.0, BODY), ("", false), "no room at all");
        if ruler.glyph('…').is_none() {
            eprintln!("SKIPPED: no installed font has an ellipsis");
            return;
        }
        let room = ruler.measure("WW…", BODY) + 0.5;
        assert_eq!(ruler.fit("WWWW", room, BODY), ("WW", true));
        let dots = ruler.measure("…", BODY);
        assert_eq!(ruler.fit("WWWW", dots, BODY), ("", true));
        assert_eq!(ruler.fit("WWWW", dots - 0.1, BODY), ("", false));
    }

    #[test]
    fn empty_or_invalid_candidates_are_never_rendered() {
        let painter = Painter::new();
        assert!(
            painter
                .render(&CandidateList::default(), "", Language::Korean)
                .is_none()
        );
        let list = CandidateList {
            items: vec!["韓".into()],
            selected: 2,
            ..CandidateList::default()
        };
        assert!(painter.render(&list, "한", Language::Korean).is_none());
    }

    #[test]
    fn missing_fonts_refuse_invisible_candidates() {
        let painter = Painter {
            fonts: HashMap::new(),
        };
        let list = CandidateList {
            items: vec!["韓".into()],
            ..CandidateList::default()
        };
        assert!(painter.render(&list, "한", Language::Korean).is_none());
    }

    /// Whether the system has any font with kana, which Japanese candidates
    /// need. Without one these tests have nothing to check.
    fn has_kana(painter: &Painter) -> bool {
        painter
            .ruler(Language::Japanese, 1, 1.0)
            .is_some_and(|ruler| ruler.glyph('に').is_some())
    }

    fn japanese_list() -> CandidateList {
        CandidateList {
            items: vec![
                "日本".into(),
                "二本".into(),
                "にほん".into(),
                "ニホン".into(),
            ],
            reading: "にほん".into(),
            ..CandidateList::default()
        }
    }

    #[test]
    fn japanese_candidates_are_drawn_with_their_reading_in_the_header() {
        let painter = Painter::new();
        if !has_kana(&painter) {
            eprintln!("SKIPPED: no installed font has kana; Japanese drawing not checked");
            return;
        }
        let list = japanese_list();
        let with = painter.render(&list, "にほん", Language::Japanese).unwrap();
        let without = painter.render(&list, "", Language::Japanese).unwrap();
        assert_eq!(with.height, HEADER + 4 * ROW + FOOTER);
        assert_ne!(with.data, without.data, "the reading must be drawn");
    }

    #[test]
    fn japanese_candidates_are_drawn_when_a_font_has_only_what_japanese_needs() {
        // No Korean font at all: the Japanese font alone must be enough.
        let full = Painter::new();
        if !has_kana(&full) {
            eprintln!("SKIPPED: no installed font has kana; Japanese drawing not checked");
            return;
        }
        let mut painter = Painter::new();
        painter
            .fonts
            .retain(|language, _| matches!(language, Language::Japanese | Language::English));
        let list = japanese_list();
        assert!(
            painter
                .render(&list, "にほん", Language::Japanese)
                .is_some()
        );
    }

    #[test]
    fn the_language_picks_which_font_comes_first() {
        let painter = Painter::new();
        for (language, ch) in [(Language::Korean, '한'), (Language::Japanese, 'あ')] {
            let ruler = painter.ruler(language, 1, 1.0).unwrap();
            if let Some(own) = painter.font(language) {
                let (font, _) = ruler.glyph(ch).unwrap();
                assert!(std::ptr::eq(font, own), "{language:?}");
            }
        }
        // 骨 is written differently in the two Chinese scripts, and the
        // window of each shows its own (DESIGN.md).
        let regional = |language| {
            let font = painter.font(language)?;
            Some(font.glyph_id('骨'))
        };
        let shapes = [Language::ChineseSimplified, Language::ChineseTraditional].map(regional);
        if let [Some(simplified), Some(traditional)] = shapes {
            assert!(simplified.0 != 0 && traditional.0 != 0);
            let noto = Fonts::system().has_family("Noto Sans CJK SC")
                && Fonts::system().has_family("Noto Sans CJK TC");
            if noto {
                assert_ne!(simplified, traditional, "one shape for both scripts");
            }
        } else {
            eprintln!("SKIPPED: no Chinese font installed; the shapes are not compared");
        }
    }

    #[test]
    fn scaled_rendering_doubles_dimensions_as_exact_multiples_and_draws_glyphs() {
        let painter = Painter::new();
        assert!(painter.available(), "candidate tests require a system font");
        let list = CandidateList {
            items: vec!["1".into(), "W".repeat(30)],
            annotations: vec!["a".into(), "W".repeat(10)],
            ..CandidateList::default()
        };
        let s1 = painter
            .render_scaled(&list, "한", Language::Korean, 1)
            .unwrap();
        let s2 = painter
            .render_scaled(&list, "한", Language::Korean, 2)
            .unwrap();
        assert_eq!(s2.width % 2, 0);
        assert_eq!(s2.height, s1.height * 2);
        assert_eq!(s2.stride, s2.width * 4);
        assert_eq!(s2.data.len(), (s2.stride * s2.height) as usize);
        assert!(s2.glyph_pixels() > s1.glyph_pixels());
    }

    #[test]
    fn themed_rendering_applies_light_accent_and_high_contrast_borders() {
        let painter = Painter::new();
        assert!(painter.available(), "candidate tests require a system font");
        let list = CandidateList {
            items: vec!["一".into(), "二".into()],
            selected: 0,
            ..CandidateList::default()
        };
        let accent = ime_session::Rgb::new(0xE9, 0x54, 0x20);
        let light = Palette::from_system(false, Some(accent), false);
        let bmp = painter
            .render_scaled_with_palette(&list, "한", Language::Korean, 1, &light, None)
            .unwrap();
        let pixel_at = |x: u32, y: u32| -> [u8; 3] {
            let offset = (y * bmp.stride + x * 4) as usize;
            [bmp.data[offset + 2], bmp.data[offset + 1], bmp.data[offset]]
        };
        assert_eq!(
            pixel_at(bmp.width - 1, HEADER + ROW / 2),
            light.border.to_array()
        );
        assert_eq!(
            pixel_at(bmp.width - 2, HEADER + ROW / 2),
            light.surface.to_array()
        );
        assert_eq!(pixel_at(6, HEADER + ROW / 2), accent.to_array());

        let hc = Palette::from_system(true, None, true);
        let hc_bmp = painter
            .render_scaled_with_palette(&list, "한", Language::Korean, 1, &hc, None)
            .unwrap();
        let hc_offset = ((HEADER + ROW / 2) * hc_bmp.stride + (hc_bmp.width - 2) * 4) as usize;
        assert_eq!(
            [
                hc_bmp.data[hc_offset + 2],
                hc_bmp.data[hc_offset + 1],
                hc_bmp.data[hc_offset],
            ],
            hc.border.to_array(),
            "high contrast draws a 2px outer border"
        );
    }

    #[test]
    fn notice_lines_expand_candidates_and_draw_standalone_hint() {
        let painter = Painter::new();
        assert!(painter.available(), "candidate tests require a system font");
        let list = CandidateList {
            items: vec!["にほん".into()],
            selected: 0,
            ..CandidateList::default()
        };
        let dark = Palette::dark();
        let plain = painter
            .render_scaled_with_palette(&list, "にほん", Language::Japanese, 1, &dark, None)
            .unwrap();
        let with_notice = painter
            .render_scaled_with_palette(
                &list,
                "にほん",
                Language::Japanese,
                1,
                &dark,
                Some("No dictionary found; converting to kana only."),
            )
            .unwrap();
        assert!(with_notice.height > plain.height);

        let standalone = painter
            .render_notice_scaled_with_palette(
                "ㅉ",
                "No conversion candidates.",
                Language::Korean,
                1,
                &dark,
            )
            .unwrap();
        assert!(standalone.glyph_pixels() > 20);
        assert!(
            painter
                .render_notice_scaled_with_palette("ㅉ", "", Language::Korean, 1, &dark)
                .is_none()
        );
    }

    #[test]
    fn clipboard_popup_renders_empty_and_multiline_preview() {
        let painter = Painter::new();
        assert!(painter.available(), "candidate tests require a system font");
        let dark = Palette::dark();
        let strings = ime_session::ClipboardStrings::for_locale("en_US.UTF-8");
        let empty = painter
            .render_clipboard_with_palette(
                &[],
                0,
                "",
                "",
                false,
                &strings,
                Language::Korean,
                1,
                &dark,
            )
            .unwrap();
        let items = vec!["first line\nsecond line".to_owned(), "plain".to_owned()];
        let filled = painter
            .render_clipboard_with_palette(
                &items,
                0,
                "",
                "",
                true,
                &strings,
                Language::Korean,
                1,
                &dark,
            )
            .unwrap();
        assert!(empty.glyph_pixels() > 20);
        assert!(filled.height > empty.height);
    }

    #[test]
    fn ui_scale_changes_candidate_dimensions_and_keeps_buffer_scale_multiples() {
        let painter = Painter::new();
        assert!(painter.available(), "candidate tests require a system font");
        let list = CandidateList {
            items: (1..=6).map(|n| format!("候補{n}")).collect(),
            selected: 0,
            annotations: Vec::new(),
            reading: "こうほ".into(),
            page_size: 5,
            ..CandidateList::default()
        };
        let dark = Palette::dark();
        let small = painter
            .render_with_options(&list, "こうほ", Language::Japanese, 2, 0.85, &dark, None)
            .unwrap();
        let normal = painter
            .render_with_options(&list, "こうほ", Language::Japanese, 2, 1.0, &dark, None)
            .unwrap();
        let large = painter
            .render_with_options(&list, "こうほ", Language::Japanese, 2, 1.25, &dark, None)
            .unwrap();
        assert!(small.height < normal.height && normal.height < large.height);
        assert!(small.width < normal.width && normal.width < large.width);
        for bmp in [&small, &normal, &large] {
            assert_eq!(bmp.width % 2, 0);
            assert_eq!(bmp.height % 2, 0);
        }
    }
}
