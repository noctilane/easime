//! The settings data model.

use ime_core::{Language, SwitchMode};
use serde::{Deserialize, Serialize};

/// Which key switches between English and the current language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToggleKey {
    /// The dedicated Hangul key.
    Hangul,
    /// Right Alt, when tapped on its own.
    RightAlt,
    /// Either of the two.
    #[default]
    Both,
}

impl ToggleKey {
    pub fn uses_hangul_key(self) -> bool {
        matches!(self, ToggleKey::Hangul | ToggleKey::Both)
    }

    pub fn uses_right_alt(self) -> bool {
        matches!(self, ToggleKey::RightAlt | ToggleKey::Both)
    }
}

/// What Backspace removes while a Hangul syllable is being composed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackspaceUnit {
    /// One jamo at a time: 한 → 하 → ㅎ.
    #[default]
    Jamo,
    /// The whole syllable.
    Syllable,
}

/// Display language of the settings application, independent of input languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiLanguage {
    /// Follow the OS locale.
    #[default]
    System,
    Ko,
    En,
    Ja,
    ZhHant,
    ZhHans,
}

impl UiLanguage {
    pub fn is_default(&self) -> bool {
        matches!(self, Self::System)
    }

    /// BCP-47 tag matching the settings translation tables, or `None` for OS locale.
    pub fn tag(self) -> Option<&'static str> {
        match self {
            Self::System => None,
            Self::Ko => Some("ko"),
            Self::En => Some("en"),
            Self::Ja => Some("ja"),
            Self::ZhHant => Some("zh-Hant"),
            Self::ZhHans => Some("zh-Hans"),
        }
    }
}

/// Which language is active when easime starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InitialLanguage {
    /// Start in the first enabled language (or English if none are enabled).
    #[default]
    FirstEnabled,
    /// Always start in English (plain pass-through), remembering the first enabled language.
    English,
}

impl InitialLanguage {
    pub fn is_default(&self) -> bool {
        matches!(self, Self::FirstEnabled)
    }
}

/// Default kana mode when typing Japanese romaji.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JapaneseKanaMode {
    #[default]
    Hiragana,
    Katakana,
}

impl JapaneseKanaMode {
    pub fn is_default(&self) -> bool {
        matches!(self, Self::Hiragana)
    }
}

/// Punctuation style for Japanese input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JapanesePunctuationStyle {
    /// Full-width Japanese punctuation: `、。？！「」`.
    #[default]
    Japanese,
    /// Half-width ASCII punctuation: `,.?![]`.
    Ascii,
}

impl JapanesePunctuationStyle {
    pub fn is_default(&self) -> bool {
        matches!(self, Self::Japanese)
    }
}

/// Color theme for easime's floating surfaces (mode box and candidate window).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    /// Follow the OS light/dark and high-contrast preference.
    #[default]
    System,
    Light,
    Dark,
    HighContrast,
}

impl ThemeMode {
    pub fn is_default(&self) -> bool {
        matches!(self, Self::System)
    }
}

/// Relative size preset for easime's floating surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiScale {
    Small,
    #[default]
    Normal,
    Large,
}

impl UiScale {
    pub fn is_default(&self) -> bool {
        matches!(self, Self::Normal)
    }

    /// Multiplier applied to base layout dimensions and font sizes.
    pub fn factor(self) -> f32 {
        match self {
            Self::Small => 0.85,
            Self::Normal => 1.0,
            Self::Large => 1.25,
        }
    }
}

/// General application and diagnostics settings.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// Display language of the settings app (`system` follows OS locale).
    #[serde(skip_serializing_if = "UiLanguage::is_default")]
    pub ui_language: UiLanguage,
    /// Record per-key events to the diagnostic log for troubleshooting.
    #[serde(skip_serializing_if = "is_false")]
    pub debug_key_log: bool,
}

impl General {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
}

