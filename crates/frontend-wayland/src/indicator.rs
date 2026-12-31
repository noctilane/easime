//! The language indicator box: a small rounded square with one glyph in it
//! ("A", "한", "あ", "中"), drawn into an ARGB8888 pixel buffer.
//!
//! This module is pure (no Wayland, no file access): give it a glyph and,
//! optionally, a font, and it returns pixels. Finding a font is the job of
//! [`crate::font`]. Without a font (or if the font lacks the glyph) the box is
//! still drawn, just empty, because a missing font must never break typing.
//!
//! **Portable drawing, shared letter.** Which glyph stands for a language is shared
//! (`ime_session::indicator`); this module only draws it.

use ab_glyph::{Font, PxScale, point};
use ime_session::Palette;

/// Edge length of the box in logical pixels.
pub const BOX_SIZE: u32 = 48;

/// Opacity of the box: slightly see-through.
const BOX_ALPHA: u8 = 0xE0;
/// Opacity of the task bar icon: nearly opaque for crisp contrast, with a
/// subtle border so the badge stands out on dark panels.
const TRAY_ALPHA: u8 = 0xF8;
const TRAY_BORDER_ALPHA: u8 = 0x90;
/// Corner radius as a fraction of the box size.
const RADIUS: f32 = 0.22;
/// Corner radius for the task bar badge.
const TRAY_RADIUS: f32 = 0.20;
/// Glyph height (font size) as a fraction of the box size.
const GLYPH_SIZE: f32 = 0.64;
/// Target ink size as a fraction of the task bar icon size (leaves ~12% margin
/// on each side so the letter fills ~76% of the icon's actual pixel height/width,
/// matching the visual weight of neighbouring 16–24 px system tray icons).
const TRAY_INK_FRACTION: f32 = 0.76;

/// The glyph shown for a language (shared by every frontend).
pub use ime_session::indicator::language_glyph as glyph_for;

/// An ARGB8888 image as `wl_shm` wants it: little-endian 32-bit words with
/// premultiplied alpha, so the bytes are B, G, R, A.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    /// Bytes per row.
    pub stride: u32,
    pub data: Vec<u8>,
}

impl Bitmap {
    /// The pixel at (x, y) as `[a, r, g, b]` (premultiplied).
    pub fn argb(&self, x: u32, y: u32) -> [u8; 4] {
        let i = (y * self.stride + x * 4) as usize;
        [
            self.data[i + 3],
            self.data[i + 2],
            self.data[i + 1],
            self.data[i],
        ]
    }

    /// True if any pixel is not fully transparent.
    pub fn has_visible_pixels(&self) -> bool {
        self.data.as_chunks::<4>().0.iter().any(|p| p[3] != 0)
    }

    /// Number of pixels brighter than the dark box and its frame, i.e.
    /// belonging to the glyph (or its anti-aliased edge).
    pub fn glyph_pixels(&self) -> usize {
        let dark = Palette::dark();
        let frame = [dark.surface, dark.border]
            .into_iter()
            .flat_map(|color| color.to_array())
            .fold(0, u8::max);
        let bg_light = u32::from(frame) + 16;
        self.data
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] != 0 && p[0].max(p[1]).max(p[2]) as u32 > bg_light)
            .count()
    }

    /// Un-premultiplied RGBA bytes, for writing PNG files.
    pub fn to_rgba(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity((self.width * self.height * 4) as usize);
        for y in 0..self.height {
            for x in 0..self.width {
                let [a, r, g, b] = self.argb(x, y);
                let un = |c: u8| {
                    if a == 0 {
                        0
                    } else {
                        ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8
                    }
                };
                out.extend_from_slice(&[un(r), un(g), un(b), a]);
            }
        }
        out
    }
}

/// Signed distance from (px, py) to a rounded square of edge `size` and corner
/// `radius` (negative inside, positive outside).
fn box_sdf(px: f32, py: f32, size: f32, radius: f32) -> f32 {
    let half = size / 2.0;
    let qx = (px - half).abs() - (half - radius);
    let qy = (py - half).abs() - (half - radius);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - radius
}

