//! What the settings apps show and what a change does to the settings
//! file. No UI toolkit in here, so all of it is tested without a display, on
//! every OS.
//!
//! The settings file is also edited by hand, so a change rewrites only the
//! keys that differ from the file: comments, key order and keys this version
//! does not know stay as they are. A file that cannot be read is never
//! overwritten by a change.

use easime_config::{
    AVAILABLE_LANGUAGES, BackspaceUnit, ChinesePunctuationStyle, Config, InitialLanguage,
    JapaneseKanaMode, JapanesePunctuationStyle, MAX_CANDIDATE_PAGE_SIZE, MAX_CLIPBOARD_ITEMS,
    MIN_CANDIDATE_PAGE_SIZE, MIN_CLIPBOARD_ITEMS, ThemeMode, ToggleKey, UiLanguage, UiScale,
};
use ime_core::{Language, SwitchMode};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use toml_edit::{DocumentMut, Item, Value};

/// The languages that can be switched on: every one with an engine.
pub const SELECTABLE: [Language; 4] = AVAILABLE_LANGUAGES;

/// The name used in the settings file.
pub fn language_code(language: Language) -> &'static str {
    match language {
        Language::English => "english",
        Language::Korean => "korean",
        Language::Japanese => "japanese",
        Language::ChineseSimplified => "chinese_simplified",
        Language::ChineseTraditional => "chinese_traditional",
    }
}

pub fn language_from_code(code: &str) -> Option<Language> {
    [
        Language::English,
        Language::Korean,
        Language::Japanese,
        Language::ChineseSimplified,
        Language::ChineseTraditional,
    ]
    .into_iter()
    .find(|&language| language_code(language) == code)
}

pub fn toggle_key_code(key: ToggleKey) -> &'static str {
    match key {
        ToggleKey::Hangul => "hangul",
        ToggleKey::RightAlt => "right_alt",
        ToggleKey::Both => "both",
    }
}

pub fn toggle_key_from_code(code: &str) -> Option<ToggleKey> {
    [ToggleKey::Hangul, ToggleKey::RightAlt, ToggleKey::Both]
        .into_iter()
        .find(|&key| toggle_key_code(key) == code)
}

/// The name used in the settings file (`[languages] switch`).
pub fn switch_mode_code(mode: SwitchMode) -> &'static str {
    match mode {
        SwitchMode::ToggleLast => "toggle_last",
        SwitchMode::Cycle => "cycle",
    }
}

pub fn switch_mode_from_code(code: &str) -> Option<SwitchMode> {
    [SwitchMode::ToggleLast, SwitchMode::Cycle]
        .into_iter()
        .find(|&mode| switch_mode_code(mode) == code)
}

pub fn backspace_code(unit: BackspaceUnit) -> &'static str {
    match unit {
        BackspaceUnit::Jamo => "jamo",
        BackspaceUnit::Syllable => "syllable",
    }
}

pub fn backspace_from_code(code: &str) -> Option<BackspaceUnit> {
    [BackspaceUnit::Jamo, BackspaceUnit::Syllable]
        .into_iter()
        .find(|&unit| backspace_code(unit) == code)
}

pub fn ui_language_code(lang: UiLanguage) -> &'static str {
    match lang {
        UiLanguage::System => "system",
        UiLanguage::Ko => "ko",
        UiLanguage::En => "en",
        UiLanguage::Ja => "ja",
        UiLanguage::ZhHant => "zh_hant",
        UiLanguage::ZhHans => "zh_hans",
    }
}

pub fn ui_language_from_code(code: &str) -> Option<UiLanguage> {
    [
        UiLanguage::System,
        UiLanguage::Ko,
        UiLanguage::En,
        UiLanguage::Ja,
        UiLanguage::ZhHant,
        UiLanguage::ZhHans,
    ]
    .into_iter()
    .find(|&lang| ui_language_code(lang) == code)
}

pub fn initial_language_code(initial: InitialLanguage) -> &'static str {
    match initial {
        InitialLanguage::FirstEnabled => "first_enabled",
        InitialLanguage::English => "english",
    }
}

pub fn initial_language_from_code(code: &str) -> Option<InitialLanguage> {
    [InitialLanguage::FirstEnabled, InitialLanguage::English]
        .into_iter()
        .find(|&initial| initial_language_code(initial) == code)
}

pub fn japanese_kana_mode_code(mode: JapaneseKanaMode) -> &'static str {
    match mode {
        JapaneseKanaMode::Hiragana => "hiragana",
        JapaneseKanaMode::Katakana => "katakana",
    }
}

pub fn japanese_kana_mode_from_code(code: &str) -> Option<JapaneseKanaMode> {
    [JapaneseKanaMode::Hiragana, JapaneseKanaMode::Katakana]
        .into_iter()
        .find(|&mode| japanese_kana_mode_code(mode) == code)
}

pub fn japanese_punctuation_code(style: JapanesePunctuationStyle) -> &'static str {
    match style {
        JapanesePunctuationStyle::Japanese => "japanese",
        JapanesePunctuationStyle::Ascii => "ascii",
    }
}

pub fn chinese_punctuation_code(style: ChinesePunctuationStyle) -> &'static str {
    match style {
        ChinesePunctuationStyle::Chinese => "chinese",
        ChinesePunctuationStyle::Ascii => "ascii",
    }
}

pub fn chinese_punctuation_from_code(code: &str) -> Option<ChinesePunctuationStyle> {
    [
        ChinesePunctuationStyle::Chinese,
        ChinesePunctuationStyle::Ascii,
    ]
    .into_iter()
    .find(|&style| chinese_punctuation_code(style) == code)
}

pub fn japanese_punctuation_from_code(code: &str) -> Option<JapanesePunctuationStyle> {
    [
        JapanesePunctuationStyle::Japanese,
        JapanesePunctuationStyle::Ascii,
    ]
    .into_iter()
    .find(|&style| japanese_punctuation_code(style) == code)
}

pub fn theme_mode_code(mode: ThemeMode) -> &'static str {
    match mode {
        ThemeMode::System => "system",
        ThemeMode::Light => "light",
        ThemeMode::Dark => "dark",
        ThemeMode::HighContrast => "high_contrast",
    }
}

pub fn theme_mode_from_code(code: &str) -> Option<ThemeMode> {
    [
        ThemeMode::System,
        ThemeMode::Light,
        ThemeMode::Dark,
        ThemeMode::HighContrast,
    ]
    .into_iter()
    .find(|&mode| theme_mode_code(mode) == code)
}

pub fn ui_scale_code(scale: UiScale) -> &'static str {
    match scale {
        UiScale::Small => "small",
        UiScale::Normal => "normal",
        UiScale::Large => "large",
    }
}