/// Which languages the toggle key cycles through, after English.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Languages {
    /// The languages the user chose, in switching order. `None` while the user
    /// has not chosen: the languages that match the system language are used
    /// then (see [`Languages::resolved`]). `Some(vec![])` is a choice too:
    /// English only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<Vec<Language>>,
    /// What the plain switch key does with three or more languages on:
    /// go between English and the language last typed in (the default), or
    /// walk the cycle. Shift with the switch key always goes to the next
    /// language of the cycle.
    #[serde(skip_serializing_if = "SwitchMode::is_default")]
    pub switch: SwitchMode,
    /// Which language is selected when easime starts.
    #[serde(skip_serializing_if = "InitialLanguage::is_default")]
    pub initial: InitialLanguage,
    /// Share the active input language across applications (Windows; Linux
    /// Wayland always uses one shared daemon state).
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub share_mode: bool,
}

impl Default for Languages {
    fn default() -> Self {
        Self {
            enabled: None,
            switch: SwitchMode::default(),
            initial: InitialLanguage::default(),
            share_mode: true,
        }
    }
}

impl Languages {
    /// The languages to cycle through: the user's choice, or else the
    /// `system` languages (what [`crate::system_languages`] returns).
    pub fn resolved(&self, system: &[Language]) -> Vec<Language> {
        match &self.enabled {
            Some(chosen) => chosen.clone(),
            None => system.to_vec(),
        }
    }

    /// True while the user has not chosen and the system language decides.
    pub fn follows_system(&self) -> bool {
        self.enabled.is_none()
    }
}

