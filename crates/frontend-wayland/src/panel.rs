//! The indicator box on screen: a `wl_surface` with the `zwp_input_panel_v1`
//! role, filled from `wl_shm` buffers made by [`crate::indicator`].
//!
//! What KWin does with such a surface (read from its source,
//! `src/inputpanelv1window.cpp`, `src/inputmethod.cpp` and
//! `src/wayland/inputmethod_v1.cpp`, as of Plasma 6.x):
//!
//! * `get_input_panel_surface` gives the surface the role
//!   `input_panel_surface_v1` and creates an `InputPanelV1Window`. KWin keeps
//!   only ONE such window: a second panel surface replaces (destroys) the
//!   first. So we create the surface once and reuse it.
//! * The window is positioned only after the client picks a mode:
//!   * `set_overlay_panel`: placed at the left edge of the focused text
//!     input's cursor rectangle, directly below it (flipped above it if it
//!     would leave the screen, clamped into the work area). The rectangle
//!     comes from text-input-v2/v3 `set_cursor_rectangle`; KWin repositions
//!     whenever it changes. Overlay panels are shown as soon as the surface is
//!     mapped, whether or not anyone asked for an on-screen keyboard.
//!   * `set_toplevel`: "virtual keyboard" mode: stuck to the bottom centre of
//!     the screen and shown only while KWin wants a keyboard. Not what we
//!     want.
//! * Nothing is visible before the first commit with a buffer attached
//!   (`mapped`). Attaching a null buffer and committing unmaps the window
//!   (`setHidden(true)`), and attaching a buffer again shows it again, so the
//!   surface can be reused for every flash of the box.
//! * The window never accepts keyboard focus (`acceptsFocus() == false`), so
//!   showing it does not steal typing. It does take pointer input unless the
//!   surface's input region is empty, so we set an empty input region.
//! * Size is whatever the surface size is (buffer size / buffer scale); there
//!   are no extra constraints. When `wl_surface` is v3+, we render at the
//!   compositor's preferred buffer scale (or the `wl_output` scale fallback on
//!   v3–v5 compositors) and attach with `set_buffer_scale`.
//! * Caveat: without a context (no focused text field) KWin has no cursor
//!   rectangle and would put the box in the top-left corner, so we unmap the
//!   box when the field loses focus. Text-input-v1 clients send no cursor
//!   rectangle at all, so for them the box lands at the top-left of the
//!   window.
//!
//! **OS-specific: Wayland.** The input panel surface is a KWin feature; other OSes
//! show the box and the candidate list with their own windows.

use crate::app::App;
use crate::font::Fonts;
use crate::indicator::{
    BOX_SIZE, Bitmap, glyph_for, render_label_with_palette, render_with_palette,
};
use easime_config::{ThemeMode, UiScale};
use ime_core::{CandidateList, CandidateNotice, Language, Os};
use ime_session::Palette;
use ime_session::indicator::language_fallback_label;
use ime_session::theme::{kdeglobals_path_for, parse_kdeglobals};
use rustix::fs::{MemfdFlags, ftruncate, memfd_create};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Write;
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;
use wayland_client::backend::ObjectId;
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_shm::{self, WlShm};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Proxy, QueueHandle};

use crate::protocol::client::zwp_input_panel_surface_v1::ZwpInputPanelSurfaceV1;
use crate::protocol::client::zwp_input_panel_v1::ZwpInputPanelV1;

const LANGUAGES: [Language; 5] = [
    Language::English,
    Language::Korean,
    Language::Japanese,
    Language::ChineseSimplified,
    Language::ChineseTraditional,
];

pub struct SystemTheme {
    path: Option<PathBuf>,
    stamp: Option<(SystemTime, u64)>,
    palette: Palette,
}

impl SystemTheme {
    pub fn new() -> Self {
        let xdg = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let mut theme = Self {
            path: kdeglobals_path_for(Os::Linux, xdg.as_deref(), home.as_deref()),
            stamp: None,
            palette: Palette::dark(),
        };
        let _ = theme.current();
        theme
    }