pub fn ui_scale_from_code(code: &str) -> Option<UiScale> {
    [UiScale::Small, UiScale::Normal, UiScale::Large]
        .into_iter()
        .find(|&scale| ui_scale_code(scale) == code)
}

/// Why a change or a reset did not happen. The window words the message
/// itself (so it can be translated); `detail` is the technical reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub kind: FailureKind,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    /// The settings file exists but cannot be read or understood. Nothing is
    /// written, so a hand edit is never lost.
    Unreadable,
    /// There is no home directory to keep settings in.
    NoHome,
    /// The new settings could not be written.
    WriteFailed,
    /// The request itself makes no sense (for example an unknown value).
    Invalid,
    /// Undoing the input method change was refused: another input method has
    /// been selected since, and that choice stays.
    ActivationChanged,
}

impl Failure {
    fn new(kind: FailureKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }
}

/// The settings shown in the window, kept in step with the file.
pub struct Model {
    path: Option<PathBuf>,
    config: Config,
    /// The languages that match the system language: what is switched on
    /// until the user chooses.
    system: Vec<Language>,
    /// Set when the file could not be read; changes are refused meanwhile.
    problem: Option<Failure>,
}

impl Model {
    /// Read the settings at `path`. If that fails the defaults are shown and
    /// [`Model::problem`] says why.
    pub fn open(path: Option<PathBuf>) -> Self {
        Self::open_with_system(path, easime_config::system_languages())
    }

