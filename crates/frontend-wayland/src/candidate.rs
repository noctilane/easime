//! A numbered candidate page drawn into the existing input-panel surface.
//!
//! **OS-specific: drawing.** What is listed (items, selection, page) is shared
//! (`ime_core::CandidateList`); painting it into a pixel buffer is this
//! frontend's. The painter itself needs nothing from Wayland and another frontend
//! could reuse it, but none does yet (`docs/platforms.md`).

use crate::font::{Fonts, SystemFont};
use crate::indicator::Bitmap;
use ab_glyph::{Font, PxScale, ScaleFont, point};
use ime_core::{CandidateList, Language};
use ime_session::Palette;
use std::collections::HashMap;

/// The narrowest window, and the widest: a long candidate or annotation makes
/// the window wider up to the limit, past which the text ends in an ellipsis,
/// so what is cut off is visible as cut off.
const WIDTH: u32 = 400;
const MAX_WIDTH: u32 = 960;
/// Space left and right of the text.
const MARGIN: f32 = 12.0;
const ROW: u32 = 34;
const HEADER: u32 = 34;
const FOOTER: u32 = 30;
const PREVIEW_LINE: u32 = 24;
const NOTICE_LINE: u32 = 22;
const EXTRA_PAD: u32 = 8;
#[cfg(test)]
const BACKGROUND: [u8; 3] = [0x20, 0x22, 0x26];
#[cfg(test)]
const SELECTED: [u8; 3] = [0x35, 0x55, 0x75];

/// The languages whose fonts are tried for a character, best first: the
/// language's own, then those whose shapes are nearest.
fn font_order(language: Language) -> [Language; 5] {
    use Language::{
        ChineseSimplified as Simplified, ChineseTraditional as Traditional, English, Japanese,
        Korean,
    };
    match language {
        Korean | English => [Korean, Japanese, Traditional, Simplified, English],
        Japanese => [Japanese, Korean, Traditional, Simplified, English],
        Simplified => [Simplified, Traditional, Japanese, Korean, English],
        Traditional => [Traditional, Simplified, Japanese, Korean, English],
    }
}

/// Draws the windows with the system's fonts.
pub struct Painter {
    fonts: HashMap<Language, SystemFont>,
}

/// The first of `fonts` that has a glyph for `ch`.
fn font_in<'a>(fonts: &[&'a SystemFont], ch: char) -> Option<&'a SystemFont> {
    fonts.iter().copied().find(|font| font.glyph_id(ch).0 != 0)
}

impl Painter {
    pub fn new() -> Self {
        Self {
            fonts: font_order(Language::English)
                .into_iter()
                .filter_map(|language| Some((language, Fonts::system().font_of(language)?)))
                .collect(),
        }
    }

    pub fn available(&self) -> bool {
        font_in(&self.chain(Language::Korean), 'A').is_some()
    }