/// The two places a box is drawn for: how round, how opaque and how framed.
struct Shape {
    radius: f32,
    /// Opacity of the inside and of the frame.
    alpha: (f32, f32),
    /// Thickness of the frame in pixels.
    stroke: f32,
}

impl Shape {
    /// The box next to the text cursor.
    fn cursor(size: u32, palette: &Palette) -> Self {
        let scale = (size / BOX_SIZE).max(1);
        Self {
            radius: RADIUS,
            alpha: opacity(palette, BOX_ALPHA, BOX_ALPHA),
            stroke: (scale * if palette.high_contrast { 2 } else { 1 }) as f32,
        }
    }

    /// The task bar icon.
    fn tray(palette: &Palette) -> Self {
        Self {
            radius: TRAY_RADIUS,
            alpha: opacity(palette, TRAY_ALPHA, TRAY_BORDER_ALPHA),
            stroke: if palette.high_contrast { 2.0 } else { 1.0 },
        }
    }
}

/// High contrast is never see-through.
fn opacity(palette: &Palette, inside: u8, frame: u8) -> (f32, f32) {
    if palette.high_contrast {
        (1.0, 1.0)
    } else {
        (f32::from(inside) / 255.0, f32::from(frame) / 255.0)
    }
}

/// An empty box of `size` pixels, with anti-aliased corners.
fn rounded_box(size: u32, shape: &Shape, palette: &Palette) -> Bitmap {
    let stride = size * 4;
    let mut data = vec![0u8; (stride * size) as usize];
    let radius = size as f32 * shape.radius;
    let (surface, frame) = (palette.surface.to_array(), palette.border.to_array());
    for y in 0..size {
        for x in 0..size {
            let sdf = box_sdf(x as f32 + 0.5, y as f32 + 0.5, size as f32, radius);
            let outer = (0.5 - sdf).clamp(0.0, 1.0);
            let inner = (0.5 - (sdf + shape.stroke)).clamp(0.0, 1.0);
            let inside = shape.alpha.0 * inner;
            let edge = shape.alpha.1 * (outer - inner).clamp(0.0, 1.0);

            let i = (y * stride + x * 4) as usize;
            let alpha = ((inside + edge).clamp(0.0, 1.0) * 255.0).round();
            // Blue, green, red: premultiplied, so never above the alpha.
            for channel in 0..3 {
                let value =
                    f32::from(surface[2 - channel]) * inside + f32::from(frame[2 - channel]) * edge;
                data[i + channel] = value.round().clamp(0.0, alpha) as u8;
            }
            data[i + 3] = alpha as u8;
        }
    }
    Bitmap {
        width: size,
        height: size,
        stride,
        data,
    }
}

/// Draw the indicator box with `glyph` in it, in the colours of `palette`.
/// `font` may be `None`, or lack the glyph; the box is then empty.
pub fn render_with_palette<F: Font>(
    glyph: char,
    font: Option<&F>,
    size: u32,
    palette: &Palette,
) -> Bitmap {
    let size = size.max(8);
    let mut bitmap = rounded_box(size, &Shape::cursor(size, palette), palette);
    if let Some(font) = font {
        let scale = PxScale::from(size as f32 * GLYPH_SIZE);
        draw_glyph(&mut bitmap, glyph, font, scale, palette.text.to_array());
    }
    bitmap
}

/// Draw the indicator box with a short ASCII fallback label (e.g. `"KO"`, `"JA"`)
/// when no font provides the language's CJK glyph.
pub fn render_label_with_palette<F: Font>(
    label: &str,
    font: &F,
    size: u32,
    palette: &Palette,
) -> Bitmap {
    let size = size.max(8);
    let mut bitmap = rounded_box(size, &Shape::cursor(size, palette), palette);
    draw_label(&mut bitmap, label, font, 0.72, palette.text.to_array());
    bitmap
}