fn is_true(value: &bool) -> bool {
    *value
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shortcuts {
    pub toggle_key: ToggleKey,
    /// Treat tapping Right Ctrl alone (without pressing another key) as Hanja.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub right_ctrl_hanja: bool,
    /// Also switch languages with Shift+Space.
    #[serde(skip_serializing_if = "is_false")]
    pub shift_space_toggle: bool,
    /// Also switch languages with Ctrl+Space.
    #[serde(skip_serializing_if = "is_false")]
    pub ctrl_space_toggle: bool,
    /// Also switch languages with Caps Lock.
    #[serde(skip_serializing_if = "is_false")]
    pub caps_lock_toggle: bool,
    /// Also trigger Hanja conversion with F9.
    #[serde(skip_serializing_if = "is_false")]
    pub f9_hanja: bool,
}

impl Default for Shortcuts {
    fn default() -> Self {
        Self {
            toggle_key: ToggleKey::default(),
            right_ctrl_hanja: true,
            shift_space_toggle: false,
            ctrl_space_toggle: false,
            caps_lock_toggle: false,
            f9_hanja: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Korean {
    pub backspace: BackspaceUnit,
    /// Pressing Hanja on a standalone consonant (`ㄱ`–`ㅎ`) opens special symbol candidates.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub consonant_symbols: bool,
}

impl Default for Korean {
    fn default() -> Self {
        Self {
            backspace: BackspaceUnit::default(),
            consonant_symbols: true,
        }
    }
}

/// Punctuation style for Chinese input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChinesePunctuationStyle {
    /// Full-width Chinese punctuation: `，。？！、“”`.
    #[default]
    Chinese,
    /// Half-width ASCII punctuation.
    Ascii,
}

impl ChinesePunctuationStyle {
    fn is_default(&self) -> bool {
        matches!(self, Self::Chinese)
    }
}

/// Chinese input settings, for simplified and traditional alike.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chinese {
    /// Offer what the user last chose for the same pinyin first.
    pub learning: bool,
    /// Punctuation style (`chinese` or `ascii`).
    #[serde(skip_serializing_if = "ChinesePunctuationStyle::is_default")]
    pub punctuation_style: ChinesePunctuationStyle,
}

impl Default for Chinese {
    fn default() -> Self {
        Self {
            learning: true,
            punctuation_style: ChinesePunctuationStyle::default(),
        }
    }
}

/// Japanese input settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Japanese {
    /// Promote the last chosen candidate for a reading to the first slot.
    pub learning: bool,
    /// Default kana output mode when typing romaji.
    #[serde(skip_serializing_if = "JapaneseKanaMode::is_default")]
    pub kana_mode: JapaneseKanaMode,
    /// Punctuation style (`japanese` `、。？！「」` or `ascii` `,.?![]`).
    #[serde(skip_serializing_if = "JapanesePunctuationStyle::is_default")]
    pub punctuation_style: JapanesePunctuationStyle,
    /// Commit sentence punctuation (`、`, `。`, etc.) immediately.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub commit_punctuation: bool,
    /// Allow F6 (hiragana), F7 (katakana), and F10 (half-width ASCII) quick conversion.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub quick_conversion_keys: bool,
}

impl Default for Japanese {
    fn default() -> Self {
        Self {
            learning: true,
            kana_mode: JapaneseKanaMode::default(),
            punctuation_style: JapanesePunctuationStyle::default(),
            commit_punctuation: true,
            quick_conversion_keys: true,
        }
    }
}

pub const MIN_CANDIDATE_PAGE_SIZE: u8 = 5;
pub const MAX_CANDIDATE_PAGE_SIZE: u8 = 9;
pub const DEFAULT_CANDIDATE_PAGE_SIZE: u8 = 9;

fn default_candidate_page_size() -> u8 {
    DEFAULT_CANDIDATE_PAGE_SIZE
}

fn is_default_candidate_page_size(value: &u8) -> bool {
    *value == DEFAULT_CANDIDATE_PAGE_SIZE
}

/// How easime looks on screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    /// Show a small box with the language glyph next to the text cursor when
    /// the user switches language. Focusing a text field does not show it.
    pub indicator_box: bool,
    /// How long the box stays visible, in milliseconds.
    pub indicator_ms: u32,
    /// Color theme for easime's floating surfaces.
    #[serde(skip_serializing_if = "ThemeMode::is_default")]
    pub theme: ThemeMode,
    /// Number of candidates displayed per page (`5..=9`, default `9`).
    #[serde(
        default = "default_candidate_page_size",
        skip_serializing_if = "is_default_candidate_page_size"
    )]
    pub candidate_page_size: u8,
    /// Relative size of the candidate window.
    #[serde(skip_serializing_if = "UiScale::is_default")]
    pub candidate_scale: UiScale,
    /// Relative size of the cursor-adjacent mode box.
    #[serde(skip_serializing_if = "UiScale::is_default")]
    pub indicator_size: UiScale,
    /// Dismiss the mode box as soon as the user types a character.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub hide_indicator_on_type: bool,
}

impl Appearance {
    /// Candidate page size clamped to the valid `5..=9` range.
    pub fn clamped_page_size(&self) -> usize {
        usize::from(
            self.candidate_page_size
                .clamp(MIN_CANDIDATE_PAGE_SIZE, MAX_CANDIDATE_PAGE_SIZE),
        )
    }
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            indicator_box: true,
            indicator_ms: 1000,
            theme: ThemeMode::default(),
            candidate_page_size: DEFAULT_CANDIDATE_PAGE_SIZE,
            candidate_scale: UiScale::default(),
            indicator_size: UiScale::default(),
            hide_indicator_on_type: true,
        }
    }
}

pub const MIN_CLIPBOARD_ITEMS: u16 = 10;
pub const MAX_CLIPBOARD_ITEMS: u16 = 200;
pub const DEFAULT_CLIPBOARD_ITEMS: u16 = 50;

fn default_clipboard_items() -> u16 {
    DEFAULT_CLIPBOARD_ITEMS
}

fn is_default_clipboard_items(value: &u16) -> bool {
    *value == DEFAULT_CLIPBOARD_ITEMS
}