    /// Like [`Model::open`], with the system's languages given (for tests).
    pub fn open_with_system(path: Option<PathBuf>, system: Vec<Language>) -> Self {
        let (config, problem) = match &path {
            None => (
                Config::default(),
                Some(Failure::new(FailureKind::NoHome, "no home directory")),
            ),
            Some(path) => match Config::load_from(path) {
                Ok(config) => (config, None),
                Err(e) => (
                    Config::default(),
                    Some(Failure::new(FailureKind::Unreadable, e.to_string())),
                ),
            },
        };
        Self {
            path,
            config,
            system,
            problem,
        }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Why the settings could not be loaded, if they could not.
    pub fn problem(&self) -> Option<&Failure> {
        self.problem.as_ref()
    }

    /// Read the file again, for example after it was edited by hand.
    pub fn reload(&mut self) {
        let system = std::mem::take(&mut self.system);
        *self = Self::open_with_system(self.path.take(), system);
    }

    /// The enabled languages that exist today, in switching order. What the
    /// daemon will actually cycle through after English.
    pub fn languages(&self) -> Vec<Language> {
        self.config
            .languages
            .resolved(&self.system)
            .into_iter()
            .filter(|language| SELECTABLE.contains(language))
            .collect()
    }

    /// True while the user has not chosen languages, so the system language
    /// decides which are on. The first change makes the choice explicit.
    pub fn follows_system_language(&self) -> bool {
        self.config.languages.follows_system()
    }

    pub fn set_language_enabled(
        &mut self,
        language: Language,
        enabled: bool,
    ) -> Result<(), Failure> {
        if !SELECTABLE.contains(&language) {
            return Err(Failure::new(FailureKind::Invalid, language_code(language)));
        }
        self.change_languages(|list| {
            let present = list.contains(&language);
            if enabled && !present {
                list.push(language);
            } else if !enabled && present {
                list.retain(|&l| l != language);
            }
        })
    }

    /// Move `language` one place earlier (`up`) or later in the switching
    /// order. Moving past either end does nothing.
    pub fn move_language(&mut self, language: Language, up: bool) -> Result<(), Failure> {
        self.change_languages(|list| {
            let Some(from) = list.iter().position(|&l| l == language) else {
                return;
            };
            let to = if up {
                from.checked_sub(1)
            } else {
                (from + 1 < list.len()).then_some(from + 1)
            };
            if let Some(to) = to {
                list.swap(from, to);
            }
        })
    }

    /// Edit the languages as they are now (the system's until the user has
    /// chosen). Only an edit that changes something makes the list the
    /// user's own choice and writes it to the file.
    fn change_languages(&mut self, edit: impl FnOnce(&mut Vec<Language>)) -> Result<(), Failure> {
        let current = self.config.languages.resolved(&self.system);
        let mut list = current.clone();
        edit(&mut list);
        if list == current {
            return Ok(());
        }
        self.change(|config| config.languages.enabled = Some(list))
    }

    pub fn set_ui_language(&mut self, language: UiLanguage) -> Result<(), Failure> {
        self.change(|config| config.general.ui_language = language)
    }

    pub fn set_debug_key_log(&mut self, enabled: bool) -> Result<(), Failure> {
        self.change(|config| config.general.debug_key_log = enabled)
    }

    pub fn set_initial_language(&mut self, initial: InitialLanguage) -> Result<(), Failure> {
        self.change(|config| config.languages.initial = initial)
    }

    pub fn set_share_mode(&mut self, shared: bool) -> Result<(), Failure> {
        self.change(|config| config.languages.share_mode = shared)
    }

    pub fn set_toggle_key(&mut self, key: ToggleKey) -> Result<(), Failure> {
        self.change(|config| config.shortcuts.toggle_key = key)
    }

    pub fn set_right_ctrl_hanja(&mut self, enabled: bool) -> Result<(), Failure> {
        self.change(|config| config.shortcuts.right_ctrl_hanja = enabled)
    }

    pub fn set_shift_space_toggle(&mut self, enabled: bool) -> Result<(), Failure> {
        self.change(|config| config.shortcuts.shift_space_toggle = enabled)
    }

    pub fn set_ctrl_space_toggle(&mut self, enabled: bool) -> Result<(), Failure> {
        self.change(|config| config.shortcuts.ctrl_space_toggle = enabled)
    }

    pub fn set_caps_lock_toggle(&mut self, enabled: bool) -> Result<(), Failure> {
        self.change(|config| config.shortcuts.caps_lock_toggle = enabled)
    }

    pub fn set_f9_hanja(&mut self, enabled: bool) -> Result<(), Failure> {
        self.change(|config| config.shortcuts.f9_hanja = enabled)
    }

    /// What the plain switch key does with three or more languages on.
    pub fn set_switch_mode(&mut self, mode: SwitchMode) -> Result<(), Failure> {
        self.change(|config| config.languages.switch = mode)
    }

    pub fn set_backspace(&mut self, unit: BackspaceUnit) -> Result<(), Failure> {
        self.change(|config| config.korean.backspace = unit)
    }

    pub fn set_korean_consonant_symbols(&mut self, enabled: bool) -> Result<(), Failure> {
        self.change(|config| config.korean.consonant_symbols = enabled)
    }

    pub fn set_japanese_learning(&mut self, enabled: bool) -> Result<(), Failure> {
        self.change(|config| config.japanese.learning = enabled)
    }

    pub fn set_japanese_kana_mode(&mut self, mode: JapaneseKanaMode) -> Result<(), Failure> {
        self.change(|config| config.japanese.kana_mode = mode)
    }

    pub fn set_japanese_punctuation_style(
        &mut self,
        style: JapanesePunctuationStyle,
    ) -> Result<(), Failure> {
        self.change(|config| config.japanese.punctuation_style = style)
    }

    pub fn set_japanese_commit_punctuation(&mut self, enabled: bool) -> Result<(), Failure> {
        self.change(|config| config.japanese.commit_punctuation = enabled)
    }

    pub fn set_japanese_quick_conversion_keys(&mut self, enabled: bool) -> Result<(), Failure> {
        self.change(|config| config.japanese.quick_conversion_keys = enabled)
    }

    /// Delete the local Japanese learning history file if present. Returns
    /// `Ok(true)` if a file was removed or `Ok(false)` if none existed.
    pub fn clear_japanese_learning(path: Option<&Path>) -> Result<bool, Failure> {
        remove(path.ok_or_else(no_home)?)
    }

    pub fn set_chinese_learning(&mut self, enabled: bool) -> Result<(), Failure> {
        self.change(|config| config.chinese.learning = enabled)
    }

    pub fn set_chinese_punctuation_style(
        &mut self,
        style: ChinesePunctuationStyle,
    ) -> Result<(), Failure> {
        self.change(|config| config.chinese.punctuation_style = style)
    }

    /// The same as [`Model::clear_japanese_learning`] for both Chinese
    /// scripts; `path` is the Japanese history they are next to.
    pub fn clear_chinese_learning(path: Option<&Path>) -> Result<bool, Failure> {
        let path = path.ok_or_else(no_home)?;
        let removed = [Language::ChineseSimplified, Language::ChineseTraditional]
            .map(|script| remove(&easime_config::chinese_learning_path(path, script)));
        let [simplified, traditional] = removed;
        Ok(simplified? | traditional?)
    }

    pub fn set_indicator_box(&mut self, shown: bool) -> Result<(), Failure> {
        self.change(|config| config.appearance.indicator_box = shown)
    }

    pub fn set_indicator_ms(&mut self, milliseconds: u32) -> Result<(), Failure> {
        self.change(|config| config.appearance.indicator_ms = milliseconds)
    }

    pub fn set_theme(&mut self, theme: ThemeMode) -> Result<(), Failure> {
        self.change(|config| config.appearance.theme = theme)
    }

    pub fn set_candidate_page_size(&mut self, size: u8) -> Result<(), Failure> {
        let clamped = size.clamp(MIN_CANDIDATE_PAGE_SIZE, MAX_CANDIDATE_PAGE_SIZE);
        self.change(|config| config.appearance.candidate_page_size = clamped)
    }

    pub fn set_candidate_scale(&mut self, scale: UiScale) -> Result<(), Failure> {
        self.change(|config| config.appearance.candidate_scale = scale)
    }

    pub fn set_indicator_size(&mut self, size: UiScale) -> Result<(), Failure> {
        self.change(|config| config.appearance.indicator_size = size)
    }

    pub fn set_hide_indicator_on_type(&mut self, hide: bool) -> Result<(), Failure> {
        self.change(|config| config.appearance.hide_indicator_on_type = hide)
    }

    pub fn set_clipboard_enabled(&mut self, enabled: bool) -> Result<(), Failure> {
        self.change(|config| config.clipboard.enabled = enabled)
    }

    pub fn set_clipboard_max_items(&mut self, max_items: u16) -> Result<(), Failure> {
        let clamped = max_items.clamp(MIN_CLIPBOARD_ITEMS, MAX_CLIPBOARD_ITEMS);
        self.change(|config| config.clipboard.max_items = clamped)
    }

    pub fn set_clipboard_exclude_password_hints(&mut self, exclude: bool) -> Result<(), Failure> {
        self.change(|config| config.clipboard.exclude_password_hints = exclude)
    }

    /// Suggested default path for exporting or importing a TOML settings backup.
    pub fn default_backup_path(&self) -> Option<PathBuf> {
        self.path
            .as_ref()
            .map(|path| path.with_file_name("easime-backup.toml"))
    }

    /// Export the current settings to `dest`. If a valid settings file exists
    /// on disk, its comments and formatting are preserved; otherwise the active
    /// settings are serialized. Refuses to export when the current file is
    /// unreadable.
    pub fn export_to(&self, dest: &Path) -> Result<(), Failure> {
        if dest.as_os_str().is_empty() {
            return Err(Failure::new(FailureKind::Invalid, "empty backup path"));
        }
        if let Some(problem) = &self.problem {
            return Err(problem.clone());
        }
        let text = match self.path.as_deref() {
            Some(path) if path.exists() => fs::read_to_string(path)
                .map_err(|e| Failure::new(FailureKind::Unreadable, e.to_string()))?,
            _ => self.config.to_toml(),
        };
        Config::from_toml(&text)
            .map_err(|e| Failure::new(FailureKind::Unreadable, e.to_string()))?;
        write_atomic(dest, &text)
    }

    /// Validate `src` as a TOML settings file and replace the active settings
    /// file with it, keeping the previous file next to it as `.bak` if one
    /// existed. An invalid file leaves the active settings untouched.
    pub fn import_from(&mut self, src: &Path) -> Result<Option<PathBuf>, Failure> {
        if src.as_os_str().is_empty() {
            return Err(Failure::new(FailureKind::Invalid, "empty backup path"));
        }
        let path = self
            .path
            .clone()
            .ok_or_else(|| Failure::new(FailureKind::NoHome, "no home directory"))?;
        let text = fs::read_to_string(src)
            .map_err(|e| Failure::new(FailureKind::Unreadable, e.to_string()))?;
        let imported = Config::from_toml(&text)
            .map_err(|e| Failure::new(FailureKind::Unreadable, e.to_string()))?;
        let backup = backup_existing(&path)?;
        write_atomic(&path, &text)?;
        self.config = imported;
        self.problem = None;
        Ok(backup)
    }

    /// Replace the settings with the defaults. The old file is kept next to it
    /// with `.bak` added; its path is returned. This is the way out of a file
    /// that cannot be read.
    pub fn reset_to_defaults(&mut self) -> Result<Option<PathBuf>, Failure> {
        let path = self
            .path
            .clone()
            .ok_or_else(|| Failure::new(FailureKind::NoHome, "no home directory"))?;
        let backup = backup_existing(&path)?;
        write_atomic(&path, &Config::default().to_toml())?;
        self.config = Config::default();
        self.problem = None;
        Ok(backup)
    }

    /// Apply `edit` to a copy of the settings and save it. The shown settings
    /// only change if saving worked.
    fn change(&mut self, edit: impl FnOnce(&mut Config)) -> Result<(), Failure> {
        let mut next = self.config.clone();
        edit(&mut next);
        if next == self.config {
            return Ok(());
        }
        if let Some(problem) = &self.problem {
            return Err(problem.clone());
        }
        let path = self
            .path
            .as_deref()
            .ok_or_else(|| Failure::new(FailureKind::NoHome, "no home directory"))?;
        save_changes(path, &next)?;
        self.config = next;
        Ok(())
    }
}

fn backup_existing(path: &Path) -> Result<Option<PathBuf>, Failure> {
    if !path.exists() {
        return Ok(None);
    }
    let mut name = path.as_os_str().to_owned();
    name.push(".bak");
    let backup = PathBuf::from(name);
    fs::copy(path, &backup).map_err(|e| Failure::new(FailureKind::WriteFailed, e.to_string()))?;
    Ok(Some(backup))
}

/// Bring the file in line with `next`, touching only the keys that differ
/// from what the file says now.
fn save_changes(path: &Path, next: &Config) -> Result<(), Failure> {
    let unreadable =
        |e: &dyn std::fmt::Display| Failure::new(FailureKind::Unreadable, e.to_string());
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(unreadable(&e)),
    };
    let on_disk = Config::from_toml(&text).map_err(|e| unreadable(&e))?;
    let mut doc: DocumentMut = text.parse().map_err(|e| unreadable(&e))?;