    /// The fonts to try for a character, best first. The same Han character
    /// has a different shape in each language, so the font of the language
    /// being converted comes first.
    fn chain(&self, language: Language) -> Vec<&SystemFont> {
        font_order(language)
            .iter()
            .filter_map(|language| self.fonts.get(language))
            .collect()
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
        let fonts = self.chain(language);
        if font_in(&fonts, 'A').is_none()
            || list.items.is_empty()
            || list.selected >= list.items.len()
        {
            return None;
        }
        let su = scale.max(1);
        let ui = ui_scale.clamp(0.5, 2.0);
        let s = su as f32 * ui;
        let dim = |base: u32| ((base as f32 * ui).round().max(1.0) as u32) * su;
        let header = dim(HEADER);
        let row_h = dim(ROW);
        let footer_h = dim(FOOTER);
        let preview_line = dim(PREVIEW_LINE);
        let notice_line = dim(NOTICE_LINE);
        let extra_pad = dim(EXTRA_PAD);
        let margin = MARGIN * s;
        let (start, end) = (list.page_start(), list.page_end());
        let labels: Vec<String> = (start..end)
            .map(|index| Self::label(&fonts, &list.items[index]))
            .collect();
        let footer = ime_session::candidate::footer(list);
        let width = Self::width_for(&fonts, list, reading, &labels, &footer, su, ui);
        let inner_w = (width as f32 - 2.0 * margin).max(1.0) as u32;
        let selected_row = list.selected - start;
        let preview_lines = Self::preview_lines(
            &fonts,
            list,
            &labels[selected_row],
            width as f32 - margin,
            margin,
            s,
            inner_w,
        );
        let notice_lines = notice
            .filter(|text| !text.is_empty())
            .map(|text| {
                ime_session::candidate::wrap_text(text, inner_w, |chunk| {
                    Self::measure(&fonts, chunk, 14.0 * s).ceil() as u32
                })
            })
            .unwrap_or_default();
        let has_extra = !preview_lines.is_empty() || !notice_lines.is_empty();
        let extra_h = if has_extra {
            extra_pad
                + preview_lines.len() as u32 * preview_line
                + notice_lines.len() as u32 * notice_line
        } else {
            0
        };
        let rows_bottom = header + (end - start) as u32 * row_h;
        let height = rows_bottom + extra_h + footer_h;
        let surface = palette.surface.to_array();
        let border = palette.border.to_array();
        let text_color = palette.text.to_array();
        let muted_color = if palette.high_contrast {
            text_color
        } else {
            palette.muted.to_array()
        };
        let selected_bg = palette.selected_bg.to_array();
        let selected_text = palette.selected_text.to_array();
        let selected_muted = if palette.high_contrast {
            selected_text
        } else {
            palette.selected_muted.to_array()
        };

        let mut bitmap = Self::blank_bitmap(width, height, surface, border, su, palette);
        self.text(
            &fonts,
            &mut bitmap,
            reading,
            12.0 * s,
            24.0 * s,
            17.0 * s,
            margin,
            muted_color,
            true,
        );
        let border_px = su * if palette.high_contrast { 2 } else { 1 };
        let pad = (4 * su).max(border_px);
        for (row, index) in (start..end).enumerate() {
            let top = header + row as u32 * row_h;
            let is_selected = index == list.selected;
            if is_selected {
                for y in top..top + row_h {
                    for x in pad..width - pad {
                        let offset = ((y * width + x) * 4) as usize;
                        bitmap.data[offset..offset + 3].copy_from_slice(&[
                            selected_bg[2],
                            selected_bg[1],
                            selected_bg[0],
                        ]);
                    }
                }
            }
            let row_text = if is_selected {
                selected_text
            } else {
                text_color
            };
            let row_muted = if is_selected {
                selected_muted
            } else {
                muted_color
            };
            let number = if is_selected {
                format!("> {}", row + 1)
            } else {
                format!("  {}", row + 1)
            };
            self.text(
                &fonts,
                &mut bitmap,
                &number,
                10.0 * s,
                top as f32 + 24.0 * s,
                17.0 * s,
                margin,
                row_text,
                true,
            );
            let label = &labels[row];
            let candidate_end = self.text(
                &fonts,
                &mut bitmap,
                label,
                52.0 * s,
                top as f32 + 25.0 * s,
                23.0 * s,
                margin,
                row_text,
                true,
            );
            if let Some(annotation) = list.annotations.get(index) {
                self.text(
                    &fonts,
                    &mut bitmap,
                    annotation,
                    (candidate_end + margin).max(100.0 * s),
                    top as f32 + 24.0 * s,
                    17.0 * s,
                    margin,
                    row_muted,
                    true,
                );
            }
        }
        if has_extra {
            Self::hline(
                &mut bitmap,
                rows_bottom,
                border_px,
                width - border_px,
                su,
                border,
            );
            let mut cursor_y = rows_bottom + extra_pad / 2;
            for line in &preview_lines {
                cursor_y += preview_line;
                self.text(
                    &fonts,
                    &mut bitmap,
                    line,
                    margin,
                    cursor_y as f32 - 6.0 * s,
                    17.0 * s,
                    margin,
                    text_color,
                    false,
                );
            }
            for line in &notice_lines {
                cursor_y += notice_line;
                self.text(
                    &fonts,
                    &mut bitmap,
                    line,
                    margin,
                    cursor_y as f32 - 6.0 * s,
                    14.0 * s,
                    margin,
                    text_color,
                    false,
                );
            }
        }
        self.text(
            &fonts,
            &mut bitmap,
            &footer,
            12.0 * s,
            height as f32 - 10.0 * s,
            14.0 * s,
            margin,
            muted_color,
            true,
        );
        Some(bitmap)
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
        let fonts = self.chain(language);
        if font_in(&fonts, 'A').is_none() || notice.is_empty() {
            return None;
        }
        let su = scale.max(1);
        let s = su as f32;
        let margin = MARGIN * s;
        let width = WIDTH * su;
        let inner_w = (width as f32 - 2.0 * margin).max(1.0) as u32;
        let lines = ime_session::candidate::wrap_text(notice, inner_w, |chunk| {
            Self::measure(&fonts, chunk, 14.0 * s).ceil() as u32
        });
        let header = if reading.is_empty() { 0 } else { HEADER * su };
        let body = lines.len() as u32 * NOTICE_LINE * su + EXTRA_PAD * su;
        let height = header + body;
        let surface = palette.surface.to_array();
        let border = palette.border.to_array();
        let text_color = palette.text.to_array();
        let muted_color = if palette.high_contrast {
            text_color
        } else {
            palette.muted.to_array()
        };
        let border_px = su * if palette.high_contrast { 2 } else { 1 };
        let mut bitmap = Self::blank_bitmap(width, height, surface, border, su, palette);
        if header > 0 {
            self.text(
                &fonts,
                &mut bitmap,
                reading,
                12.0 * s,
                24.0 * s,
                17.0 * s,
                margin,
                muted_color,
                true,
            );
            Self::hline(
                &mut bitmap,
                header,
                border_px,
                width - border_px,
                su,
                border,
            );
        }
        let mut cursor_y = header + (EXTRA_PAD / 2) * su;
        for line in &lines {
            cursor_y += NOTICE_LINE * su;
            self.text(
                &fonts,
                &mut bitmap,
                line,
                margin,
                (cursor_y - 6 * su) as f32,
                14.0 * s,
                margin,
                text_color,
                false,
            );
        }
        Some(bitmap)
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
        let fonts = self.chain(language);
        font_in(&fonts, 'A')?;
        let su = scale.max(1);
        let s = su as f32;
        let margin = MARGIN * s;
        let width = (520u32) * su;
        let inner_w = (width as f32 - 2.0 * margin).max(1.0) as u32;
        let header_h = HEADER * su;
        let search_h = 32 * su;
        let row_h = ROW * su;
        let footer_h = FOOTER * su;
        let page_size = 9usize;
        let total = items.len();
        let selected_idx = selected.min(total.saturating_sub(1));
        let page = if total == 0 {
            0
        } else {
            selected_idx / page_size
        };
        let page_count = if total == 0 {
            1
        } else {
            total.div_ceil(page_size)
        };
        let start = page * page_size;
        let end = (start + page_size).min(total);
        let body_h = if total == 0 {
            48 * su
        } else {
            (end - start) as u32 * row_h
        };
        let preview_lines = items
            .get(selected_idx)
            .filter(|text| text.contains('\n') || text.chars().count() > 48)
            .map(|text| {
                let mut lines = ime_session::candidate::wrap_text(text, inner_w, |chunk| {
                    Self::measure(&fonts, chunk, 14.0 * s).ceil() as u32
                });
                if lines.len() > 3 {
                    lines.truncate(3);
                    if let Some(last) = lines.last_mut() {
                        last.push('…');
                    }
                }
                lines
            })
            .unwrap_or_default();
        let extra_h = if preview_lines.is_empty() {
            0
        } else {
            EXTRA_PAD * su + preview_lines.len() as u32 * NOTICE_LINE * su
        };
        let height = header_h + search_h + body_h + extra_h + footer_h;
        let surface = palette.surface.to_array();
        let border = palette.border.to_array();
        let text_color = palette.text.to_array();
        let muted_color = if palette.high_contrast {
            text_color
        } else {
            palette.muted.to_array()
        };
        let border_px = su * if palette.high_contrast { 2 } else { 1 };
        let mut bitmap = Self::blank_bitmap(width, height, surface, border, su, palette);

        let title = if paused {
            format!("{} ({})", strings.title, strings.paused)
        } else {
            strings.title.to_owned()
        };
        self.text(
            &fonts,
            &mut bitmap,
            &title,
            margin,
            24.0 * s,
            16.0 * s,
            margin,
            text_color,
            true,
        );
        Self::hline(
            &mut bitmap,
            header_h,
            border_px,
            width - border_px,
            su,
            border,
        );

        let search_text = if query.is_empty() && composing.is_empty() {
            "> ".to_owned()
        } else if composing.is_empty() {
            format!("> {query}")
        } else {
            format!("> {query}[{composing}]")
        };
        let search_color = if query.is_empty() && composing.is_empty() {
            muted_color
        } else {
            text_color
        };
        self.text(
            &fonts,
            &mut bitmap,
            &search_text,
            margin,
            (header_h + 22 * su) as f32,
            15.0 * s,
            margin,
            search_color,
            true,
        );
        Self::hline(
            &mut bitmap,
            header_h + search_h,
            border_px,
            width - border_px,
            su,
            border,
        );

        let list_top = header_h + search_h;
        if total == 0 {
            let msg = if query.is_empty() && composing.is_empty() {
                strings.empty
            } else {
                strings.no_match
            };
            self.text(
                &fonts,
                &mut bitmap,
                msg,
                margin,
                (list_top + 29 * su) as f32,
                15.0 * s,
                margin,
                muted_color,
                true,
            );
        } else {
            for (row, idx) in (start..end).enumerate() {
                let top = list_top + row as u32 * row_h;
                let is_selected = idx == selected_idx;
                let (row_text, row_muted) = if is_selected {
                    let sel = palette.selected_bg.to_array();
                    let sel_bgr = [sel[2], sel[1], sel[0], 255];
                    for y in top..(top + row_h).min(height - border_px) {
                        for x in border_px..(width - border_px) {
                            let offset = ((y * width + x) * 4) as usize;
                            bitmap.data[offset..offset + 4].copy_from_slice(&sel_bgr);
                        }
                    }
                    let fg = palette.selected_text.to_array();
                    (fg, fg)
                } else {
                    (text_color, muted_color)
                };
                let prefix = if is_selected { ">" } else { " " };
                self.text(
                    &fonts,
                    &mut bitmap,
                    prefix,
                    margin,
                    (top + 24 * su) as f32,
                    16.0 * s,
                    margin,
                    row_muted,
                    true,
                );
                let summary = ime_session::clipboard::preview_row(&items[idx], 60);
                self.text(
                    &fonts,
                    &mut bitmap,
                    &summary,
                    margin + 18.0 * s,
                    (top + 24 * su) as f32,
                    16.0 * s,
                    margin,
                    row_text,
                    true,
                );
            }
        }

        let rows_bottom = list_top + body_h;
        if !preview_lines.is_empty() {
            Self::hline(
                &mut bitmap,
                rows_bottom,
                border_px,
                width - border_px,
                su,
                border,
            );
            let mut cursor_y = rows_bottom + (EXTRA_PAD / 2) * su;
            for line in &preview_lines {
                cursor_y += NOTICE_LINE * su;
                self.text(
                    &fonts,
                    &mut bitmap,
                    line,
                    margin,
                    (cursor_y - 6 * su) as f32,
                    14.0 * s,
                    margin,
                    muted_color,
                    false,
                );
            }
        }

        let footer = format!("{}/{}  {}", page + 1, page_count, strings.footer);
        self.text(
            &fonts,
            &mut bitmap,
            &footer,
            margin,
            (height - 10 * su) as f32,
            13.0 * s,
            margin,
            muted_color,
            true,
        );
        Some(bitmap)
    }

