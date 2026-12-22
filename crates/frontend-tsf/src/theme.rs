//! Reads Windows light/dark mode, DWM accent color, and High Contrast settings
//! into an [`ime_session::Palette`].

use ime_session::{Palette, Rgb};
use windows::Win32::Foundation::COLORREF;
use windows::Win32::Graphics::Gdi::{
    COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::{PCWSTR, w};

pub const fn colorref(rgb: Rgb) -> COLORREF {
    COLORREF(rgb.to_bgr_u32())
}

fn read_hkcu_dword(subkey: PCWSTR, value: PCWSTR) -> Option<u32> {
    let mut data = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: reading a REG_DWORD value from HKEY_CURRENT_USER into `data`.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey,
            value,
            RRF_RT_REG_DWORD,
            None,
            Some((&mut data as *mut u32).cast()),
            Some(&mut size),
        )
    };
    (status.0 == 0).then_some(data)
}

fn read_high_contrast() -> Option<(u32, u32, u32, u32)> {
    let mut hc = HIGHCONTRASTW {
        cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
        ..HIGHCONTRASTW::default()
    };
    // SAFETY: `hc` has valid `cbSize` matching `HIGHCONTRASTW`.
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            Some((&mut hc as *mut HIGHCONTRASTW).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .ok()?;
    if !hc.dwFlags.contains(HCF_HIGHCONTRASTON) {
        return None;
    }
    // SAFETY: standard SYS_COLOR_INDEX queries.
    unsafe {
        Some((
            GetSysColor(COLOR_WINDOW),
            GetSysColor(COLOR_WINDOWTEXT),
            GetSysColor(COLOR_HIGHLIGHT),
            GetSysColor(COLOR_HIGHLIGHTTEXT),
        ))
    }
}

/// Active Windows palette for popups (High Contrast overrides light/dark and accent).
pub fn system_palette() -> Palette {
    if let Some(hc) = read_high_contrast() {
        return ime_session::theme::from_windows(None, None, Some(hc));
    }
    let apps_use_light_theme = read_hkcu_dword(
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
        w!("AppsUseLightTheme"),
    )
    .map(|v| v != 0);
    let accent_abgr = read_hkcu_dword(w!("Software\\Microsoft\\Windows\\DWM"), w!("AccentColor"));
    ime_session::theme::from_windows(apps_use_light_theme, accent_abgr, None)
}

/// Active Windows palette for the taskbar mode icon (`SystemUsesLightTheme`,
/// falling back to `AppsUseLightTheme`; High Contrast overrides both).
pub fn taskbar_palette() -> Palette {
    if let Some(hc) = read_high_contrast() {
        return ime_session::theme::from_windows(None, None, Some(hc));
    }
    let system_light = read_hkcu_dword(
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
        w!("SystemUsesLightTheme"),
    )
    .or_else(|| {
        read_hkcu_dword(
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
        )
    })
    .map(|v| v != 0);
    let accent_abgr = read_hkcu_dword(w!("Software\\Microsoft\\Windows\\DWM"), w!("AccentColor"));
    ime_session::theme::from_windows(system_light, accent_abgr, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ime_session::theme::{MIN_TEXT_CONTRAST, contrast_ratio};

    #[test]
    fn system_palette_meets_wcag_contrast() {
        let p = system_palette();
        assert!(contrast_ratio(p.surface, p.text) >= MIN_TEXT_CONTRAST);
        assert!(contrast_ratio(p.surface, p.muted) >= MIN_TEXT_CONTRAST);
        assert!(contrast_ratio(p.selected_bg, p.selected_text) >= MIN_TEXT_CONTRAST);
        assert!(contrast_ratio(p.selected_bg, p.selected_muted) >= MIN_TEXT_CONTRAST);
    }
}