    pub fn current(&mut self) -> Palette {
        let Some(path) = &self.path else {
            return self.palette;
        };
        let Ok(meta) = std::fs::metadata(path) else {
            self.stamp = None;
            self.palette = Palette::dark();
            return self.palette;
        };
        let stamp = meta.modified().ok().map(|modified| (modified, meta.len()));
        if stamp.is_none() || stamp != self.stamp {
            if let Ok(contents) = std::fs::read_to_string(path) {
                self.palette = parse_kdeglobals(&contents).unwrap_or_else(Palette::dark);
            } else {
                self.palette = Palette::dark();
            }
            self.stamp = stamp;
        }
        self.palette
    }
}

impl Default for SystemTheme {
    fn default() -> Self {
        Self::new()
    }
}

fn fonts() -> &'static Fonts {
    static FONTS: OnceLock<Fonts> = OnceLock::new();
    FONTS.get_or_init(Fonts::load_system)
}

type IndicatorCache = Mutex<HashMap<(Language, i32, u32, Palette), Bitmap>>;

fn indicator_bitmaps() -> &'static IndicatorCache {
    static BITMAPS: OnceLock<IndicatorCache> = OnceLock::new();
    BITMAPS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn indicator_logical_size(scale: UiScale) -> u32 {
    (BOX_SIZE as f32 * scale.factor()).round().max(16.0) as u32
}

fn indicator_bitmap(
    language: Language,
    buffer_scale: i32,
    logical_size: u32,
    palette: &Palette,
) -> Bitmap {
    let scale = buffer_scale.max(1);
    let key = (language, scale, logical_size, *palette);
    if let Some(cached) = indicator_bitmaps().lock().unwrap().get(&key).cloned() {
        return cached;
    }
    let glyph = glyph_for(language);
    let size = logical_size * scale as u32;
    let bitmap = if let Some(font) = fonts().font_for(glyph) {
        render_with_palette(glyph, Some(&font), size, palette)
    } else if let Some(latin) = fonts().font_for('A') {
        let fallback = language_fallback_label(language);
        static LOGGED: OnceLock<Mutex<HashSet<Language>>> = OnceLock::new();
        let logged = LOGGED.get_or_init(|| Mutex::new(HashSet::new()));
        if logged.lock().unwrap().insert(language) {
            crate::log!("no font has {glyph:?}; showing fallback label {fallback:?}");
        }
        render_label_with_palette(fallback, &latin, size, palette)
    } else {
        static LOGGED: OnceLock<Mutex<HashSet<Language>>> = OnceLock::new();
        let logged = LOGGED.get_or_init(|| Mutex::new(HashSet::new()));
        if logged.lock().unwrap().insert(language) {
            crate::log!("no font has {glyph:?} or Latin fallback; its indicator box will be empty");
        }
        render_with_palette(glyph, None::<&ab_glyph::FontVec>, size, palette)
    };
    indicator_bitmaps()
        .lock()
        .unwrap()
        .insert(key, bitmap.clone());
    bitmap
}

/// Put `bitmap` into a new `wl_shm` pool and make a buffer from it.
fn make_buffer(
    shm: &WlShm,
    bitmap: &Bitmap,
    qh: &QueueHandle<App>,
) -> Result<WlBuffer, std::io::Error> {
    let fd = memfd_create("easime-indicator", MemfdFlags::CLOEXEC)?;
    let len = bitmap.data.len();
    ftruncate(&fd, len as u64)?;
    let mut file = File::from(fd);
    file.write_all(&bitmap.data)?;
    let pool = shm.create_pool(file.as_fd(), len as i32, qh, ());
    let buffer = pool.create_buffer(
        0,
        bitmap.width as i32,
        bitmap.height as i32,
        bitmap.stride as i32,
        wl_shm::Format::Argb8888,
        qh,
        (),
    );
    // The buffer keeps the memory alive after the pool object is gone.
    pool.destroy();
    Ok(buffer)
}