/// Draw the task bar badge with `glyph` in it, in the colours of `palette`.
///
/// Unlike the 48×48 cursor-adjacent box, the task bar icon is shown at
/// 16–24 px alongside full-bleed system tray icons. It therefore scales the
/// glyph so its actual ink bounding box fills [`TRAY_INK_FRACTION`] of the
/// badge, and adds a subtle 1 px border so the badge remains distinct on dark
/// panels.
pub fn render_tray_with_palette<F: Font>(
    glyph: char,
    font: Option<&F>,
    size: u32,
    palette: &Palette,
) -> Bitmap {
    let size = size.max(8);
    let mut bitmap = rounded_box(size, &Shape::tray(palette), palette);
    if let Some(font) = font {
        let scale = tray_glyph_scale(glyph, font, size);
        draw_glyph(&mut bitmap, glyph, font, scale, palette.text.to_array());
    }
    bitmap
}

/// Draw the task bar badge with a short ASCII fallback label (e.g. `"KO"`, `"JA"`).
pub fn render_tray_label_with_palette<F: Font>(
    label: &str,
    font: &F,
    size: u32,
    palette: &Palette,
) -> Bitmap {
    let size = size.max(8);
    let mut bitmap = rounded_box(size, &Shape::tray(palette), palette);
    let ink = palette.text.to_array();
    draw_label(&mut bitmap, label, font, TRAY_INK_FRACTION, ink);
    bitmap
}

/// Choose a `PxScale` so the glyph's actual ink bounding box fills
/// [`TRAY_INK_FRACTION`] of `size` (clamped so neither width nor height
/// overflows the badge).
fn tray_glyph_scale<F: Font>(glyph: char, font: &F, size: u32) -> PxScale {
    let id = font.glyph_id(glyph);
    let ref_px = size as f32;
    let probe = id.with_scale_and_position(PxScale::from(ref_px), point(0.0, 0.0));
    if let Some(outlined) = font.outline_glyph(probe) {
        let bounds = outlined.px_bounds();
        let max_dim = bounds.width().max(bounds.height());
        if max_dim.is_finite() && max_dim > 0.0 {
            let target = size as f32 * TRAY_INK_FRACTION;
            let scaled = (ref_px * target / max_dim).clamp(ref_px * 0.64, ref_px * 1.35);
            return PxScale::from(scaled);
        }
    }
    PxScale::from(size as f32 * 0.85)
}

/// Composite a short string centred on its combined ink bounds over the box.
fn draw_label<F: Font>(
    bitmap: &mut Bitmap,
    label: &str,
    font: &F,
    target_fraction: f32,
    foreground: [u8; 3],
) {
    use ab_glyph::ScaleFont;
    let ids: Vec<_> = label
        .chars()
        .map(|ch| font.glyph_id(ch))
        .filter(|id| id.0 != 0)
        .collect();
    if ids.is_empty() {
        return;
    }
    let size = bitmap.width;
    let ref_px = size as f32;
    let measure_bounds = |scale: PxScale| {
        let scaled = font.as_scaled(scale);
        let mut cursor = 0.0f32;
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        let mut placed = Vec::with_capacity(ids.len());
        for &id in &ids {
            if let Some(outlined) =
                font.outline_glyph(id.with_scale_and_position(scale, point(cursor, 0.0)))
            {
                let b = outlined.px_bounds();
                min_x = min_x.min(b.min.x);
                min_y = min_y.min(b.min.y);
                max_x = max_x.max(b.max.x);
                max_y = max_y.max(b.max.y);
            }
            placed.push((id, cursor));
            cursor += scaled.h_advance(id);
        }
        (placed, min_x, min_y, max_x, max_y)
    };
    let (_, min_x, min_y, max_x, max_y) = measure_bounds(PxScale::from(ref_px));
    let (w, h) = (max_x - min_x, max_y - min_y);
    let max_dim = w.max(h);
    if !max_dim.is_finite() || max_dim <= 0.0 {
        return;
    }
    let fit = (ref_px * (ref_px * target_fraction) / max_dim).clamp(6.0, ref_px * 0.9);
    let scale = PxScale::from(fit);
    let (placed, min_x, min_y, max_x, max_y) = measure_bounds(scale);
    let (w, h) = (max_x - min_x, max_y - min_y);
    let ox = (size as f32 - w) / 2.0 - min_x;
    let oy = (size as f32 - h) / 2.0 - min_y;
    for (id, x) in placed {
        let Some(outlined) =
            font.outline_glyph(id.with_scale_and_position(scale, point(ox + x, oy)))
        else {
            continue;
        };
        composite_outline(bitmap, &outlined, foreground);
    }
}