    fn blank_bitmap(
        width: u32,
        height: u32,
        surface: [u8; 3],
        border: [u8; 3],
        su: u32,
        palette: &Palette,
    ) -> Bitmap {
        let mut bitmap = Bitmap {
            width,
            height,
            stride: width * 4,
            data: [surface[2], surface[1], surface[0], 255].repeat((width * height) as usize),
        };
        let border_px = su * if palette.high_contrast { 2 } else { 1 };
        let border_bgr = [border[2], border[1], border[0], 255];
        for y in 0..height {
            let y_edge = y < border_px || y >= height - border_px;
            for x in 0..width {
                if y_edge || x < border_px || x >= width - border_px {
                    let offset = ((y * width + x) * 4) as usize;
                    bitmap.data[offset..offset + 4].copy_from_slice(&border_bgr);
                }
            }
        }
        bitmap
    }

    fn hline(bitmap: &mut Bitmap, y: u32, x0: u32, x1: u32, thickness: u32, color: [u8; 3]) {
        let bgr = [color[2], color[1], color[0], 255];
        for dy in 0..thickness {
            let py = y + dy;
            if py >= bitmap.height {
                break;
            }
            for x in x0..x1.min(bitmap.width) {
                let offset = ((py * bitmap.width + x) * 4) as usize;
                bitmap.data[offset..offset + 4].copy_from_slice(&bgr);
            }
        }
    }