    if on_disk.general.ui_language != next.general.ui_language {
        let code = ui_language_code(next.general.ui_language);
        set(&mut doc, "general", "ui_language", Value::from(code));
    }
    if on_disk.general.debug_key_log != next.general.debug_key_log {
        set(
            &mut doc,
            "general",
            "debug_key_log",
            Value::from(next.general.debug_key_log),
        );
    }

    // A language list is only written once the user has chosen one; until then
    // the key stays absent and the system language decides.
    if on_disk.languages.enabled != next.languages.enabled
        && let Some(chosen) = &next.languages.enabled
    {
        let mut codes = toml_edit::Array::new();
        for &language in chosen {
            codes.push(language_code(language));
        }
        set(&mut doc, "languages", "enabled", Value::Array(codes));
    }
    if on_disk.languages.switch != next.languages.switch {
        let code = switch_mode_code(next.languages.switch);
        set(&mut doc, "languages", "switch", Value::from(code));
    }
    if on_disk.languages.initial != next.languages.initial {
        let code = initial_language_code(next.languages.initial);
        set(&mut doc, "languages", "initial", Value::from(code));
    }
    if on_disk.languages.share_mode != next.languages.share_mode {
        set(
            &mut doc,
            "languages",
            "share_mode",
            Value::from(next.languages.share_mode),
        );
    }

    if on_disk.shortcuts.toggle_key != next.shortcuts.toggle_key {
        let code = toggle_key_code(next.shortcuts.toggle_key);
        set(&mut doc, "shortcuts", "toggle_key", Value::from(code));
    }
    if on_disk.shortcuts.right_ctrl_hanja != next.shortcuts.right_ctrl_hanja {
        set(
            &mut doc,
            "shortcuts",
            "right_ctrl_hanja",
            Value::from(next.shortcuts.right_ctrl_hanja),
        );
    }
    if on_disk.shortcuts.shift_space_toggle != next.shortcuts.shift_space_toggle {
        set(
            &mut doc,
            "shortcuts",
            "shift_space_toggle",
            Value::from(next.shortcuts.shift_space_toggle),
        );
    }
    if on_disk.shortcuts.ctrl_space_toggle != next.shortcuts.ctrl_space_toggle {
        set(
            &mut doc,
            "shortcuts",
            "ctrl_space_toggle",
            Value::from(next.shortcuts.ctrl_space_toggle),
        );
    }
    if on_disk.shortcuts.caps_lock_toggle != next.shortcuts.caps_lock_toggle {
        set(
            &mut doc,
            "shortcuts",
            "caps_lock_toggle",
            Value::from(next.shortcuts.caps_lock_toggle),
        );
    }
    if on_disk.shortcuts.f9_hanja != next.shortcuts.f9_hanja {
        set(
            &mut doc,
            "shortcuts",
            "f9_hanja",
            Value::from(next.shortcuts.f9_hanja),
        );
    }

    if on_disk.korean.backspace != next.korean.backspace {
        let code = backspace_code(next.korean.backspace);
        set(&mut doc, "korean", "backspace", Value::from(code));
    }
    if on_disk.korean.consonant_symbols != next.korean.consonant_symbols {
        set(
            &mut doc,
            "korean",
            "consonant_symbols",
            Value::from(next.korean.consonant_symbols),
        );
    }

    if on_disk.japanese.learning != next.japanese.learning {
        set(
            &mut doc,
            "japanese",
            "learning",
            Value::from(next.japanese.learning),
        );
    }
    if on_disk.japanese.kana_mode != next.japanese.kana_mode {
        let code = japanese_kana_mode_code(next.japanese.kana_mode);
        set(&mut doc, "japanese", "kana_mode", Value::from(code));
    }
    if on_disk.japanese.punctuation_style != next.japanese.punctuation_style {
        let code = japanese_punctuation_code(next.japanese.punctuation_style);
        set(&mut doc, "japanese", "punctuation_style", Value::from(code));
    }
    if on_disk.japanese.commit_punctuation != next.japanese.commit_punctuation {
        set(
            &mut doc,
            "japanese",
            "commit_punctuation",
            Value::from(next.japanese.commit_punctuation),
        );
    }
    if on_disk.japanese.quick_conversion_keys != next.japanese.quick_conversion_keys {
        set(
            &mut doc,
            "japanese",
            "quick_conversion_keys",
            Value::from(next.japanese.quick_conversion_keys),
        );
    }

    if on_disk.chinese.learning != next.chinese.learning {
        let on = next.chinese.learning;
        set(&mut doc, "chinese", "learning", Value::from(on));
    }
    if on_disk.chinese.punctuation_style != next.chinese.punctuation_style {
        let code = chinese_punctuation_code(next.chinese.punctuation_style);
        set(&mut doc, "chinese", "punctuation_style", Value::from(code));
    }

