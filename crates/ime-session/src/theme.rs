//! System color palettes and contrast guarantees shared across OS frontends.
//!
//! Each frontend reads its OS theme (`kdeglobals` on KDE/Linux, Personalize /
//! DWM / High Contrast settings on Windows) and turns it into a [`Palette`].
//! Parsing and WCAG 2.1 contrast enforcement live here so every OS follows the
//! same legibility rules and is tested everywhere.

use ime_core::Os;
use std::path::{Path, PathBuf};

/// Minimum WCAG 2.1 contrast ratio for normal text and key status markers.
pub const MIN_TEXT_CONTRAST: f64 = 4.5;

/// An sRGB color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub const fn to_array(self) -> [u8; 3] {
        [self.r, self.g, self.b]
    }

    /// Extract `[r, g, b]` from a Windows `COLORREF` / DWM `ABGR` (`0x??BBGGRR`).
    pub const fn from_bgr_u32(bgr: u32) -> Self {
        Self {
            r: (bgr & 0xFF) as u8,
            g: ((bgr >> 8) & 0xFF) as u8,
            b: ((bgr >> 16) & 0xFF) as u8,
        }
    }

    /// Pack into a Windows `COLORREF` (`0x00BBGGRR`).
    pub const fn to_bgr_u32(self) -> u32 {
        (self.r as u32) | ((self.g as u32) << 8) | ((self.b as u32) << 16)
    }
}

/// Roles for popup surfaces drawn directly by easime (mode box, candidates).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Palette {
    pub surface: Rgb,
    pub border: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
    pub selected_bg: Rgb,
    pub selected_text: Rgb,
    pub selected_muted: Rgb,
    pub high_contrast: bool,
}

impl Palette {
    /// Default dark palette (matches the pre-theme palette with contrast-safe muted text).
    pub fn dark() -> Self {
        let surface = Rgb::new(0x20, 0x22, 0x26);
        let text = ensure_contrast(surface, Rgb::new(0xF2, 0xF2, 0xF2), MIN_TEXT_CONTRAST);
        let muted = ensure_contrast(surface, Rgb::new(0xB6, 0xBA, 0xC2), MIN_TEXT_CONTRAST);
        let selected_bg = Rgb::new(0x35, 0x55, 0x75);
        let selected_text =
            ensure_contrast(selected_bg, Rgb::new(0xFF, 0xFF, 0xFF), MIN_TEXT_CONTRAST);
        let selected_muted =
            ensure_contrast(selected_bg, Rgb::new(0xDC, 0xE6, 0xF0), MIN_TEXT_CONTRAST);
        Self {
            surface,
            border: Rgb::new(0x48, 0x4C, 0x54),
            text,
            muted,
            selected_bg,
            selected_text,
            selected_muted,
            high_contrast: false,
        }
    }

    /// Default light palette.
    pub fn light() -> Self {
        let surface = Rgb::new(0xF7, 0xF8, 0xFA);
        let text = ensure_contrast(surface, Rgb::new(0x18, 0x1A, 0x1F), MIN_TEXT_CONTRAST);
        let muted = ensure_contrast(surface, Rgb::new(0x50, 0x56, 0x62), MIN_TEXT_CONTRAST);
        let selected_bg = Rgb::new(0x1A, 0x64, 0xB8);
        let selected_text =
            ensure_contrast(selected_bg, Rgb::new(0xFF, 0xFF, 0xFF), MIN_TEXT_CONTRAST);
        let selected_muted =
            ensure_contrast(selected_bg, Rgb::new(0xE3, 0xEE, 0xFA), MIN_TEXT_CONTRAST);
        Self {
            surface,
            border: Rgb::new(0xC4, 0xC9, 0xD4),
            text,
            muted,
            selected_bg,
            selected_text,
            selected_muted,
            high_contrast: false,
        }
    }