/// Composite the glyph, centred on its ink bounds, over the background.
fn draw_glyph<F: Font>(
    bitmap: &mut Bitmap,
    glyph: char,
    font: &F,
    scale: PxScale,
    foreground: [u8; 3],
) {
    let size = bitmap.width;
    let id = font.glyph_id(glyph);
    // Glyph 0 is ".notdef" (the "tofu" box): better to show nothing.
    if id.0 == 0 {
        return;
    }
    // First pass at the origin only to measure the ink.
    let probe = id.with_scale_and_position(scale, point(0.0, 0.0));
    let Some(outlined) = font.outline_glyph(probe) else {
        return;
    };
    let bounds = outlined.px_bounds();
    let (w, h) = (bounds.width(), bounds.height());
    if !(w.is_finite() && h.is_finite()) || w <= 0.0 || h <= 0.0 {
        return;
    }
    let origin = point(
        (size as f32 - w) / 2.0 - bounds.min.x,
        (size as f32 - h) / 2.0 - bounds.min.y,
    );
    // Draw again at the final origin, which keeps the sub-pixel offset.
    let placed = id.with_scale_and_position(scale, origin);
    let Some(outlined) = font.outline_glyph(placed) else {
        return;
    };
    composite_outline(bitmap, &outlined, foreground);
}