    if on_disk.appearance.indicator_box != next.appearance.indicator_box {
        let shown = next.appearance.indicator_box;
        set(&mut doc, "appearance", "indicator_box", Value::from(shown));
    }
    if on_disk.appearance.indicator_ms != next.appearance.indicator_ms {
        let ms = i64::from(next.appearance.indicator_ms);
        set(&mut doc, "appearance", "indicator_ms", Value::from(ms));
    }
    if on_disk.appearance.theme != next.appearance.theme {
        let code = theme_mode_code(next.appearance.theme);
        set(&mut doc, "appearance", "theme", Value::from(code));
    }
    if on_disk.appearance.candidate_page_size != next.appearance.candidate_page_size {
        let size = i64::from(next.appearance.candidate_page_size);
        set(
            &mut doc,
            "appearance",
            "candidate_page_size",
            Value::from(size),
        );
    }
    if on_disk.appearance.candidate_scale != next.appearance.candidate_scale {
        let code = ui_scale_code(next.appearance.candidate_scale);
        set(&mut doc, "appearance", "candidate_scale", Value::from(code));
    }
    if on_disk.appearance.indicator_size != next.appearance.indicator_size {
        let code = ui_scale_code(next.appearance.indicator_size);
        set(&mut doc, "appearance", "indicator_size", Value::from(code));
    }
    if on_disk.appearance.hide_indicator_on_type != next.appearance.hide_indicator_on_type {
        set(
            &mut doc,
            "appearance",
            "hide_indicator_on_type",
            Value::from(next.appearance.hide_indicator_on_type),
        );
    }

    if on_disk.clipboard.enabled != next.clipboard.enabled {
        set(
            &mut doc,
            "clipboard",
            "enabled",
            Value::from(next.clipboard.enabled),
        );
    }
    if on_disk.clipboard.max_items != next.clipboard.max_items {
        set(
            &mut doc,
            "clipboard",
            "max_items",
            Value::from(i64::from(next.clipboard.max_items)),
        );
    }
    if on_disk.clipboard.exclude_password_hints != next.clipboard.exclude_password_hints {
        set(
            &mut doc,
            "clipboard",
            "exclude_password_hints",
            Value::from(next.clipboard.exclude_password_hints),
        );
    }
    write_atomic(path, &doc.to_string())
}

/// Set `table.key` in place. An existing key keeps its position and the
/// comments around it (including one after the value).
fn set(doc: &mut DocumentMut, table: &str, key: &str, mut value: Value) {
    let entry = doc.entry(table).or_insert_with(toml_edit::table);
    let Some(table) = entry.as_table_like_mut() else {
        return;
    };
    match table.get_mut(key) {
        Some(item) => {
            if let Some(old) = item.as_value() {
                *value.decor_mut() = old.decor().clone();
            }
            *item = Item::Value(value);
        }
        None => {
            table.insert(key, Item::Value(value));
        }
    }
}

/// Write the whole file at once: a reader (the daemon watches the file) never
/// sees a half-written one. A symbolic link is followed so dotfiles managers
/// keep their link, and existing permissions are kept.
fn write_atomic(path: &Path, text: &str) -> Result<(), Failure> {
    let write = || -> io::Result<()> {
        let target = match fs::symlink_metadata(path) {
            Ok(meta) if meta.file_type().is_symlink() => fs::canonicalize(path)?,
            _ => path.to_path_buf(),
        };
        if let Some(dir) = target.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut tmp = target.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        fs::write(&tmp, text)?;
        if let Ok(meta) = fs::metadata(&target) {
            let _ = fs::set_permissions(&tmp, meta.permissions());
        }
        fs::rename(&tmp, &target)
    };
    write().map_err(|e| Failure::new(FailureKind::WriteFailed, e.to_string()))
}

fn no_home() -> Failure {
    Failure::new(FailureKind::NoHome, "no home directory")
}