/// In-memory clipboard history settings (Linux/Wayland today).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clipboard {
    /// Keep recent plain-text copies in memory for the clipboard popup.
    #[serde(skip_serializing_if = "is_false")]
    pub enabled: bool,
    /// Maximum number of plain-text entries kept in memory (`10..=200`).
    #[serde(
        default = "default_clipboard_items",
        skip_serializing_if = "is_default_clipboard_items"
    )]
    pub max_items: u16,
    /// Skip copies tagged with password-manager hint MIME types.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub exclude_password_hints: bool,
}

impl Clipboard {
    /// Maximum clipboard items clamped to the valid `10..=200` range.
    pub fn clamped_max_items(&self) -> usize {
        usize::from(
            self.max_items
                .clamp(MIN_CLIPBOARD_ITEMS, MAX_CLIPBOARD_ITEMS),
        )
    }
}

impl Default for Clipboard {
    fn default() -> Self {
        Self {
            enabled: false,
            max_items: DEFAULT_CLIPBOARD_ITEMS,
            exclude_password_hints: true,
        }
    }
}

/// All settings.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    #[serde(skip_serializing_if = "General::is_default")]
    pub general: General,
    pub languages: Languages,
    pub shortcuts: Shortcuts,
    pub korean: Korean,
    pub japanese: Japanese,
    pub chinese: Chinese,
    pub appearance: Appearance,
    pub clipboard: Clipboard,
}