fn composite_outline(bitmap: &mut Bitmap, outlined: &ab_glyph::OutlinedGlyph, foreground: [u8; 3]) {
    let size = bitmap.width;
    let data = &mut bitmap.data;
    let bounds = outlined.px_bounds();
    outlined.draw(|gx, gy, coverage| {
        let x = bounds.min.x.floor() as i64 + gx as i64;
        let y = bounds.min.y.floor() as i64 + gy as i64;
        if x < 0 || y < 0 || x >= size as i64 || y >= size as i64 {
            return;
        }
        let i = (y as u32 * size * 4 + x as u32 * 4) as usize;
        let c = coverage.clamp(0.0, 1.0);
        // Source-over with a premultiplied destination; the glyph is opaque.
        let a = data[i + 3] as f32 / 255.0;
        let out_a = c + a * (1.0 - c);
        for (k, fg) in [foreground[2], foreground[1], foreground[0]]
            .into_iter()
            .enumerate()
        {
            let v = fg as f32 * c + data[i + k] as f32 * (1.0 - c);
            data[i + k] = v.round().clamp(0.0, 255.0) as u8;
        }
        data[i + 3] = (out_a * 255.0).round() as u8;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The dark palette's box, without its frame.
    const BACKGROUND: [u8; 4] = [0x20, 0x22, 0x26, BOX_ALPHA];

    fn render<F: Font>(glyph: char, font: Option<&F>, size: u32) -> Bitmap {
        render_with_palette(glyph, font, size, &Palette::dark())
    }
    use ab_glyph::FontVec;
    use ime_core::Language;

    fn empty_box() -> Bitmap {
        render::<FontVec>('A', None, BOX_SIZE)
    }

    #[test]
    fn glyphs_per_language() {
        // The mapping itself is tested in ime-session; the box must be able to
        // draw each of its glyphs.
        for language in [Language::English, Language::Korean, Language::Japanese] {
            assert_ne!(glyph_for(language), ' ');
        }
    }

    #[test]
    fn size_and_stride_match_wl_shm_argb8888() {
        let b = empty_box();
        assert_eq!((b.width, b.height), (BOX_SIZE, BOX_SIZE));
        assert_eq!(b.stride, BOX_SIZE * 4);
        assert_eq!(b.data.len(), (BOX_SIZE * BOX_SIZE * 4) as usize);
    }

    #[test]
    fn box_without_a_font_is_a_visible_empty_square() {
        let b = empty_box();
        assert!(b.has_visible_pixels());
        assert_eq!(b.glyph_pixels(), 0);
    }

    #[test]
    fn corners_are_transparent_and_the_inside_is_translucent() {
        let b = empty_box();
        assert_eq!(b.argb(0, 0)[0], 0, "rounded corner");
        assert_eq!(b.argb(BOX_SIZE - 1, BOX_SIZE - 1)[0], 0, "rounded corner");
        let [a, r, g, bl] = b.argb(BOX_SIZE / 2, BOX_SIZE / 2);
        assert_eq!(a, BACKGROUND[3]);
        assert!(a < 255, "background must be translucent");
        // Premultiplied: colour never exceeds alpha.
        assert!(r <= a && g <= a && bl <= a);
        // Dark: well below the glyph colour.
        assert!(r < 0x40 && g < 0x40 && bl < 0x40);
    }

    #[test]
    fn every_pixel_is_valid_premultiplied() {
        let b = empty_box();
        for p in b.data.as_chunks::<4>().0.iter() {
            assert!(p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]);
        }
    }

    #[test]
    fn edge_midpoints_are_opaque_background_not_clipped() {
        let b = empty_box();
        for (x, y) in [
            (BOX_SIZE / 2, 0),
            (BOX_SIZE / 2, BOX_SIZE - 1),
            (0, BOX_SIZE / 2),
            (BOX_SIZE - 1, BOX_SIZE / 2),
        ] {
            assert_eq!(b.argb(x, y)[0], BACKGROUND[3], "edge pixel {x},{y}");
        }
    }

    #[test]
    fn other_sizes_scale_the_buffer() {
        let b = render::<FontVec>('A', None, 96);
        assert_eq!((b.width, b.stride), (96, 384));
        assert_eq!(b.data.len(), 96 * 384);
    }

    #[test]
    fn rgba_conversion_undoes_premultiplication() {
        let b = empty_box();
        let rgba = b.to_rgba();
        assert_eq!(rgba.len(), b.data.len());
        let i = ((BOX_SIZE / 2 * b.stride) + BOX_SIZE / 2 * 4) as usize;
        let px = &rgba[i..i + 4];
        assert_eq!(px[3], BACKGROUND[3]);
        for k in 0..3 {
            assert!((px[k] as i32 - BACKGROUND[k] as i32).abs() <= 2);
        }
        // Fully transparent pixels stay all zero.
        assert_eq!(&rgba[0..4], &[0, 0, 0, 0]);
    }

    /// A system font with `ch`, or `None` (then the test skips itself).
    fn any_system_font(ch: char) -> Option<crate::font::SystemFont> {
        let found = crate::font::font_order(Language::English)
            .into_iter()
            .find(|&language| glyph_for(language) == ch)
            .and_then(|language| crate::font::Fonts::system().font_for(language, ch));
        if found.is_none() {
            eprintln!("SKIPPED: no installed font contains {ch:?}; glyph pixels not checked");
        }
        found
    }

    #[test]
    fn latin_a_is_drawn_and_centred_when_any_font_exists() {
        let Some(font) = any_system_font('A') else {
            return;
        };
        let b = render('A', Some(&font), BOX_SIZE);
        assert!(
            b.glyph_pixels() > 20,
            "got {} glyph pixels",
            b.glyph_pixels()
        );
        assert_ink_centred(&b);
    }

    #[test]
    fn cjk_glyphs_are_drawn_when_a_cjk_font_exists() {
        for ch in ['한', 'あ', '中'] {
            let Some(font) = any_system_font(ch) else {
                continue;
            };
            let b = render(ch, Some(&font), BOX_SIZE);
            assert!(
                b.glyph_pixels() > 40,
                "{ch}: {} glyph pixels",
                b.glyph_pixels()
            );
            assert_ink_centred(&b);
        }
    }

    #[test]
    fn a_glyph_the_font_lacks_draws_no_tofu() {
        let Some(font) = any_system_font('A') else {
            return;
        };
        // A plane-16 private-use codepoint that no real font maps.
        let b = render('\u{10FFFD}', Some(&font), BOX_SIZE);
        assert_eq!(b.glyph_pixels(), 0);
    }

    #[test]
    fn tray_badge_draws_a_larger_letter_than_the_cursor_box_at_taskbar_sizes() {
        let Some(font) = any_system_font('A') else {
            return;
        };
        for size in [16, 22, 24, 32] {
            let popup = render('A', Some(&font), size);
            let tray = render_tray_with_palette('A', Some(&font), size, &Palette::dark());
            assert!(
                tray.glyph_pixels() > popup.glyph_pixels(),
                "size {size}: tray={} popup={}",
                tray.glyph_pixels(),
                popup.glyph_pixels()
            );
            assert_ink_centred(&tray);
        }
    }

    /// The bright pixels' centre of mass is near the middle of the box.
    fn assert_ink_centred(b: &Bitmap) {
        let (mut sx, mut sy, mut n) = (0.0f32, 0.0f32, 0.0f32);
        for y in 0..b.height {
            for x in 0..b.width {
                let p = b.argb(x, y);
                if p[0] != 0 && p[1].max(p[2]).max(p[3]) > 0x70 {
                    sx += x as f32;
                    sy += y as f32;
                    n += 1.0;
                }
            }
        }
        assert!(n > 0.0, "no ink");
        let (cx, cy) = (sx / n, sy / n);
        let mid = (b.width as f32 - 1.0) / 2.0;
        assert!(
            (cx - mid).abs() < 4.0 && (cy - mid).abs() < 4.0,
            "ink centre {cx},{cy}"
        );
    }

    #[test]
    fn render_with_palette_supports_light_dark_and_high_contrast() {
        let light = Palette::light();
        let light_bmp = render_with_palette::<FontVec>('A', None, BOX_SIZE, &light);
        let [a, r, g, b] = light_bmp.argb(BOX_SIZE / 2, BOX_SIZE / 2);
        assert_eq!(a, BACKGROUND[3]);
        assert!(
            r > 0x90 && g > 0x90 && b > 0x90,
            "light surface: {r},{g},{b}"
        );
        for p in light_bmp.data.as_chunks::<4>().0.iter() {
            assert!(p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]);
        }

        let hc = Palette::from_system(true, None, true);
        let hc_bmp = render_with_palette::<FontVec>('A', None, BOX_SIZE, &hc);
        let [hc_a, hc_r, hc_g, hc_b] = hc_bmp.argb(BOX_SIZE / 2, BOX_SIZE / 2);
        assert_eq!(hc_a, 0xFF, "high contrast box is opaque");
        assert_eq!((hc_r, hc_g, hc_b), (0, 0, 0));
        // Outer edge inside rounded box has high-contrast border color.
        assert_eq!(hc_bmp.argb(BOX_SIZE / 2, 1), [0xFF, 0xFF, 0xFF, 0xFF]);

        if let Some(font) = any_system_font('A') {
            let empty = render_with_palette('A', None::<&FontVec>, BOX_SIZE, &light);
            let drawn = render_with_palette('A', Some(&font), BOX_SIZE, &light);
            assert_ne!(empty.data, drawn.data, "dark glyph drawn on light box");
        }
    }

    #[test]
    fn render_tray_with_palette_supports_light_and_high_contrast() {
        let light = Palette::light();
        let light_bmp = render_tray_with_palette::<FontVec>('A', None, 24, &light);
        let [_, r, g, b] = light_bmp.argb(12, 12);
        assert!(
            r > 0x90 && g > 0x90 && b > 0x90,
            "light tray surface: {r},{g},{b}"
        );
        let hc = Palette::from_system(true, None, true);
        let hc_bmp = render_tray_with_palette::<FontVec>('A', None, 24, &hc);
        assert_eq!(hc_bmp.argb(12, 12), [0xFF, 0, 0, 0]);
        assert_eq!(hc_bmp.argb(12, 1), [0xFF, 0xFF, 0xFF, 0xFF]);
    }

    #[test]
    fn fallback_labels_draw_centered_text_in_box_and_tray() {
        let Some(font) = any_system_font('A') else {
            return;
        };
        let dark = Palette::dark();
        for label in ["KO", "JA"] {
            let popup = render_label_with_palette(label, &font, BOX_SIZE, &dark);
            assert!(popup.glyph_pixels() > 30, "{label} popup ink");
            assert_ink_centred(&popup);
            let tray = render_tray_label_with_palette(label, &font, 24, &dark);
            assert!(tray.glyph_pixels() > 20, "{label} tray ink");
            assert_ink_centred(&tray);
        }
    }
}