    fn preview_lines(
        fonts: &[&SystemFont],
        list: &CandidateList,
        selected_label: &str,
        limit: f32,
        margin: f32,
        s: f32,
        inner_w: u32,
    ) -> Vec<String> {
        let label_end = 52.0 * s + Self::measure(fonts, selected_label, 23.0 * s);
        let label_truncated = label_end > limit;
        let annotation = list
            .annotations
            .get(list.selected)
            .filter(|a| !a.is_empty());
        let annotation_truncated = annotation.is_some_and(|text| {
            let start = (label_end + margin).max(100.0 * s);
            start + Self::measure(fonts, text, 17.0 * s) > limit
        });
        let mut lines = Vec::new();
        if label_truncated {
            lines.extend(ime_session::candidate::wrap_text(
                selected_label,
                inner_w,
                |chunk| Self::measure(fonts, chunk, 17.0 * s).ceil() as u32,
            ));
        }
        if annotation_truncated && let Some(text) = annotation {
            lines.extend(ime_session::candidate::wrap_text(text, inner_w, |chunk| {
                Self::measure(fonts, chunk, 17.0 * s).ceil() as u32
            }));
        }
        lines
    }

    /// What is drawn for a candidate: itself, or its code points when a
    /// character has no glyph in any font (never an invisible or wrong glyph).
    fn label(fonts: &[&SystemFont], item: &str) -> String {
        if item.chars().all(|ch| font_in(fonts, ch).is_some()) {
            item.to_owned()
        } else {
            item.chars()
                .map(|ch| format!("U+{:04X}", ch as u32))
                .collect::<Vec<_>>()
                .join(" ")
        }
    }