    /// Derive a palette from system dark/light mode, optional accent color, and
    /// high-contrast flag.
    pub fn from_system(dark: bool, accent: Option<Rgb>, high_contrast: bool) -> Self {
        if high_contrast {
            let (surface, text, default_accent) = if dark {
                (
                    Rgb::new(0x00, 0x00, 0x00),
                    Rgb::new(0xFF, 0xFF, 0xFF),
                    Rgb::new(0x1A, 0xEB, 0xFF),
                )
            } else {
                (
                    Rgb::new(0xFF, 0xFF, 0xFF),
                    Rgb::new(0x00, 0x00, 0x00),
                    Rgb::new(0x37, 0x00, 0x6E),
                )
            };
            return Self::from_explicit(
                surface,
                text,
                Some(text),
                accent.unwrap_or(default_accent),
                None,
                true,
            );
        }

        let mut palette = if dark { Self::dark() } else { Self::light() };
        if let Some(accent) = accent {
            let selected_text = ensure_contrast(accent, palette.selected_text, MIN_TEXT_CONTRAST);
            let selected_muted = derive_muted(accent, selected_text, 0.80);
            palette.selected_bg = accent;
            palette.selected_text = selected_text;
            palette.selected_muted = selected_muted;
        }
        palette
    }

    /// Build a palette from explicit OS colors while enforcing >= 4.5:1 text
    /// contrast across all surfaces.
    pub fn from_explicit(
        surface: Rgb,
        text: Rgb,
        border: Option<Rgb>,
        selected_bg: Rgb,
        selected_text: Option<Rgb>,
        high_contrast: bool,
    ) -> Self {
        let text = ensure_contrast(surface, text, MIN_TEXT_CONTRAST);
        let muted = if high_contrast {
            text
        } else {
            derive_muted(surface, text, 0.72)
        };
        let border = border.unwrap_or_else(|| {
            if high_contrast {
                text
            } else {
                blend(surface, text, 0.22)
            }
        });
        let preferred_selected = selected_text.unwrap_or(Rgb::new(0xFF, 0xFF, 0xFF));
        let selected_text = ensure_contrast(selected_bg, preferred_selected, MIN_TEXT_CONTRAST);
        let selected_muted = if high_contrast {
            selected_text
        } else {
            derive_muted(selected_bg, selected_text, 0.80)
        };
        Self {
            surface,
            border,
            text,
            muted,
            selected_bg,
            selected_text,
            selected_muted,
            high_contrast,
        }
    }

    /// Resolve a user theme override (`system`, `light`, `dark`, `high_contrast`)
    /// against the detected `system` palette.
    pub fn resolve(mode: easime_config::ThemeMode, system: Self) -> Self {
        match mode {
            easime_config::ThemeMode::System => system,
            easime_config::ThemeMode::Light => Self::light(),
            easime_config::ThemeMode::Dark => Self::dark(),
            easime_config::ThemeMode::HighContrast => Self::from_system(true, None, true),
        }
    }
}

/// WCAG 2.1 relative luminance (0.0 for black to 1.0 for white).
pub fn relative_luminance(rgb: Rgb) -> f64 {
    fn channel(c: u8) -> f64 {
        let v = f64::from(c) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(rgb.r) + 0.7152 * channel(rgb.g) + 0.0722 * channel(rgb.b)
}

/// WCAG 2.1 contrast ratio (1.0 to 21.0).
pub fn contrast_ratio(a: Rgb, b: Rgb) -> f64 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (light, dark) = if la >= lb { (la, lb) } else { (lb, la) };
    (light + 0.05) / (dark + 0.05)
}

/// Return `preferred` when it reaches at least `min_ratio` against `bg`;
/// otherwise choose `#FFFFFF` or `#111111` (whichever yields higher contrast,
/// falling back to `#000000` only if mid-grey needs it to meet `min_ratio`).
pub fn ensure_contrast(bg: Rgb, preferred: Rgb, min_ratio: f64) -> Rgb {
    if contrast_ratio(bg, preferred) >= min_ratio {
        return preferred;
    }
    let white = Rgb::new(0xFF, 0xFF, 0xFF);
    let dark = Rgb::new(0x11, 0x11, 0x11);
    let rw = contrast_ratio(bg, white);
    let rd = contrast_ratio(bg, dark);
    let best = if rw >= rd { white } else { dark };
    if contrast_ratio(bg, best) >= min_ratio {
        return best;
    }
    let black = Rgb::new(0x00, 0x00, 0x00);
    if contrast_ratio(bg, black) > contrast_ratio(bg, white) {
        black
    } else {
        white
    }
}

fn blend(a: Rgb, b: Rgb, weight_b: f64) -> Rgb {
    let w = weight_b.clamp(0.0, 1.0);
    let mix = |ca: u8, cb: u8| -> u8 {
        ((1.0 - w) * f64::from(ca) + w * f64::from(cb))
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Rgb::new(mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b))
}