/// Delete a file; whether there was one.
fn remove(path: &Path) -> Result<bool, Failure> {
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(Failure::new(FailureKind::WriteFailed, e.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "easime-settings-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn file(&self) -> PathBuf {
            self.0.join("easime").join("config.toml")
        }

        fn write(&self, text: &str) {
            let path = self.file();
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        fn read(&self) -> String {
            fs::read_to_string(self.file()).unwrap()
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    /// The system language the tests pretend to run under: Korean.
    const SYSTEM: [Language; 1] = [Language::Korean];

    fn open(dir: &TempDir) -> Model {
        Model::open_with_system(Some(dir.file()), SYSTEM.to_vec())
    }

    fn open_on_system(dir: &TempDir, system: &[Language]) -> Model {
        Model::open_with_system(Some(dir.file()), system.to_vec())
    }

    #[test]
    fn a_missing_file_shows_the_defaults_without_a_problem() {
        let dir = TempDir::new();
        let model = open(&dir);
        assert_eq!(model.config(), &Config::default());
        assert!(model.problem().is_none());
        assert!(!dir.file().exists(), "opening writes nothing");
    }

    #[test]
    fn no_home_directory_is_reported_and_nothing_can_be_saved() {
        let mut model = Model::open_with_system(None, SYSTEM.to_vec());
        assert_eq!(model.problem().unwrap().kind, FailureKind::NoHome);
        let err = model.set_indicator_box(false).unwrap_err();
        assert_eq!(err.kind, FailureKind::NoHome);
        assert!(model.config().appearance.indicator_box, "shown value kept");
    }

    #[test]
    fn a_change_creates_the_file_with_only_that_key() {
        let dir = TempDir::new();
        let mut model = open(&dir);
        model.set_backspace(BackspaceUnit::Syllable).unwrap();
        assert_eq!(dir.read(), "[korean]\nbackspace = \"syllable\"\n");
        assert_eq!(
            open(&dir).config().korean.backspace,
            BackspaceUnit::Syllable
        );
    }

    #[test]
    fn setting_what_is_already_set_writes_nothing() {
        let dir = TempDir::new();
        let mut model = open(&dir);
        model.set_toggle_key(ToggleKey::Both).unwrap();
        model.set_language_enabled(Language::Korean, true).unwrap();
        assert!(!dir.file().exists());
    }

    #[test]
    fn comments_order_and_unknown_keys_survive_a_change() {
        let dir = TempDir::new();
        let original = "\
# my settings
future_option = 7

[shortcuts]
# only the hangul key, I use right alt for something else
toggle_key = \"hangul\" # since 2026

[appearance]
indicator_box = true
extra = \"keep me\"
";
        dir.write(original);
        let mut model = open(&dir);
        model.set_indicator_ms(250).unwrap();
        model.set_toggle_key(ToggleKey::RightAlt).unwrap();
        let text = dir.read();
        assert!(text.contains("# my settings\nfuture_option = 7\n"));
        assert!(text.contains("# only the hangul key, I use right alt for something else\n"));
        assert!(
            text.contains("toggle_key = \"right_alt\" # since 2026\n"),
            "{text}"
        );
        assert!(text.contains("indicator_box = true\nextra = \"keep me\"\n"));
        assert!(text.contains("indicator_ms = 250"));
        let reread = open(&dir);
        assert_eq!(reread.config().appearance.indicator_ms, 250);
        assert_eq!(reread.config().shortcuts.toggle_key, ToggleKey::RightAlt);
    }

    #[test]
    fn the_switch_mode_is_written_under_languages_and_nothing_else_moves() {
        let dir = TempDir::new();
        dir.write("[languages]\n# my order\nenabled = [\"korean\", \"japanese\"] # two\n");
        let mut model = open(&dir);
        assert_eq!(model.config().languages.switch, SwitchMode::ToggleLast);
        model.set_switch_mode(SwitchMode::Cycle).unwrap();
        let text = dir.read();
        assert!(
            text.contains("enabled = [\"korean\", \"japanese\"] # two\n"),
            "the language list is left as written: {text}"
        );
        assert!(text.contains("# my order\n"), "{text}");
        assert!(text.contains("switch = \"cycle\""), "{text}");
        assert_eq!(open(&dir).config().languages.switch, SwitchMode::Cycle);
        // Back to the default: written as chosen, so the file says so.
        let mut model = open(&dir);
        model.set_switch_mode(SwitchMode::ToggleLast).unwrap();
        assert!(dir.read().contains("switch = \"toggle_last\""));
    }

    #[test]
    fn the_switch_mode_codes_round_trip() {
        for mode in [SwitchMode::ToggleLast, SwitchMode::Cycle] {
            assert_eq!(switch_mode_from_code(switch_mode_code(mode)), Some(mode));
        }
        assert_eq!(switch_mode_from_code("random"), None);
    }

    #[test]
    fn only_the_changed_keys_are_written() {
        let dir = TempDir::new();
        dir.write("[appearance]\nindicator_ms = 400\n");
        let mut model = open(&dir);
        model.set_indicator_box(false).unwrap();
        assert_eq!(
            dir.read(),
            "[appearance]\nindicator_ms = 400\nindicator_box = false\n"
        );
    }

    #[test]
    fn languages_can_be_switched_on_off_and_reordered() {
        let dir = TempDir::new();
        let mut model = open(&dir);
        assert_eq!(model.languages(), [Language::Korean]);

        model
            .set_language_enabled(Language::Japanese, true)
            .unwrap();
        assert_eq!(model.languages(), [Language::Korean, Language::Japanese]);
        assert!(dir.read().contains("enabled = [\"korean\", \"japanese\"]"));

        model.move_language(Language::Japanese, true).unwrap();
        assert_eq!(model.languages(), [Language::Japanese, Language::Korean]);
        // Past either end nothing happens.
        model.move_language(Language::Japanese, true).unwrap();
        model.move_language(Language::Korean, false).unwrap();
        assert_eq!(model.languages(), [Language::Japanese, Language::Korean]);

        model.set_language_enabled(Language::Korean, false).unwrap();
        assert_eq!(model.languages(), [Language::Japanese]);
        assert_eq!(open(&dir).languages(), [Language::Japanese]);
    }

    #[test]
    fn a_japanese_only_setup_works_without_korean() {
        let dir = TempDir::new();
        let mut model = open(&dir);
        model
            .set_language_enabled(Language::Japanese, true)
            .unwrap();
        model.set_language_enabled(Language::Korean, false).unwrap();
        assert_eq!(dir.read(), "[languages]\nenabled = [\"japanese\"]\n");
        assert_eq!(
            open(&dir).config().languages.enabled,
            Some(vec![Language::Japanese])
        );
    }

    #[test]
    fn every_language_can_be_switched_off() {
        let dir = TempDir::new();
        let mut model = open(&dir);
        model.set_language_enabled(Language::Korean, false).unwrap();
        assert!(model.languages().is_empty());
        assert_eq!(dir.read(), "[languages]\nenabled = []\n");
        // Choosing nothing is a choice: the system language no longer decides.
        let reread = open(&dir);
        assert!(reread.languages().is_empty());
        assert!(!reread.follows_system_language());
    }

    #[test]
    fn languages_follow_the_system_until_the_user_chooses() {
        let dir = TempDir::new();
        let model = open_on_system(&dir, &[Language::Japanese]);
        assert_eq!(model.languages(), [Language::Japanese]);
        assert!(model.follows_system_language());

        // A system with no East Asian language starts with every language off.
        let model = open_on_system(&dir, &[]);
        assert!(model.languages().is_empty());
        assert!(model.follows_system_language());

        // The first real change keeps what was shown and makes it a choice.
        let mut model = open_on_system(&dir, &[Language::Japanese]);
        model.set_language_enabled(Language::Korean, true).unwrap();
        assert_eq!(model.languages(), [Language::Japanese, Language::Korean]);
        assert!(!model.follows_system_language());
        assert_eq!(
            dir.read(),
            "[languages]\nenabled = [\"japanese\", \"korean\"]\n"
        );
        // The file now wins over any system language.
        let reread = open_on_system(&dir, &[Language::Korean]);
        assert_eq!(reread.languages(), [Language::Japanese, Language::Korean]);
    }

    #[test]
    fn a_change_that_changes_nothing_does_not_make_a_choice() {
        let dir = TempDir::new();
        let mut model = open_on_system(&dir, &[Language::Korean]);
        // Korean is already on, and moving the only language goes nowhere.
        model.set_language_enabled(Language::Korean, true).unwrap();
        model.move_language(Language::Korean, true).unwrap();
        model.move_language(Language::Korean, false).unwrap();
        model
            .set_language_enabled(Language::Japanese, false)
            .unwrap();
        assert!(model.follows_system_language());
        assert!(!dir.file().exists());
    }

    #[test]
    fn other_changes_leave_the_language_choice_to_the_system() {
        let dir = TempDir::new();
        let mut model = open(&dir);
        model.set_backspace(BackspaceUnit::Syllable).unwrap();
        assert_eq!(dir.read(), "[korean]\nbackspace = \"syllable\"\n");
        assert!(open(&dir).follows_system_language());
    }

    #[test]
    fn english_is_not_listed_or_offered() {
        let dir = TempDir::new();
        dir.write("[languages]\nenabled = [\"chinese_simplified\", \"japanese\", \"english\"]\n");
        let mut model = open(&dir);
        assert_eq!(
            model.languages(),
            [Language::ChineseSimplified, Language::Japanese]
        );
        let err = model
            .set_language_enabled(Language::English, true)
            .unwrap_err();
        assert_eq!(err.kind, FailureKind::Invalid);
        // Hand-written entries stay in the file when something else changes.
        model.set_language_enabled(Language::Korean, true).unwrap();
        assert!(dir.read().contains("\"english\""));
    }

    #[test]
    fn an_unreadable_file_is_reported_and_never_overwritten() {
        let dir = TempDir::new();
        let broken = "[shortcuts\ntoggle_key = \"hangul\"\n# precious notes\n";
        dir.write(broken);
        let mut model = open(&dir);
        assert_eq!(model.problem().unwrap().kind, FailureKind::Unreadable);
        assert_eq!(model.config(), &Config::default());
        assert_eq!(model.languages(), [Language::Korean], "the system's");

        let err = model.set_indicator_box(false).unwrap_err();
        assert_eq!(err.kind, FailureKind::Unreadable);
        assert_eq!(dir.read(), broken, "the file is untouched");
        assert!(model.config().appearance.indicator_box);
    }

    #[test]
    fn a_wrong_value_in_the_file_counts_as_unreadable() {
        let dir = TempDir::new();
        dir.write("[shortcuts]\ntoggle_key = \"capslock\"\n");
        assert_eq!(open(&dir).problem().unwrap().kind, FailureKind::Unreadable);
    }

    #[test]
    fn fixing_the_file_by_hand_and_reloading_clears_the_problem() {
        let dir = TempDir::new();
        dir.write("[shortcuts\n");
        let mut model = open(&dir);
        assert!(model.problem().is_some());
        dir.write("[shortcuts]\ntoggle_key = \"hangul\"\n");
        model.reload();
        assert!(model.problem().is_none());
        assert_eq!(model.config().shortcuts.toggle_key, ToggleKey::Hangul);
        model.set_indicator_ms(300).unwrap();
        assert!(dir.read().contains("indicator_ms = 300"));
    }

    #[test]
    fn resetting_keeps_a_backup_and_clears_a_problem() {
        let dir = TempDir::new();
        let broken = "[shortcuts\n# notes\n";
        dir.write(broken);
        let mut model = open(&dir);
        let backup = model.reset_to_defaults().unwrap().expect("a backup");
        assert_eq!(fs::read_to_string(backup).unwrap(), broken);
        assert!(model.problem().is_none());
        assert_eq!(open(&dir).config(), &Config::default());
        model.set_indicator_box(false).unwrap();
    }

    #[test]
    fn resetting_without_a_file_makes_no_backup() {
        let dir = TempDir::new();
        let mut model = open(&dir);
        assert_eq!(model.reset_to_defaults().unwrap(), None);
        assert_eq!(open(&dir).config(), &Config::default());
    }

    #[test]
    fn a_failed_write_leaves_the_shown_settings_alone() {
        let dir = TempDir::new();
        // A directory where the file should be: reading and writing both fail.
        fs::create_dir_all(dir.file()).unwrap();
        let mut model = open(&dir);
        assert!(model.set_indicator_box(false).is_err());
        assert!(model.config().appearance.indicator_box);
    }

    #[test]
    fn codes_round_trip() {
        for language in SELECTABLE {
            assert_eq!(language_from_code(language_code(language)), Some(language));
        }
        for key in [ToggleKey::Hangul, ToggleKey::RightAlt, ToggleKey::Both] {
            assert_eq!(toggle_key_from_code(toggle_key_code(key)), Some(key));
        }
        for unit in [BackspaceUnit::Jamo, BackspaceUnit::Syllable] {
            assert_eq!(backspace_from_code(backspace_code(unit)), Some(unit));
        }
        assert_eq!(language_from_code("klingon"), None);
        assert_eq!(toggle_key_from_code("capslock"), None);
        assert_eq!(backspace_from_code("word"), None);
    }

    #[test]
    fn chinese_settings_save_and_both_histories_are_cleared() {
        let dir = TempDir::new();
        let mut model = open(&dir);
        model.set_chinese_learning(false).unwrap();
        model
            .set_chinese_punctuation_style(ChinesePunctuationStyle::Ascii)
            .unwrap();
        assert_eq!(
            dir.read(),
            "[chinese]\nlearning = false\npunctuation_style = \"ascii\"\n"
        );
        let reread = open(&dir).config().chinese.clone();
        assert!(!reread.learning);
        assert_eq!(reread.punctuation_style, ChinesePunctuationStyle::Ascii);
        for style in [
            ChinesePunctuationStyle::Chinese,
            ChinesePunctuationStyle::Ascii,
        ] {
            assert_eq!(
                chinese_punctuation_from_code(chinese_punctuation_code(style)),
                Some(style)
            );
        }

        let japanese = dir.file().with_file_name("japanese-learning.tsv");
        fs::write(&japanese, "kept").unwrap();
        assert!(!Model::clear_chinese_learning(Some(&japanese)).unwrap());
        let histories = [Language::ChineseSimplified, Language::ChineseTraditional]
            .map(|script| easime_config::chinese_learning_path(&japanese, script));
        for history in &histories {
            fs::write(history, "x").unwrap();
        }
        assert!(Model::clear_chinese_learning(Some(&japanese)).unwrap());
        assert!(histories.iter().all(|history| !history.exists()));
        assert!(japanese.exists(), "the Japanese one is not touched");
        assert!(Model::clear_chinese_learning(None).is_err());
    }

    #[test]
    fn japanese_learning_saves_and_clears_history_file() {
        let dir = TempDir::new();
        let mut model = open(&dir);
        assert!(model.config().japanese.learning);
        model.set_japanese_learning(false).unwrap();
        assert!(!model.config().japanese.learning);
        let text = fs::read_to_string(dir.file()).unwrap();
        assert!(text.contains("learning = false"), "{text}");
        assert!(!open(&dir).config().japanese.learning);

        let history = dir.file().with_file_name("japanese-learning.tsv");
        assert!(!Model::clear_japanese_learning(Some(&history)).unwrap());
        fs::write(&history, "はし\t箸\n").unwrap();
        assert!(Model::clear_japanese_learning(Some(&history)).unwrap());
        assert!(!history.exists());
        assert!(Model::clear_japanese_learning(None).is_err());
    }

    #[test]
    fn clipboard_enabled_defaults_off_and_saves() {
        let dir = TempDir::new();
        let mut model = open(&dir);
        assert!(!model.config().clipboard.enabled);
        model.set_clipboard_enabled(true).unwrap();
        assert!(model.config().clipboard.enabled);
        let text = fs::read_to_string(dir.file()).unwrap();
        assert!(text.contains("[clipboard]"), "{text}");
        assert!(text.contains("enabled = true"), "{text}");
        assert!(open(&dir).config().clipboard.enabled);
    }

    #[test]
    fn right_ctrl_hanja_defaults_on_and_saves() {
        let dir = TempDir::new();
        let mut model = open(&dir);
        assert!(model.config().shortcuts.right_ctrl_hanja);
        model.set_right_ctrl_hanja(false).unwrap();
        assert!(!model.config().shortcuts.right_ctrl_hanja);
        let text = fs::read_to_string(dir.file()).unwrap();
        assert!(text.contains("[shortcuts]"), "{text}");
        assert!(text.contains("right_ctrl_hanja = false"), "{text}");
        assert!(!open(&dir).config().shortcuts.right_ctrl_hanja);
    }

    #[test]
    fn new_enum_codes_round_trip() {
        for lang in [
            UiLanguage::System,
            UiLanguage::Ko,
            UiLanguage::En,
            UiLanguage::Ja,
            UiLanguage::ZhHant,
            UiLanguage::ZhHans,
        ] {
            assert_eq!(ui_language_from_code(ui_language_code(lang)), Some(lang));
        }
        for init in [InitialLanguage::FirstEnabled, InitialLanguage::English] {
            assert_eq!(
                initial_language_from_code(initial_language_code(init)),
                Some(init)
            );
        }
        for mode in [JapaneseKanaMode::Hiragana, JapaneseKanaMode::Katakana] {
            assert_eq!(
                japanese_kana_mode_from_code(japanese_kana_mode_code(mode)),
                Some(mode)
            );
        }
        for style in [
            JapanesePunctuationStyle::Japanese,
            JapanesePunctuationStyle::Ascii,
        ] {
            assert_eq!(
                japanese_punctuation_from_code(japanese_punctuation_code(style)),
                Some(style)
            );
        }
        for theme in [
            ThemeMode::System,
            ThemeMode::Light,
            ThemeMode::Dark,
            ThemeMode::HighContrast,
        ] {
            assert_eq!(theme_mode_from_code(theme_mode_code(theme)), Some(theme));
        }
        for scale in [UiScale::Small, UiScale::Normal, UiScale::Large] {
            assert_eq!(ui_scale_from_code(ui_scale_code(scale)), Some(scale));
        }
        assert_eq!(ui_language_from_code("fr"), None);
        assert_eq!(theme_mode_from_code("neon"), None);
        assert_eq!(ui_scale_from_code("huge"), None);
    }

    #[test]
    fn all_new_customization_setters_save_and_reload() {
        let dir = TempDir::new();
        let mut model = open(&dir);

        model.set_ui_language(UiLanguage::En).unwrap();
        model.set_debug_key_log(true).unwrap();
        model
            .set_initial_language(InitialLanguage::English)
            .unwrap();
        model.set_share_mode(false).unwrap();
        model.set_shift_space_toggle(true).unwrap();
        model.set_ctrl_space_toggle(true).unwrap();
        model.set_caps_lock_toggle(true).unwrap();
        model.set_f9_hanja(true).unwrap();
        model.set_korean_consonant_symbols(false).unwrap();
        model
            .set_japanese_kana_mode(JapaneseKanaMode::Katakana)
            .unwrap();
        model
            .set_japanese_punctuation_style(JapanesePunctuationStyle::Ascii)
            .unwrap();
        model.set_japanese_commit_punctuation(false).unwrap();
        model.set_japanese_quick_conversion_keys(false).unwrap();
        model.set_theme(ThemeMode::Dark).unwrap();
        model.set_candidate_page_size(2).unwrap(); // clamped to 5
        model.set_candidate_scale(UiScale::Large).unwrap();
        model.set_indicator_size(UiScale::Small).unwrap();
        model.set_hide_indicator_on_type(false).unwrap();
        model.set_clipboard_max_items(999).unwrap(); // clamped to 200
        model.set_clipboard_exclude_password_hints(false).unwrap();

        let reloaded = open(&dir);
        let c = reloaded.config();
        assert_eq!(c.general.ui_language, UiLanguage::En);
        assert!(c.general.debug_key_log);
        assert_eq!(c.languages.initial, InitialLanguage::English);
        assert!(!c.languages.share_mode);
        assert!(c.shortcuts.shift_space_toggle);
        assert!(c.shortcuts.ctrl_space_toggle);
        assert!(c.shortcuts.caps_lock_toggle);
        assert!(c.shortcuts.f9_hanja);
        assert!(!c.korean.consonant_symbols);
        assert_eq!(c.japanese.kana_mode, JapaneseKanaMode::Katakana);
        assert_eq!(
            c.japanese.punctuation_style,
            JapanesePunctuationStyle::Ascii
        );
        assert!(!c.japanese.commit_punctuation);
        assert!(!c.japanese.quick_conversion_keys);
        assert_eq!(c.appearance.theme, ThemeMode::Dark);
        assert_eq!(c.appearance.candidate_page_size, 5);
        assert_eq!(c.appearance.candidate_scale, UiScale::Large);
        assert_eq!(c.appearance.indicator_size, UiScale::Small);
        assert!(!c.appearance.hide_indicator_on_type);
        assert_eq!(c.clipboard.max_items, 200);
        assert!(!c.clipboard.exclude_password_hints);
    }

    #[test]
    fn export_and_import_preserve_comments_backup_and_reject_invalid_toml() {
        let dir = TempDir::new();
        let original = "# custom note\n[appearance]\ntheme = \"dark\"\n";
        dir.write(original);
        let mut model = open(&dir);
        let backup_dest = model.default_backup_path().unwrap();
        assert_eq!(
            backup_dest.file_name().and_then(|n| n.to_str()),
            Some("easime-backup.toml")
        );

        model.export_to(&backup_dest).unwrap();
        assert_eq!(fs::read_to_string(&backup_dest).unwrap(), original);

        // Change active config so importing proves restoration.
        model.set_theme(ThemeMode::Light).unwrap();
        assert_eq!(model.config().appearance.theme, ThemeMode::Light);

        // Invalid import must fail without modifying active config.
        let bad = dir.file().with_file_name("broken.toml");
        fs::write(&bad, "[appearance\ntheme = \"dark\"\n").unwrap();
        let err = model.import_from(&bad).unwrap_err();
        assert_eq!(err.kind, FailureKind::Unreadable);
        assert_eq!(model.config().appearance.theme, ThemeMode::Light);
        assert!(dir.read().contains("theme = \"light\""));

        // Valid import restores settings and saves the prior config as `.bak`.
        let prev_bak = model.import_from(&backup_dest).unwrap().expect("backup");
        assert!(
            fs::read_to_string(prev_bak)
                .unwrap()
                .contains("theme = \"light\"")
        );
        assert_eq!(model.config().appearance.theme, ThemeMode::Dark);
        assert_eq!(dir.read(), original);
        assert!(model.problem().is_none());
    }
}