impl Config {
    /// Parse a TOML document. Missing fields take their defaults.
    pub fn from_toml(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }

    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).expect("config always serializes")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_documented_decisions() {
        let c = Config::default();
        assert_eq!(c.general.ui_language, UiLanguage::System);
        assert!(!c.general.debug_key_log);
        assert_eq!(c.languages.initial, InitialLanguage::FirstEnabled);
        assert!(c.languages.share_mode);
        assert_eq!(c.shortcuts.toggle_key, ToggleKey::Both);
        assert!(c.shortcuts.right_ctrl_hanja);
        assert!(!c.shortcuts.shift_space_toggle);
        assert!(!c.shortcuts.ctrl_space_toggle);
        assert!(!c.shortcuts.caps_lock_toggle);
        assert!(!c.shortcuts.f9_hanja);
        assert_eq!(c.korean.backspace, BackspaceUnit::Jamo);
        assert!(c.korean.consonant_symbols);
        assert!(c.japanese.learning);
        assert_eq!(c.japanese.kana_mode, JapaneseKanaMode::Hiragana);
        assert_eq!(
            c.japanese.punctuation_style,
            JapanesePunctuationStyle::Japanese
        );
        assert!(c.japanese.commit_punctuation);
        assert!(c.japanese.quick_conversion_keys);
        assert_eq!(c.chinese, Chinese::default());
        assert!(c.chinese.learning);
        assert!(c.appearance.indicator_box);
        assert_eq!(c.appearance.indicator_ms, 1000);
        assert_eq!(c.appearance.theme, ThemeMode::System);
        assert_eq!(c.appearance.candidate_page_size, 9);
        assert_eq!(c.appearance.candidate_scale, UiScale::Normal);
        assert_eq!(c.appearance.indicator_size, UiScale::Normal);
        assert!(c.appearance.hide_indicator_on_type);
        assert!(!c.clipboard.enabled);
        assert_eq!(c.clipboard.max_items, 50);
        assert!(c.clipboard.exclude_password_hints);
    }

    #[test]
    fn appearance_can_be_set_and_keeps_other_defaults() {
        let c = Config::from_toml("[appearance]\nindicator_box = false\n").unwrap();
        assert!(!c.appearance.indicator_box);
        assert_eq!(c.appearance.indicator_ms, 1000);
        let c = Config::from_toml("[appearance]\nindicator_ms = 250\n").unwrap();
        assert!(c.appearance.indicator_box);
        assert_eq!(c.appearance.indicator_ms, 250);
    }

    #[test]
    fn negative_indicator_time_is_an_error() {
        assert!(Config::from_toml("[appearance]\nindicator_ms = -5\n").is_err());
    }

    #[test]
    fn languages_follow_the_system_until_chosen() {
        let c = Config::default();
        assert!(c.languages.follows_system());
        assert_eq!(c.languages.resolved(&[]), vec![]);
        assert_eq!(
            c.languages.resolved(&[Language::Korean]),
            vec![Language::Korean]
        );
        // Neither an empty file nor a file without the key is a choice.
        assert!(Config::from_toml("").unwrap().languages.follows_system());
        let c = Config::from_toml("[languages]\n").unwrap();
        assert!(c.languages.follows_system());
        let c = Config::from_toml("[korean]\nbackspace = \"syllable\"\n").unwrap();
        assert!(c.languages.follows_system());
    }

    #[test]
    fn a_chosen_list_wins_over_the_system_even_when_empty() {
        let c = Config::from_toml("[languages]\nenabled = [\"japanese\"]\n").unwrap();
        assert!(!c.languages.follows_system());
        assert_eq!(
            c.languages.resolved(&[Language::Korean]),
            vec![Language::Japanese]
        );
        let none = Config::from_toml("[languages]\nenabled = []\n").unwrap();
        assert!(!none.languages.follows_system());
        assert_eq!(none.languages.resolved(&[Language::Korean]), vec![]);
    }

    #[test]
    fn the_default_file_does_not_make_a_choice() {
        let text = Config::default().to_toml();
        assert!(!text.contains("enabled"));
        assert!(!text.contains("[general]"));
        assert!(!text.contains("theme"));
        assert!(!text.contains("shift_space_toggle"));
    }

    #[test]
    fn languages_are_read_in_order() {
        let c = Config::from_toml("[languages]\nenabled = [\"japanese\", \"korean\"]\n").unwrap();
        assert_eq!(
            c.languages.enabled,
            Some(vec![Language::Japanese, Language::Korean])
        );
    }

    #[test]
    fn the_chinese_scripts_are_separate_languages() {
        let c = Config::from_toml(
            "[languages]\nenabled = [\"chinese_traditional\", \"chinese_simplified\"]\n",
        )
        .unwrap();
        assert_eq!(
            c.languages.enabled,
            Some(vec![
                Language::ChineseTraditional,
                Language::ChineseSimplified
            ])
        );
        assert!(Config::from_toml("[languages]\nenabled = [\"chinese\"]\n").is_err());
    }

    #[test]
    fn unknown_language_is_an_error() {
        assert!(Config::from_toml("[languages]\nenabled = [\"klingon\"]\n").is_err());
    }

    #[test]
    fn empty_file_gives_defaults() {
        assert_eq!(Config::from_toml("").unwrap(), Config::default());
    }

    #[test]
    fn partial_file_keeps_other_defaults() {
        let c = Config::from_toml("[korean]\nbackspace = \"syllable\"\n").unwrap();
        assert_eq!(c.korean.backspace, BackspaceUnit::Syllable);
        assert!(c.korean.consonant_symbols);
        assert_eq!(c.shortcuts.toggle_key, ToggleKey::Both);
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let text = "future_option = 1\n[shortcuts]\ntoggle_key = \"right_alt\"\nnew = true\n";
        let c = Config::from_toml(text).unwrap();
        assert_eq!(c.shortcuts.toggle_key, ToggleKey::RightAlt);
    }

    #[test]
    fn invalid_value_is_an_error() {
        assert!(Config::from_toml("[shortcuts]\ntoggle_key = \"capslock\"\n").is_err());
    }

    #[test]
    fn round_trips() {
        let c = Config {
            general: General {
                ui_language: UiLanguage::Ja,
                debug_key_log: true,
            },
            languages: Languages {
                enabled: Some(vec![Language::Korean, Language::Japanese]),
                switch: SwitchMode::Cycle,
                initial: InitialLanguage::English,
                share_mode: false,
            },
            shortcuts: Shortcuts {
                toggle_key: ToggleKey::Hangul,
                right_ctrl_hanja: false,
                shift_space_toggle: true,
                ctrl_space_toggle: true,
                caps_lock_toggle: true,
                f9_hanja: true,
            },
            korean: Korean {
                backspace: BackspaceUnit::Syllable,
                consonant_symbols: false,
            },
            chinese: Chinese {
                learning: false,
                punctuation_style: ChinesePunctuationStyle::Ascii,
            },
            japanese: Japanese {
                learning: false,
                kana_mode: JapaneseKanaMode::Katakana,
                punctuation_style: JapanesePunctuationStyle::Ascii,
                commit_punctuation: false,
                quick_conversion_keys: false,
            },
            appearance: Appearance {
                indicator_box: false,
                indicator_ms: 400,
                theme: ThemeMode::HighContrast,
                candidate_page_size: 7,
                candidate_scale: UiScale::Large,
                indicator_size: UiScale::Small,
                hide_indicator_on_type: false,
            },
            clipboard: Clipboard {
                enabled: true,
                max_items: 120,
                exclude_password_hints: false,
            },
        };
        assert_eq!(Config::from_toml(&c.to_toml()).unwrap(), c);
        assert!(!Config::default().clipboard.enabled);
    }

    #[test]
    fn clamping_helpers_bound_page_size_and_clipboard_items() {
        let mut a = Appearance {
            candidate_page_size: 1,
            ..Appearance::default()
        };
        assert_eq!(a.clamped_page_size(), 5);
        a.candidate_page_size = 99;
        assert_eq!(a.clamped_page_size(), 9);
        a.candidate_page_size = 7;
        assert_eq!(a.clamped_page_size(), 7);

        let mut c = Clipboard {
            max_items: 2,
            ..Clipboard::default()
        };
        assert_eq!(c.clamped_max_items(), 10);
        c.max_items = 500;
        assert_eq!(c.clamped_max_items(), 200);
        c.max_items = 80;
        assert_eq!(c.clamped_max_items(), 80);
    }

    #[test]
    fn ui_language_tags_and_scale_factors() {
        assert_eq!(UiLanguage::System.tag(), None);
        assert_eq!(UiLanguage::Ko.tag(), Some("ko"));
        assert_eq!(UiLanguage::En.tag(), Some("en"));
        assert_eq!(UiLanguage::Ja.tag(), Some("ja"));
        assert_eq!(UiLanguage::ZhHant.tag(), Some("zh-Hant"));
        assert_eq!(UiLanguage::ZhHans.tag(), Some("zh-Hans"));
        assert!(UiScale::Small.factor() < UiScale::Normal.factor());
        assert!(UiScale::Normal.factor() < UiScale::Large.factor());
    }

    #[test]
    fn the_switch_mode_defaults_to_the_last_language_and_is_written_only_when_chosen() {
        assert_eq!(Config::default().languages.switch, SwitchMode::ToggleLast);
        assert!(!Config::default().to_toml().contains("switch"));
        let c = Config::from_toml("[languages]\nswitch = \"cycle\"\n").unwrap();
        assert_eq!(c.languages.switch, SwitchMode::Cycle);
        assert!(c.to_toml().contains("switch = \"cycle\""));
        let c = Config::from_toml("[languages]\nswitch = \"toggle_last\"\n").unwrap();
        assert_eq!(c.languages.switch, SwitchMode::ToggleLast);
        assert!(Config::from_toml("[languages]\nswitch = \"random\"\n").is_err());
    }

    #[test]
    fn toggle_key_helpers() {
        assert!(ToggleKey::Both.uses_hangul_key() && ToggleKey::Both.uses_right_alt());
        assert!(ToggleKey::Hangul.uses_hangul_key() && !ToggleKey::Hangul.uses_right_alt());
        assert!(!ToggleKey::RightAlt.uses_hangul_key() && ToggleKey::RightAlt.uses_right_alt());
    }
}