fn derive_muted(bg: Rgb, strong_text: Rgb, weight_text: f64) -> Rgb {
    let candidate = blend(bg, strong_text, weight_text);
    if contrast_ratio(bg, candidate) >= MIN_TEXT_CONTRAST {
        candidate
    } else {
        ensure_contrast(bg, strong_text, MIN_TEXT_CONTRAST)
    }
}

/// Path to KDE's `kdeglobals` configuration file on `os`, or `None` on OSes
/// that do not use it.
pub fn kdeglobals_path_for(
    os: Os,
    xdg_config_home: Option<&Path>,
    home: Option<&Path>,
) -> Option<PathBuf> {
    if os != Os::Linux {
        return None;
    }
    let base = xdg_config_home
        .filter(|path| !path.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .or_else(|| {
            home.filter(|path| !path.as_os_str().is_empty())
                .map(|home| home.join(".config"))
        })?;
    Some(base.join("kdeglobals"))
}

/// Parse KDE `kdeglobals` theme settings (`[General]`, `[Colors:Window]`,
/// `[Colors:Selection]`) into a [`Palette`]. Returns `None` when the file
/// contains no recognized theme keys.
pub fn parse_kdeglobals(contents: &str) -> Option<Palette> {
    let mut section = String::new();
    let mut color_scheme: Option<String> = None;
    let mut accent_color: Option<Rgb> = None;
    let mut window_bg: Option<Rgb> = None;
    let mut window_fg: Option<Rgb> = None;
    let mut window_inactive: Option<Rgb> = None;
    let mut selection_bg: Option<Rgb> = None;
    let mut selection_fg: Option<Rgb> = None;

    for raw_line in contents.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[')
            && let Some(name) = rest.strip_suffix(']')
        {
            section = name.trim().to_owned();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match (section.as_str(), key) {
            ("General", "ColorScheme") if !value.is_empty() => {
                color_scheme = Some(value.to_owned());
            }
            ("General", "AccentColor") => {
                accent_color = parse_rgb(value);
            }
            ("Colors:Window", "BackgroundNormal") => {
                window_bg = parse_rgb(value);
            }
            ("Colors:Window", "ForegroundNormal") => {
                window_fg = parse_rgb(value);
            }
            ("Colors:Window", "ForegroundInactive") => {
                window_inactive = parse_rgb(value);
            }
            ("Colors:Selection", "BackgroundNormal") => {
                selection_bg = parse_rgb(value);
            }
            ("Colors:Selection", "ForegroundNormal") => {
                selection_fg = parse_rgb(value);
            }
            _ => {}
        }
    }

    if color_scheme.is_none()
        && accent_color.is_none()
        && window_bg.is_none()
        && window_fg.is_none()
        && window_inactive.is_none()
        && selection_bg.is_none()
        && selection_fg.is_none()
    {
        return None;
    }

    let scheme_lower = color_scheme
        .as_deref()
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let high_contrast =
        scheme_lower.contains("highcontrast") || scheme_lower.contains("high contrast");

    let dark = match window_bg {
        Some(bg) => relative_luminance(bg) < 0.25,
        None => !scheme_lower.contains("light"),
    };

    let selected_bg = accent_color.or(selection_bg);
    let selected_text = if accent_color.is_some() && selection_bg != accent_color {
        None
    } else {
        selection_fg
    };

    let mut palette = match window_bg {
        Some(surface) => {
            let defaults = Palette::from_system(dark, selected_bg, high_contrast);
            let text = window_fg.unwrap_or(defaults.text);
            let border = if high_contrast {
                None
            } else {
                Some(blend(
                    surface,
                    ensure_contrast(surface, text, MIN_TEXT_CONTRAST),
                    0.22,
                ))
            };
            Palette::from_explicit(
                surface,
                text,
                border,
                selected_bg.unwrap_or(defaults.selected_bg),
                selected_text,
                high_contrast,
            )
        }
        None => Palette::from_system(dark, selected_bg, high_contrast),
    };

    if !high_contrast
        && let Some(inactive) = window_inactive
        && contrast_ratio(palette.surface, inactive) >= MIN_TEXT_CONTRAST
    {
        palette.muted = inactive;
    }

    Some(palette)
}

fn parse_rgb(value: &str) -> Option<Rgb> {
    if let Some(hex) = value.strip_prefix('#')
        && hex.len() == 6
    {
        let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
        return Some(Rgb::new(r, g, b));
    }
    let mut parts = value.split(',').map(|part| part.trim().parse::<u8>().ok());
    let r = parts.next()??;
    let g = parts.next()??;
    let b = parts.next()??;
    if let Some(alpha) = parts.next() {
        alpha?;
    }
    if parts.next().is_some() {
        return None;
    }
    Some(Rgb::new(r, g, b))
}

/// Build a [`Palette`] from Windows theme readings:
/// - `apps_use_light_theme`: `HKCU\...\Personalize\AppsUseLightTheme` (`Some(true)` = light)
/// - `accent_abgr`: `HKCU\...\DWM\AccentColor` (`0xAABBGGRR`)
/// - `high_contrast`: when Windows reports `HCF_HIGHCONTRASTON`, the four
///   `GetSysColor` values `(COLOR_WINDOW, COLOR_WINDOWTEXT, COLOR_HIGHLIGHT,
///   COLOR_HIGHLIGHTTEXT)`.
pub fn from_windows(
    apps_use_light_theme: Option<bool>,
    accent_abgr: Option<u32>,
    high_contrast: Option<(u32, u32, u32, u32)>,
) -> Palette {
    if let Some((window, window_text, highlight, highlight_text)) = high_contrast {
        let surface = Rgb::from_bgr_u32(window);
        let text = Rgb::from_bgr_u32(window_text);
        let selected_bg = Rgb::from_bgr_u32(highlight);
        let selected_text = Rgb::from_bgr_u32(highlight_text);
        return Palette::from_explicit(
            surface,
            text,
            Some(ensure_contrast(surface, text, MIN_TEXT_CONTRAST)),
            selected_bg,
            Some(selected_text),
            true,
        );
    }
    let dark = !apps_use_light_theme.unwrap_or(false);
    let accent = accent_abgr.map(Rgb::from_bgr_u32);
    Palette::from_system(dark, accent, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_wcag(palette: &Palette) {
        assert!(
            contrast_ratio(palette.surface, palette.text) >= MIN_TEXT_CONTRAST,
            "surface vs text contrast too low: {palette:?}"
        );
        assert!(
            contrast_ratio(palette.surface, palette.muted) >= MIN_TEXT_CONTRAST,
            "surface vs muted contrast too low: {palette:?}"
        );
        assert!(
            contrast_ratio(palette.selected_bg, palette.selected_text) >= MIN_TEXT_CONTRAST,
            "selected_bg vs selected_text contrast too low: {palette:?}"
        );
        assert!(
            contrast_ratio(palette.selected_bg, palette.selected_muted) >= MIN_TEXT_CONTRAST,
            "selected_bg vs selected_muted contrast too low: {palette:?}"
        );
    }

    #[test]
    fn default_and_extreme_accents_meet_wcag_contrast() {
        assert_wcag(&Palette::dark());
        assert_wcag(&Palette::light());
        for accent in [
            Rgb::new(0x00, 0x00, 0x00),
            Rgb::new(0xFF, 0xFF, 0xFF),
            Rgb::new(0xFF, 0xEB, 0x3B), // bright yellow
            Rgb::new(0x76, 0x76, 0x76), // mid grey edge case
            Rgb::new(0x0A, 0x24, 0x6A), // deep navy
            Rgb::new(0x3D, 0xAE, 0xE9), // Breeze blue
        ] {
            for dark in [false, true] {
                for hc in [false, true] {
                    assert_wcag(&Palette::from_system(dark, Some(accent), hc));
                }
            }
        }
    }

    #[test]
    fn parse_kdeglobals_reads_breeze_light_dark_accent_and_high_contrast() {
        let breeze_light = "\
[General]
ColorScheme=BreezeLight

[Colors:Window]
BackgroundNormal=239,240,241
ForegroundNormal=35,38,41
ForegroundInactive=112,125,138

[Colors:Selection]
BackgroundNormal=61,174,233
ForegroundNormal=255,255,255
";
        let light = parse_kdeglobals(breeze_light).unwrap();
        assert!(!light.high_contrast);
        assert_eq!(light.surface, Rgb::new(239, 240, 241));
        assert_eq!(light.text, Rgb::new(35, 38, 41));
        assert_eq!(light.selected_bg, Rgb::new(61, 174, 233));
        assert_wcag(&light);

        let breeze_dark_accent = "\
[General]
ColorScheme=BreezeDark
AccentColor=233,84,32,255

[Colors:Window]
BackgroundNormal=35,38,41
ForegroundNormal=252,252,252
ForegroundInactive=161,169,177
";
        let dark = parse_kdeglobals(breeze_dark_accent).unwrap();
        assert!(!dark.high_contrast);
        assert_eq!(dark.surface, Rgb::new(35, 38, 41));
        assert_eq!(dark.selected_bg, Rgb::new(233, 84, 32));
        assert_eq!(dark.muted, Rgb::new(161, 169, 177));
        assert_wcag(&dark);

        let high_contrast = "\
[General]
ColorScheme=BreezeHighContrast

[Colors:Window]
BackgroundNormal=0,0,0
ForegroundNormal=255,255,255

[Colors:Selection]
BackgroundNormal=26,235,255
ForegroundNormal=0,0,0
";
        let hc = parse_kdeglobals(high_contrast).unwrap();
        assert!(hc.high_contrast);
        assert_eq!(hc.surface, Rgb::new(0, 0, 0));
        assert_eq!(hc.border, Rgb::new(255, 255, 255));
        assert_eq!(hc.selected_bg, Rgb::new(26, 235, 255));
        assert_eq!(hc.selected_text, Rgb::new(0, 0, 0));
        assert_wcag(&hc);

        assert_eq!(parse_kdeglobals(""), None);
        assert_eq!(parse_kdeglobals("[KDE]\nsingleClick=false\n"), None);
    }

    #[test]
    fn from_windows_handles_light_dark_accent_and_high_contrast() {
        let dark = from_windows(None, None, None);
        assert_eq!(dark, Palette::dark());
        assert_wcag(&dark);

        // ABGR 0xFF_EA_B0_00 -> R=0x00, G=0xB0, B=0xEA
        let light = from_windows(Some(true), Some(0xFFEA_B000), None);
        assert!(!light.high_contrast);
        assert_eq!(light.surface, Palette::light().surface);
        assert_eq!(light.selected_bg, Rgb::new(0x00, 0xB0, 0xEA));
        assert_wcag(&light);

        let hc = from_windows(
            Some(true),
            Some(0xFF00_00FF),
            Some((0x000000, 0xFFFFFF, 0xFFFF00, 0x000000)),
        );
        assert!(hc.high_contrast);
        assert_eq!(hc.surface, Rgb::new(0, 0, 0));
        assert_eq!(hc.text, Rgb::new(255, 255, 255));
        assert_eq!(hc.selected_bg, Rgb::new(0, 255, 255));
        assert_eq!(hc.selected_text, Rgb::new(0, 0, 0));
        assert_wcag(&hc);
    }

    #[test]
    fn kdeglobals_path_is_linux_only_and_uses_xdg_or_home() {
        let xdg = Path::new("xdg-cfg");
        let home = Path::new("user-home");
        assert_eq!(
            kdeglobals_path_for(Os::Linux, Some(xdg), Some(home)),
            Some(xdg.join("kdeglobals"))
        );
        assert_eq!(
            kdeglobals_path_for(Os::Linux, None, Some(home)),
            Some(home.join(".config").join("kdeglobals"))
        );
        assert_eq!(
            kdeglobals_path_for(Os::Windows, Some(xdg), Some(home)),
            None
        );
        assert_eq!(kdeglobals_path_for(Os::MacOs, Some(xdg), Some(home)), None);
    }

    #[test]
    fn resolve_theme_mode_applies_override_and_keeps_wcag_contrast() {
        use easime_config::ThemeMode;
        let custom_system = Palette::from_system(false, Some(Rgb::new(0x10, 0x70, 0x30)), false);
        assert_eq!(
            Palette::resolve(ThemeMode::System, custom_system),
            custom_system
        );
        assert_eq!(
            Palette::resolve(ThemeMode::Light, custom_system),
            Palette::light()
        );
        assert_eq!(
            Palette::resolve(ThemeMode::Dark, custom_system),
            Palette::dark()
        );
        let hc = Palette::resolve(ThemeMode::HighContrast, custom_system);
        assert!(hc.high_contrast);
        assert_wcag(&hc);
    }
}