    /// How wide `text` is at `size`, the way [`Painter::text`] draws it.
    fn measure(fonts: &[&SystemFont], text: &str, size: f32) -> f32 {
        text.chars()
            .map(|ch| {
                let ch = if font_in(fonts, ch).is_some() {
                    ch
                } else {
                    '?'
                };
                font_in(fonts, ch).map_or(0.0, |font| {
                    font.as_scaled(PxScale::from(size))
                        .h_advance(font.glyph_id(ch))
                })
            })
            .sum()
    }

    /// The window width that shows the whole page: at least scaled `WIDTH * scale`,
    /// at most scaled `MAX_WIDTH * scale`, always a multiple of `scale`.
    fn width_for(
        fonts: &[&SystemFont],
        list: &CandidateList,
        reading: &str,
        labels: &[String],
        footer: &str,
        scale: u32,
        ui_scale: f32,
    ) -> u32 {
        let su = scale.max(1);
        let ui = ui_scale.clamp(0.5, 2.0);
        let s = su as f32 * ui;
        let margin = MARGIN * s;
        let mut right = 12.0 * s + Self::measure(fonts, reading, 17.0 * s);
        right = right.max(12.0 * s + Self::measure(fonts, footer, 14.0 * s));
        for (row, label) in labels.iter().enumerate() {
            let candidate_end = 52.0 * s + Self::measure(fonts, label, 23.0 * s);
            right = right.max(candidate_end);
            if let Some(annotation) = list.annotations.get(list.page_start() + row) {
                let start = (candidate_end + margin).max(100.0 * s);
                right = right.max(start + Self::measure(fonts, annotation, 17.0 * s));
            }
        }
        let min_w = ((WIDTH as f32 * ui).round().max(1.0) as u32) * su;
        let max_w = ((MAX_WIDTH as f32 * ui).round().max(1.0) as u32) * su;
        let needed = (right + margin).ceil() as u32;
        needed.div_ceil(su).saturating_mul(su).clamp(min_w, max_w)
    }

