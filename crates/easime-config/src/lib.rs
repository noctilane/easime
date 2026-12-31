//! Settings shared by every easime frontend and the settings apps.
//!
//! The file is TOML. Every field has a default and unknown fields are
//! ignored, so older and newer versions can share one file.

mod locale;
mod model;
mod store;

pub use locale::{
    AVAILABLE_LANGUAGES, language_for_tag, languages_for_tags, system_language_tags,
    system_language_tags_in, system_languages, system_languages_in,
};
pub use model::{
    Appearance, BackspaceUnit, Chinese, ChinesePunctuationStyle, Clipboard, Config,
    DEFAULT_CANDIDATE_PAGE_SIZE, DEFAULT_CLIPBOARD_ITEMS, General, InitialLanguage, Japanese,
    JapaneseKanaMode, JapanesePunctuationStyle, Korean, Languages, MAX_CANDIDATE_PAGE_SIZE,
    MAX_CLIPBOARD_ITEMS, MIN_CANDIDATE_PAGE_SIZE, MIN_CLIPBOARD_ITEMS, Shortcuts, ThemeMode,
    ToggleKey, UiLanguage, UiScale,
};
pub use store::{
    StoreError, chinese_learning_path, config_path, config_path_for, learning_path,
    learning_path_for, log_path, log_path_for,
};