#[derive(Clone)]
enum PanelContent {
    None,
    Indicator(Language),
    Candidates {
        list: CandidateList,
        reading: String,
        language: Language,
        notice: Option<CandidateNotice>,
    },
    Notice {
        reading: String,
        notice: CandidateNotice,
        language: Language,
    },
    Clipboard {
        items: Vec<String>,
        selected: usize,
        query: String,
        composing: String,
        paused: bool,
        strings: ime_session::ClipboardStrings,
        language: Language,
    },
}

struct PanelSurface {
    surface: WlSurface,
    // Kept so the role object lives as long as the surface.
    _role: ZwpInputPanelSurfaceV1,
}

/// The indicator box. Create it only if the compositor offers all of
/// `wl_compositor`, `wl_shm` and `zwp_input_panel_v1`.
pub struct Panel {
    compositor: WlCompositor,
    shm: WlShm,
    input_panel: ZwpInputPanelV1,
    qh: QueueHandle<App>,
    surface: Option<PanelSurface>,
    buffers: HashMap<(Language, i32), WlBuffer>,
    mapped: bool,
    shown: PanelContent,
    preferred_scale: Option<i32>,
    output_scales: HashMap<ObjectId, i32>,
    entered_outputs: Vec<ObjectId>,
    painter: crate::candidate::Painter,
    candidate_buffer: Option<WlBuffer>,
    theme: SystemTheme,
    theme_mode: ThemeMode,
    indicator_scale: UiScale,
    candidate_scale: UiScale,
    buffer_palette: Palette,
    buffer_indicator_size: u32,
}

impl Panel {
    pub fn new(
        compositor: WlCompositor,
        shm: WlShm,
        input_panel: ZwpInputPanelV1,
        qh: QueueHandle<App>,
    ) -> Self {
        let theme = SystemTheme::new();
        let buffer_palette = theme.palette;
        let indicator_scale = UiScale::default();
        Self {
            compositor,
            shm,
            input_panel,
            qh,
            surface: None,
            buffers: HashMap::new(),
            mapped: false,
            shown: PanelContent::None,
            preferred_scale: None,
            output_scales: HashMap::new(),
            entered_outputs: Vec::new(),
            painter: crate::candidate::Painter::new(),
            candidate_buffer: None,
            theme,
            theme_mode: ThemeMode::default(),
            indicator_scale,
            candidate_scale: UiScale::default(),
            buffer_palette,
            buffer_indicator_size: indicator_logical_size(indicator_scale),
        }
    }

    /// Update theme override and UI size presets from `[appearance]`.
    pub fn set_appearance(
        &mut self,
        theme_mode: ThemeMode,
        indicator_scale: UiScale,
        candidate_scale: UiScale,
    ) {
        let changed = self.theme_mode != theme_mode
            || self.indicator_scale != indicator_scale
            || self.candidate_scale != candidate_scale;
        self.theme_mode = theme_mode;
        self.indicator_scale = indicator_scale;
        self.candidate_scale = candidate_scale;
        if changed && self.mapped {
            self.redraw_shown();
        }
    }

    fn resolved_palette(&mut self) -> Palette {
        let system = self.theme.current();
        Palette::resolve(self.theme_mode, system)
    }

    /// Render the boxes now (scans fonts the first time) instead of at the
    /// first flash.
    pub fn prepare(&mut self) {
        let _ = fonts();
        let scale = self.effective_scale();
        let palette = self.resolved_palette();
        let logical_size = indicator_logical_size(self.indicator_scale);
        for language in LANGUAGES {
            let _ = indicator_bitmap(language, scale, logical_size, &palette);
        }
    }

    /// Effective integer buffer scale (1 when the compositor surface version
    /// predates `set_buffer_scale` v3).
    fn effective_scale(&self) -> i32 {
        let surface_version = self
            .surface
            .as_ref()
            .map_or_else(|| self.compositor.version(), |s| s.surface.version());
        if surface_version < 3 {
            return 1;
        }
        self.preferred_scale
            .or_else(|| {
                self.entered_outputs
                    .iter()
                    .filter_map(|id| self.output_scales.get(id).copied())
                    .max()
            })
            .unwrap_or(1)
            .max(1)
    }

    pub fn set_preferred_scale(&mut self, factor: i32) {
        let before = self.effective_scale();
        self.preferred_scale = Some(factor.max(1));
        self.rescale_if_mapped(before);
    }