    #[allow(clippy::too_many_arguments)]
    fn text(
        &self,
        fonts: &[&SystemFont],
        bitmap: &mut Bitmap,
        text: &str,
        mut x: f32,
        baseline: f32,
        size: f32,
        margin: f32,
        color: [u8; 3],
        truncate: bool,
    ) -> f32 {
        let limit = bitmap.width as f32 - margin;
        // Text that does not fit ends in an ellipsis instead of being cut off.
        let ellipsis_width = if truncate && font_in(fonts, '…').is_some() {
            Self::measure(fonts, "…", size)
        } else {
            0.0
        };
        let fits = !truncate || x + Self::measure(fonts, text, size) <= limit;
        let mut chars = text.chars().collect::<Vec<_>>();
        if !fits && ellipsis_width > 0.0 {
            // Drop characters from the end until the ellipsis fits after them.
            while !chars.is_empty()
                && x + Self::measure(fonts, &chars.iter().collect::<String>(), size)
                    + ellipsis_width
                    > limit
            {
                chars.pop();
            }
            chars.push('…');
        }
        for ch in chars {
            let ch = if font_in(fonts, ch).is_some() {
                ch
            } else {
                '?'
            };
            let Some(font) = font_in(fonts, ch) else {
                continue;
            };
            let scaled = font.as_scaled(PxScale::from(size));
            let id = font.glyph_id(ch);
            let advance = scaled.h_advance(id);
            if truncate && x + advance > limit + ellipsis_width {
                break;
            }
            if let Some(outline) =
                font.outline_glyph(id.with_scale_and_position(size, point(x, baseline)))
            {
                let bounds = outline.px_bounds();
                outline.draw(|gx, gy, coverage| {
                    let px = bounds.min.x.floor() as i32 + gx as i32;
                    let py = bounds.min.y.floor() as i32 + gy as i32;
                    if px < 0 || py < 0 || px >= bitmap.width as i32 || py >= bitmap.height as i32 {
                        return;
                    }
                    let offset = (py as u32 * bitmap.stride + px as u32 * 4) as usize;
                    for (channel, fg) in [color[2], color[1], color[0]].into_iter().enumerate() {
                        let old = bitmap.data[offset + channel] as f32;
                        bitmap.data[offset + channel] =
                            (fg as f32 * coverage + old * (1.0 - coverage)).round() as u8;
                    }
                });
            }
            x += advance;
        }
        x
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
        let fonts = painter.chain(Language::Korean);
        if font_in(&fonts, '…').is_none() {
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
        font_in(&painter.chain(Language::Japanese), 'に').is_some()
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
        for (&language, own) in &painter.fonts {
            if language == Language::English {
                continue;
            }
            let chain = painter.chain(language);
            assert!(std::ptr::eq(chain[0], own), "{language:?}");
            assert_eq!(chain.len(), painter.fonts.len(), "every other one follows");
        }
        // 骨 is written differently in the two Chinese scripts, and the
        // window of each shows its own (DESIGN.md).
        let regional = |language| {
            let font = painter.fonts.get(&language)?;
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