    pub fn set_output_scale(&mut self, id: ObjectId, factor: i32) {
        let before = self.effective_scale();
        self.output_scales.insert(id, factor.max(1));
        self.rescale_if_mapped(before);
    }

    pub fn on_enter_output(&mut self, id: ObjectId) {
        let before = self.effective_scale();
        if !self.entered_outputs.contains(&id) {
            self.entered_outputs.push(id);
        }
        self.rescale_if_mapped(before);
    }

    pub fn on_leave_output(&mut self, id: &ObjectId) {
        let before = self.effective_scale();
        self.entered_outputs.retain(|o| o != id);
        self.rescale_if_mapped(before);
    }

    pub fn remove_output(&mut self, id: &ObjectId) {
        let before = self.effective_scale();
        self.output_scales.remove(id);
        self.entered_outputs.retain(|o| o != id);
        self.rescale_if_mapped(before);
    }

    fn rescale_if_mapped(&mut self, before: i32) {
        if !self.mapped || self.effective_scale() == before {
            return;
        }
        self.redraw_shown();
    }

    fn redraw_shown(&mut self) {
        match self.shown.clone() {
            PanelContent::None => {}
            PanelContent::Indicator(language) => self.show(language),
            PanelContent::Candidates {
                list,
                reading,
                language,
                notice,
            } => {
                let _ = self.show_candidates(&list, &reading, language, notice);
            }
            PanelContent::Notice {
                reading,
                notice,
                language,
            } => {
                let _ = self.show_notice(&reading, notice, language);
            }
            PanelContent::Clipboard {
                items,
                selected,
                query,
                composing,
                paused,
                strings,
                language,
            } => {
                let _ = self.show_clipboard(
                    &items, selected, &query, &composing, paused, &strings, language,
                );
            }
        }
    }

    /// Create the surface with its role, once.
    fn ensure_surface(&mut self) -> &PanelSurface {
        self.surface.get_or_insert_with(|| {
            let qh = &self.qh;
            let surface = self.compositor.create_surface(qh, ());
            let role = self.input_panel.get_input_panel_surface(&surface, qh, ());
            // Placed below the text cursor; see the module comment.
            role.set_overlay_panel();
            // Clicks must go to the application below, not to the box.
            let empty = self.compositor.create_region(qh, ());
            surface.set_input_region(Some(&empty));
            empty.destroy();
            PanelSurface {
                surface,
                _role: role,
            }
        })
    }

    /// Show the box for `language` (replacing whatever is shown).
    pub fn show(&mut self, language: Language) {
        let scale = self.effective_scale();
        let palette = self.resolved_palette();
        let logical_size = indicator_logical_size(self.indicator_scale);
        if palette != self.buffer_palette || logical_size != self.buffer_indicator_size {
            for (_, buffer) in self.buffers.drain() {
                buffer.destroy();
            }
            self.buffer_palette = palette;
            self.buffer_indicator_size = logical_size;
        }
        let bitmap = indicator_bitmap(language, scale, logical_size, &palette);
        if !self.buffers.contains_key(&(language, scale)) {
            match make_buffer(&self.shm, &bitmap, &self.qh) {
                Ok(buffer) => {
                    self.buffers.insert((language, scale), buffer);
                }
                Err(e) => {
                    crate::log!("indicator buffer failed: {e}");
                    return;
                }
            }
        }
        let buffer = self.buffers[&(language, scale)].clone();
        let surface = &self.ensure_surface().surface;
        surface.attach(Some(&buffer), 0, 0);
        if surface.version() >= 3 {
            surface.set_buffer_scale(scale);
        }
        if surface.version() >= 4 {
            surface.damage_buffer(0, 0, bitmap.width as i32, bitmap.height as i32);
        } else {
            surface.damage(
                0,
                0,
                bitmap.width as i32 / scale,
                bitmap.height as i32 / scale,
            );
        }
        surface.commit();
        self.mapped = true;
        self.shown = PanelContent::Indicator(language);
    }

    /// Whether a candidate list can be displayed with readable text.
    pub fn can_show_candidates(&self) -> bool {
        self.painter.available()
    }

    /// Show `list` with the text being converted in its header. `language`
    /// chooses the fonts: the same Han character is drawn differently in
    /// Japanese and Korean.
    pub fn show_candidates(
        &mut self,
        list: &CandidateList,
        reading: &str,
        language: Language,
        notice: Option<CandidateNotice>,
    ) -> bool {
        let scale = self.effective_scale();
        let palette = self.resolved_palette();
        let tags = easime_config::system_language_tags();
        let notice_text = notice.map(|n| ime_session::candidate::notice_text(n, &tags));
        let Some(bitmap) = self.painter.render_with_options(
            list,
            reading,
            language,
            scale as u32,
            self.candidate_scale.factor(),
            &palette,
            notice_text,
        ) else {
            return false;
        };
        if !self.commit_dynamic_buffer(&bitmap, scale) {
            return false;
        }
        self.shown = PanelContent::Candidates {
            list: list.clone(),
            reading: reading.to_owned(),
            language,
            notice,
        };
        true
    }

    /// Show a standalone one-time hint box (e.g. when no Hanja candidates exist).
    pub fn show_notice(
        &mut self,
        reading: &str,
        notice: CandidateNotice,
        language: Language,
    ) -> bool {
        let scale = self.effective_scale();
        let palette = self.resolved_palette();
        let tags = easime_config::system_language_tags();
        let text = ime_session::candidate::notice_text(notice, &tags);
        let Some(bitmap) = self.painter.render_notice_scaled_with_palette(
            reading,
            text,
            language,
            scale as u32,
            &palette,
        ) else {
            return false;
        };
        if !self.commit_dynamic_buffer(&bitmap, scale) {
            return false;
        }
        self.shown = PanelContent::Notice {
            reading: reading.to_owned(),
            notice,
            language,
        };
        true
    }

    /// Show the in-memory clipboard history popup inside the shared overlay.
    #[allow(clippy::too_many_arguments)]
    pub fn show_clipboard(
        &mut self,
        items: &[String],
        selected: usize,
        query: &str,
        composing: &str,
        paused: bool,
        strings: &ime_session::ClipboardStrings,
        language: Language,
    ) -> bool {
        let scale = self.effective_scale();
        let palette = self.resolved_palette();
        let Some(bitmap) = self.painter.render_clipboard_with_palette(
            items,
            selected,
            query,
            composing,
            paused,
            strings,
            language,
            scale as u32,
            &palette,
        ) else {
            return false;
        };
        if !self.commit_dynamic_buffer(&bitmap, scale) {
            return false;
        }
        self.shown = PanelContent::Clipboard {
            items: items.to_vec(),
            selected,
            query: query.to_owned(),
            composing: composing.to_owned(),
            paused,
            strings: *strings,
            language,
        };
        true
    }

    fn commit_dynamic_buffer(&mut self, bitmap: &Bitmap, scale: i32) -> bool {
        let buffer = match make_buffer(&self.shm, bitmap, &self.qh) {
            Ok(buffer) => buffer,
            Err(error) => {
                crate::log!("candidate buffer failed: {error}");
                return false;
            }
        };
        let surface = &self.ensure_surface().surface;
        surface.attach(Some(&buffer), 0, 0);
        if surface.version() >= 3 {
            surface.set_buffer_scale(scale);
        }
        if surface.version() >= 4 {
            surface.damage_buffer(0, 0, bitmap.width as i32, bitmap.height as i32);
        } else {
            surface.damage(
                0,
                0,
                bitmap.width as i32 / scale,
                bitmap.height as i32 / scale,
            );
        }
        surface.commit();
        if let Some(previous) = self.candidate_buffer.replace(buffer) {
            previous.destroy();
        }
        self.mapped = true;
        true
    }

    /// Unmap the shared overlay without destroying its role.
    pub fn hide(&mut self) {
        self.shown = PanelContent::None;
        if !self.mapped {
            return;
        }
        self.mapped = false;
        if let Some(panel) = &self.surface {
            panel.surface.attach(None, 0, 0);
            panel.surface.commit();
        }
    }
}
