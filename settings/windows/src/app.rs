//! The window: a navigation pane with the pages of the KDE window (General,
//! Languages, Shortcuts, Korean, Japanese, Chinese, Appearance) in WinUI 3, the way Windows' own
//! Settings app looks. Every change is saved at once through the shared model
//! (`easime-settings-model`), which rewrites only the keys that change and
//! never overwrites a file it cannot read. The text service reads the file
//! again on its own (`ConfigReloader`), so nothing has to restart.
//!
//! There is no page for switching easime on: the installer does that, and
//! uninstalling undoes it (docs/decisions.md, the row on installing and
//! switching on).

use crate::install;
use crate::tr::{self, Words};
use easime_config::{
    BackspaceUnit, ChinesePunctuationStyle, Config, InitialLanguage, JapaneseKanaMode,
    JapanesePunctuationStyle, ThemeMode, ToggleKey, UiLanguage, UiScale,
};
use easime_settings_model::dictionary::{self, DictionaryState};
use easime_settings_model::model::{Failure, FailureKind, Model, SELECTABLE};
use frontend_tsf::{keyboard, registration};
use ime_core::Language;
use ime_core::SwitchMode;
use std::path::PathBuf;
use windows_reactor::*;

pub fn run() {
    if let Err(error) = App::run_component::<Settings>(()) {
        eprintln!("easime settings: {error}");
        std::process::exit(1);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    General,
    Languages,
    Shortcuts,
    Korean,
    Japanese,
    /// Both scripts: they share their settings.
    Chinese,
    Appearance,
}

impl Page {
    const ALL: [Page; 7] = [
        Page::General,
        Page::Languages,
        Page::Shortcuts,
        Page::Korean,
        Page::Japanese,
        Page::Chinese,
        Page::Appearance,
    ];

    fn index(self) -> usize {
        match self {
            Page::General => 0,
            Page::Languages => 1,
            Page::Shortcuts => 2,
            Page::Korean => 3,
            Page::Japanese => 4,
            Page::Chinese => 5,
            Page::Appearance => 6,
        }
    }

    fn tag(self) -> &'static str {
        match self {
            Page::General => "general",
            Page::Languages => "languages",
            Page::Shortcuts => "shortcuts",
            Page::Korean => "korean",
            Page::Japanese => "japanese",
            Page::Chinese => "chinese",
            Page::Appearance => "appearance",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Page::General => "일반",
            Page::Languages => "언어",
            Page::Shortcuts => "단축키",
            Page::Korean => "한국어",
            Page::Japanese => "日本語",
            Page::Chinese => "中文",
            Page::Appearance => "모양",
        }
    }

    fn from_tag(tag: &str) -> Option<Page> {
        Page::ALL.into_iter().find(|page| page.tag() == tag)
    }
}

/// Display language choices on the General page.
const UI_LANGUAGES: [(UiLanguage, &str); 6] = [
    (UiLanguage::System, "시스템 언어 따르기 (기본값)"),
    (UiLanguage::Ko, "한국어"),
    (UiLanguage::En, "English"),
    (UiLanguage::Ja, "日本語"),
    (UiLanguage::ZhHant, "繁體中文"),
    (UiLanguage::ZhHans, "简体中文"),
];

/// Startup initial language choices on the Languages page.
const INITIAL_LANGUAGES: [(InitialLanguage, &str); 2] = [
    (InitialLanguage::FirstEnabled, "처음 켠 언어 (기본값)"),
    (InitialLanguage::English, "항상 영어로 시작"),
];

/// The choices of the Shortcuts page, in the order shown.
const TOGGLE_KEYS: [(ToggleKey, &str); 3] = [
    (ToggleKey::Hangul, "한/영 키"),
    (ToggleKey::RightAlt, "오른쪽 Alt"),
    (ToggleKey::Both, "둘 다 (현재 기본값)"),
];

/// What the plain switch key does, in the order shown (Shortcuts page).
const SWITCH_MODES: [(SwitchMode, &str); 2] = [
    (
        SwitchMode::ToggleLast,
        "영어와 마지막 언어 사이를 오가기 (기본값)",
    ),
    (SwitchMode::Cycle, "순서대로 순환"),
];

/// The choices of the Korean page.
const BACKSPACE: [(BackspaceUnit, &str); 2] = [
    (BackspaceUnit::Jamo, "자모 단위 (한 → 하 → ㅎ)"),
    (BackspaceUnit::Syllable, "글자 단위 (한 → 지움)"),
];

/// Default kana mode choices on the Japanese page.
const JAPANESE_KANA_MODES: [(JapaneseKanaMode, &str); 2] = [
    (JapaneseKanaMode::Hiragana, "히라가나 (あ, 기본값)"),
    (JapaneseKanaMode::Katakana, "가타카나 (ア)"),
];

/// Punctuation style choices on the Japanese page.
const JAPANESE_PUNCTUATION_STYLES: [(JapanesePunctuationStyle, &str); 2] = [
    (
        JapanesePunctuationStyle::Japanese,
        "일본어 문장부호 (、。・, 기본값)",
    ),
    (JapanesePunctuationStyle::Ascii, "영문 문장부호 (, . /)"),
];

/// Punctuation style choices on the Chinese page.
const CHINESE_PUNCTUATION_STYLES: [(ChinesePunctuationStyle, &str); 2] = [
    (
        ChinesePunctuationStyle::Chinese,
        "중국어 문장부호 (，。？！, 기본값)",
    ),
    (ChinesePunctuationStyle::Ascii, "영문 문장부호 (, . ? !)"),
];

/// Theme choices on the Appearance page.
const THEME_MODES: [(ThemeMode, &str); 4] = [
    (ThemeMode::System, "시스템 테마 따르기 (기본값)"),
    (ThemeMode::Light, "밝게"),
    (ThemeMode::Dark, "어둡게"),
    (ThemeMode::HighContrast, "고대비"),
];

/// Popup and indicator scale choices on the Appearance page.
const UI_SCALES: [(UiScale, &str); 3] = [
    (UiScale::Small, "작게"),
    (UiScale::Normal, "보통 (기본값)"),
    (UiScale::Large, "크게"),
];

/// The Windows keyboards easime can also be switched on under, for programs on
/// the old input method interface (Languages page, advanced).
const EXTRA_KEYBOARDS: [(u16, Language); 3] = [
    (keyboard::JAPANESE, Language::Japanese),
    (keyboard::CHINESE_SIMPLIFIED, Language::ChineseSimplified),
    (keyboard::CHINESE_TRADITIONAL, Language::ChineseTraditional),
];

/// What a language is called in the list: in its own script, like the KDE window.
fn language_name(words: &Words, language: Language) -> String {
    match language {
        Language::Korean => "한국어".to_owned(),
        Language::Japanese => "日本語".to_owned(),
        Language::English => words.t("영어"),
        Language::ChineseSimplified => "简体中文".to_owned(),
        Language::ChineseTraditional => "繁體中文".to_owned(),
    }
}

/// The dictionary folders the text service reads ([`install`]).
fn dictionary_dirs() -> Vec<PathBuf> {
    install::dictionary_dirs(
        engine_japanese::loader::user_dictionary_dir(),
        std::env::current_exe().ok().as_deref(),
    )
}

/// The states of the Japanese and the Chinese dictionaries.
fn dictionaries(model: &Model) -> [DictionaryState; 2] {
    let dirs = dictionary_dirs();
    [
        dictionary::inspect(&dirs),
        dictionary::inspect_chinese(&dictionary::scripts_of(&model.languages()), &dirs),
    ]
}

/// Effective display language: CLI `--ui-language=` wins, then saved setting,
/// then OS language, then English.
fn resolve_language(cli: Option<&str>, saved: UiLanguage) -> &'static str {
    if let Some(lang) = cli.and_then(tr::pick) {
        return lang;
    }
    if let Some(tag) = saved.tag() {
        return tag;
    }
    tr::detect(None, &easime_config::system_language_tags())
}

pub enum Message {
    Show(Option<String>),
    ToggleAdvanced(usize, bool),
    UiLanguage(Option<usize>),
    DebugKeyLog(bool),
    OpenFolder(PathBuf),
    BackupPathChanged(String),
    ExportSettings,
    AskImportSettings,
    ImportSettings(ContentDialogResult),
    Language(Language, bool),
    Move(Language, bool),
    InitialLanguage(Option<usize>),
    WindowsShareMode(bool),
    ExtraKeyboard(u16, bool),
    AddKeyboard(ContentDialogResult),
    ToggleKey(Option<usize>),
    RightCtrlHanja(bool),
    ShiftSpaceToggle(bool),
    CtrlSpaceToggle(bool),
    CapsLockToggle(bool),
    F9Hanja(bool),
    ShortcutTestText(String),
    SwitchMode(Option<usize>),
    Backspace(Option<usize>),
    KoreanConsonantSymbols(bool),
    JapaneseLearning(bool),
    JapaneseKanaMode(Option<usize>),
    JapanesePunctuationStyle(Option<usize>),
    JapaneseCommitPunctuation(bool),
    JapaneseQuickConversionKeys(bool),
    ChineseLearning(bool),
    ChinesePunctuationStyle(Option<usize>),
    AskClearLearning,
    ClearLearning(ContentDialogResult),
    IndicatorBox(bool),
    IndicatorSeconds(Option<f64>),
    ThemeMode(Option<usize>),
    CandidatePageSize(Option<f64>),
    CandidateScale(Option<usize>),
    IndicatorSize(Option<usize>),
    HideIndicatorOnType(bool),
    Reload,
    AskReset,
    Reset(ContentDialogResult),
    Dismiss,
}

/// The line at the top of the page that says what the last change did.
#[derive(Clone)]
struct Notice {
    text: String,
    severity: InfoBarSeverity,
}

pub struct Settings {
    model: Model,
    cli_ui_language: Option<String>,
    words: Words,
    page: Page,
    advanced_open: [bool; Page::ALL.len()],
    notice: Option<Notice>,
    /// Japanese, Chinese.
    dictionaries: [DictionaryState; 2],
    /// The Windows languages besides Korean easime is switched on under.
    extra_keyboards: Vec<u16>,
    backup_path: String,
    shortcut_test_text: String,
    confirming_reset: bool,
    confirming_import: bool,
    /// The page whose history is about to be cleared.
    confirming_clear_learning: Option<Page>,
    /// The Windows language that is about to get easime.
    confirming_keyboard: Option<u16>,
}

impl Settings {
    /// Put easime under a Windows language, or take it out, and say how it went.
    fn set_extra_keyboard(&mut self, lang_id: u16, on: bool) {
        let done = registration::set_extra_keyboard(lang_id, on);
        self.extra_keyboards = registration::extra_keyboards();
        self.notice = Some(match done {
            Ok(()) if on => self
                .done("Windows 언어 목록에 추가했습니다. 열려 있는 프로그램은 다시 열어 주세요."),
            Ok(()) => self.done("Windows 언어 목록에서 easime를 뺐습니다."),
            Err(why) => Notice {
                text: format!(
                    "{}\n{why}",
                    self.words.t(
                        "Windows 언어 목록을 바꾸지 못했습니다. easime를 다시 설치한 뒤 해 보세요."
                    )
                ),
                severity: InfoBarSeverity::Error,
            },
        });
    }

    fn refresh_words(&mut self) {
        let lang = resolve_language(
            self.cli_ui_language.as_deref(),
            self.model.config().general.ui_language,
        );
        self.words = Words::new(lang);
    }

    fn problem(words: &Words, failure: &Failure) -> Notice {
        let text = match failure.kind {
            FailureKind::NoHome => words.t("홈 폴더를 찾지 못해 설정을 저장할 수 없습니다."),
            _ => words.t(
                "설정 파일을 읽지 못해 기본값을 보여 드리고 있습니다. 파일을 직접 고친 뒤 '다시 읽기'를 누르거나, '일반'에서 '기본값으로 되돌리기'를 눌러 새로 시작하세요. 읽을 수 없는 동안에는 파일을 지우지 않도록 변경을 저장하지 않습니다.",
            ),
        };
        Notice {
            text: format!("{text}\n{}", failure.detail),
            severity: InfoBarSeverity::Warning,
        }
    }

    fn failed(&self, failure: &Failure) -> Notice {
        let w = &self.words;
        let text = match failure.kind {
            FailureKind::Unreadable => w.t("설정 파일을 읽을 수 없어 저장하지 않았습니다."),
            FailureKind::NoHome => w.t("홈 폴더를 찾지 못해 저장하지 못했습니다."),
            FailureKind::WriteFailed => format!(
                "{}\n{}",
                w.t("저장하지 못했습니다. 변경하기 전 값을 그대로 보여 드립니다."),
                failure.detail
            ),
            FailureKind::Invalid | FailureKind::ActivationChanged => {
                w.t("알 수 없는 값이라 적용하지 않았습니다.")
            }
        };
        Notice {
            text,
            severity: InfoBarSeverity::Error,
        }
    }

    /// Save `value` with `set`, unless it is what the settings say already:
    /// controls also report the values the window gives them. `None` when there
    /// is nothing to save.
    fn change<T: PartialEq>(
        &mut self,
        value: Option<T>,
        current: impl Fn(&Config) -> T,
        set: impl FnOnce(&mut Model, T) -> Result<(), Failure>,
    ) -> Option<Result<(), Failure>> {
        let value = value.filter(|value| *value != current(self.model.config()))?;
        Some(set(&mut self.model, value))
    }

    fn done(&self, source: &str) -> Notice {
        Notice {
            text: self.words.t(source),
            severity: InfoBarSeverity::Success,
        }
    }
}

impl Component for Settings {
    type Input = ();
    type Message = Message;

    fn create(_input: &(), _context: &ComponentContext<Self>) -> Self {
        let cli_ui_language = tr::requested(std::env::args());
        let model = Model::open(easime_config::config_path());
        let words = Words::new(resolve_language(
            cli_ui_language.as_deref(),
            model.config().general.ui_language,
        ));
        let notice = model
            .problem()
            .map(|failure| Settings::problem(&words, failure));
        let backup_path = model
            .default_backup_path()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let dictionaries = dictionaries(&model);
        Settings {
            model,
            cli_ui_language,
            words,
            page: Page::General,
            advanced_open: [false; Page::ALL.len()],
            notice,
            dictionaries,
            extra_keyboards: registration::extra_keyboards(),
            backup_path,
            shortcut_test_text: String::new(),
            confirming_reset: false,
            confirming_import: false,
            confirming_clear_learning: None,
            confirming_keyboard: None,
        }
    }

    fn update(&mut self, message: Message, _context: &ComponentContext<Self>) {
        let result = match message {
            Message::Show(tag) => {
                if let Some(page) = tag.as_deref().and_then(Page::from_tag) {
                    self.page = page;
                }
                return;
            }
            Message::ToggleAdvanced(index, expanded) => {
                if let Some(slot) = self.advanced_open.get_mut(index) {
                    *slot = expanded;
                }
                return;
            }
            Message::UiLanguage(index) => {
                let language = picked(&UI_LANGUAGES, index);
                let saved =
                    self.change(language, |c| c.general.ui_language, Model::set_ui_language);
                if matches!(saved, Some(Ok(()))) {
                    self.refresh_words();
                }
                saved
            }
            Message::DebugKeyLog(on) => self.change(
                Some(on),
                |c| c.general.debug_key_log,
                Model::set_debug_key_log,
            ),
            Message::OpenFolder(dir) => {
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::process::Command::new("explorer.exe").arg(&dir).spawn();
                return;
            }
            Message::BackupPathChanged(text) => {
                self.backup_path = text;
                return;
            }
            Message::ExportSettings => {
                let target = PathBuf::from(self.backup_path.trim());
                self.notice = Some(match self.model.export_to(&target) {
                    Ok(()) => Notice {
                        text: self
                            .words
                            .t1("설정을 %1에 내보냈습니다.", &target.display().to_string()),
                        severity: InfoBarSeverity::Success,
                    },
                    Err(failure) => self.failed(&failure),
                });
                return;
            }
            Message::AskImportSettings => {
                self.confirming_import = true;
                return;
            }
            Message::ImportSettings(answer) => {
                self.confirming_import = false;
                if answer != ContentDialogResult::Primary {
                    return;
                }
                let source = PathBuf::from(self.backup_path.trim());
                self.notice = Some(match self.model.import_from(&source) {
                    Ok(Some(backup)) => {
                        self.refresh_words();
                        Notice {
                            text: self.words.t1(
                                "설정을 가져왔습니다. 이전 파일은 %1에 보관했습니다.",
                                &backup.display().to_string(),
                            ),
                            severity: InfoBarSeverity::Success,
                        }
                    }
                    Ok(None) => {
                        self.refresh_words();
                        self.done("설정을 가져왔습니다.")
                    }
                    Err(failure) => self.failed(&failure),
                });
                // Other languages may be on now.
                self.dictionaries = dictionaries(&self.model);
                return;
            }
            Message::Language(language, on) => {
                if on == self.model.languages().contains(&language) {
                    return;
                }
                let done = self.model.set_language_enabled(language, on);
                self.dictionaries = dictionaries(&self.model);
                Some(done)
            }
            Message::Move(language, up) => Some(self.model.move_language(language, up)),
            Message::InitialLanguage(index) => self.change(
                picked(&INITIAL_LANGUAGES, index),
                |c| c.languages.initial,
                Model::set_initial_language,
            ),
            Message::WindowsShareMode(on) => {
                self.change(Some(on), |c| c.languages.share_mode, Model::set_share_mode)
            }
            Message::ExtraKeyboard(lang_id, on) => {
                if on == self.extra_keyboards.contains(&lang_id) {
                    return;
                }
                // Adding to the user's Windows settings is asked first; taking
                // out what easime added is the undo.
                if on {
                    self.confirming_keyboard = Some(lang_id);
                } else {
                    self.set_extra_keyboard(lang_id, false);
                }
                return;
            }
            Message::AddKeyboard(answer) => {
                if let Some(lang_id) = self.confirming_keyboard.take()
                    && answer == ContentDialogResult::Primary
                {
                    self.set_extra_keyboard(lang_id, true);
                }
                return;
            }
            Message::ToggleKey(index) => self.change(
                picked(&TOGGLE_KEYS, index),
                |c| c.shortcuts.toggle_key,
                Model::set_toggle_key,
            ),
            Message::RightCtrlHanja(on) => self.change(
                Some(on),
                |c| c.shortcuts.right_ctrl_hanja,
                Model::set_right_ctrl_hanja,
            ),
            Message::ShiftSpaceToggle(on) => self.change(
                Some(on),
                |c| c.shortcuts.shift_space_toggle,
                Model::set_shift_space_toggle,
            ),
            Message::CtrlSpaceToggle(on) => self.change(
                Some(on),
                |c| c.shortcuts.ctrl_space_toggle,
                Model::set_ctrl_space_toggle,
            ),
            Message::CapsLockToggle(on) => self.change(
                Some(on),
                |c| c.shortcuts.caps_lock_toggle,
                Model::set_caps_lock_toggle,
            ),
            Message::F9Hanja(on) => {
                self.change(Some(on), |c| c.shortcuts.f9_hanja, Model::set_f9_hanja)
            }
            Message::ShortcutTestText(text) => {
                self.shortcut_test_text = text;
                return;
            }
            Message::SwitchMode(index) => self.change(
                picked(&SWITCH_MODES, index),
                |c| c.languages.switch,
                Model::set_switch_mode,
            ),
            Message::Backspace(index) => self.change(
                picked(&BACKSPACE, index),
                |c| c.korean.backspace,
                Model::set_backspace,
            ),
            Message::KoreanConsonantSymbols(on) => self.change(
                Some(on),
                |c| c.korean.consonant_symbols,
                Model::set_korean_consonant_symbols,
            ),
            Message::JapaneseLearning(on) => self.change(
                Some(on),
                |c| c.japanese.learning,
                Model::set_japanese_learning,
            ),
            Message::JapaneseKanaMode(index) => self.change(
                picked(&JAPANESE_KANA_MODES, index),
                |c| c.japanese.kana_mode,
                Model::set_japanese_kana_mode,
            ),
            Message::JapanesePunctuationStyle(index) => self.change(
                picked(&JAPANESE_PUNCTUATION_STYLES, index),
                |c| c.japanese.punctuation_style,
                Model::set_japanese_punctuation_style,
            ),
            Message::JapaneseCommitPunctuation(on) => self.change(
                Some(on),
                |c| c.japanese.commit_punctuation,
                Model::set_japanese_commit_punctuation,
            ),
            Message::JapaneseQuickConversionKeys(on) => self.change(
                Some(on),
                |c| c.japanese.quick_conversion_keys,
                Model::set_japanese_quick_conversion_keys,
            ),
            Message::ChineseLearning(on) => self.change(
                Some(on),
                |c| c.chinese.learning,
                Model::set_chinese_learning,
            ),
            Message::ChinesePunctuationStyle(index) => self.change(
                picked(&CHINESE_PUNCTUATION_STYLES, index),
                |c| c.chinese.punctuation_style,
                Model::set_chinese_punctuation_style,
            ),
            Message::AskClearLearning => {
                self.confirming_clear_learning = Some(self.page);
                return;
            }
            Message::ClearLearning(answer) => {
                let asked = self.confirming_clear_learning.take();
                if answer != ContentDialogResult::Primary {
                    return;
                }
                let path = easime_config::learning_path();
                let (cleared, done, nothing) = if asked == Some(Page::Chinese) {
                    (
                        Model::clear_chinese_learning(path.as_deref()),
                        "중국어 학습 기록을 지웠습니다.",
                        "지울 중국어 학습 기록이 없습니다.",
                    )
                } else {
                    (
                        Model::clear_japanese_learning(path.as_deref()),
                        "일본어 학습 기록을 지웠습니다.",
                        "지울 일본어 학습 기록이 없습니다.",
                    )
                };
                self.notice = Some(match cleared {
                    Ok(true) => self.done(done),
                    Ok(false) => self.done(nothing),
                    Err(failure) => self.failed(&failure),
                });
                return;
            }
            Message::IndicatorBox(on) => self.change(
                Some(on),
                |c| c.appearance.indicator_box,
                Model::set_indicator_box,
            ),
            Message::IndicatorSeconds(seconds) => {
                let milliseconds = seconds
                    .filter(|seconds| seconds.is_finite())
                    .map(|seconds| (seconds.clamp(0.1, 10.0) * 1000.0).round() as u32);
                self.change(
                    milliseconds,
                    |c| c.appearance.indicator_ms,
                    Model::set_indicator_ms,
                )
            }
            Message::ThemeMode(index) => self.change(
                picked(&THEME_MODES, index),
                |c| c.appearance.theme,
                Model::set_theme,
            ),
            Message::CandidatePageSize(value) => {
                let size = value
                    .filter(|value| value.is_finite())
                    .map(|value| value.clamp(5.0, 9.0).round() as u8);
                self.change(
                    size,
                    |c| c.appearance.clamped_page_size() as u8,
                    Model::set_candidate_page_size,
                )
            }
            Message::CandidateScale(index) => self.change(
                picked(&UI_SCALES, index),
                |c| c.appearance.candidate_scale,
                Model::set_candidate_scale,
            ),
            Message::IndicatorSize(index) => self.change(
                picked(&UI_SCALES, index),
                |c| c.appearance.indicator_size,
                Model::set_indicator_size,
            ),
            Message::HideIndicatorOnType(on) => self.change(
                Some(on),
                |c| c.appearance.hide_indicator_on_type,
                Model::set_hide_indicator_on_type,
            ),
            Message::Reload => {
                self.model.reload();
                self.refresh_words();
                self.dictionaries = dictionaries(&self.model);
                self.extra_keyboards = registration::extra_keyboards();
                self.notice = Some(match self.model.problem() {
                    Some(failure) => Settings::problem(&self.words, failure),
                    None => self.done("설정 파일을 다시 읽었습니다."),
                });
                return;
            }
            Message::AskReset => {
                self.confirming_reset = true;
                return;
            }
            Message::Reset(answer) => {
                self.confirming_reset = false;
                if answer != ContentDialogResult::Primary {
                    return;
                }
                self.notice = Some(match self.model.reset_to_defaults() {
                    Ok(Some(backup)) => {
                        self.refresh_words();
                        Notice {
                            text: self.words.t1(
                                "기본값으로 되돌렸습니다. 이전 파일은 %1에 보관했습니다.",
                                &backup.display().to_string(),
                            ),
                            severity: InfoBarSeverity::Success,
                        }
                    }
                    Ok(None) => {
                        self.refresh_words();
                        self.done("기본값으로 되돌렸습니다.")
                    }
                    Err(failure) => self.failed(&failure),
                });
                // Other languages may be on now.
                self.dictionaries = dictionaries(&self.model);
                return;
            }
            Message::Dismiss => {
                self.notice = None;
                return;
            }
        };
        let Some(result) = result else {
            return;
        };
        self.notice = Some(match result {
            Ok(()) => self.done("저장했습니다. 실행 중인 easime에 곧 반영됩니다."),
            Err(failure) => self.failed(&failure),
        });
    }

    fn view(&self, _input: &(), context: &mut ViewContext<Self>) -> View {
        let w = &self.words;
        context.window_title(w.t("easime 설정"));
        context.window_visuals(
            WindowVisuals::new()
                .backdrop(WindowBackdrop::Mica)
                .client_size(900.0, 640.0),
        );
        let items: Vec<(&str, View)> = Page::ALL
            .into_iter()
            .map(|page| {
                let item = NavigationViewItem::new()
                    .tag(page.tag())
                    .is_selected(page == self.page)
                    .slot(NavigationViewItemSlot::Content, w.t(page.title()));
                (page.tag(), item)
            })
            .collect();
        NavigationView::new()
            .pane_display_mode(NavigationViewPaneDisplayMode::Left)
            // The pane is always open, so the menu (hamburger) button has
            // nothing to do; on a real PC pressing it broke the window
            // (2026-11-10), so it is not shown.
            .is_pane_toggle_button_visible(false)
            .is_settings_visible(false)
            .is_back_button_visible(NavigationViewBackButtonVisible::Collapsed)
            .open_pane_length(220.0)
            .on_selected_tag_changed(context.callback(Message::Show))
            .slots([
                SlotView::collection(NavigationViewSlot::MenuItems, items),
                SlotView::new(NavigationViewSlot::Content, self.page_view(context)),
            ])
    }
}

/// What a list shows at `index`: its value in the settings.
fn picked<T: Copy>(choices: &[(T, &str)], index: Option<usize>) -> Option<T> {
    Some(choices.get(index?)?.0)
}

/// Views side by side, keyed by position.
fn row(views: Vec<View>) -> View {
    StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(8.0)
        .keyed_children(views.into_iter().enumerate())
}

fn heading(text: String) -> View {
    TextBlock::new()
        .text(text)
        .font_size(28.0)
        .font_weight(FontWeight::SEMI_BOLD)
        .into()
}

fn label(text: String) -> View {
    TextBlock::new()
        .text(text)
        .font_weight(FontWeight::SEMI_BOLD)
        .into()
}

fn paragraph(text: String) -> View {
    TextBlock::new()
        .text(text)
        .text_wrapping(TextWrapping::WrapWholeWords)
        .is_text_selection_enabled(true)
        .into()
}

impl Settings {
    fn advanced_section(
        &self,
        page: Page,
        context: &mut ViewContext<Self>,
        children: Vec<View>,
    ) -> View {
        let index = page.index();
        Expander::new()
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .is_expanded(self.advanced_open[index])
            .on_is_expanded_changed(
                context.callback(move |expanded| Message::ToggleAdvanced(index, expanded)),
            )
            .slots([
                SlotView::new(ExpanderSlot::Header, label(self.words.t("고급 설정"))),
                SlotView::new(
                    ExpanderSlot::Content,
                    StackPanel::new()
                        .spacing(12.0)
                        .horizontal_alignment(HorizontalAlignment::Stretch)
                        .keyed_children(children.into_iter().enumerate()),
                ),
            ])
    }

    fn path_with_open_button(
        &self,
        path: Option<PathBuf>,
        context: &mut ViewContext<Self>,
    ) -> View {
        let w = &self.words;
        let display = path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| w.t("(없음)"));
        let parent = path.as_deref().and_then(|p| p.parent()).map(PathBuf::from);
        let mut items = vec![paragraph(display)];
        if let Some(dir) = parent {
            items.push(
                Button::new()
                    .on_click(context.callback(move |()| Message::OpenFolder(dir.clone())))
                    .content(w.t("폴더 열기")),
            );
        }
        row(items)
    }

    fn page_view(&self, context: &mut ViewContext<Self>) -> View {
        let w = &self.words;
        let mut views = vec![heading(w.t(self.page.title()))];
        if let Some(notice) = &self.notice {
            views.push(
                InfoBar::new()
                    .message(notice.text.clone())
                    .severity(notice.severity)
                    .is_open(true)
                    .is_closable(true)
                    .on_closed(context.callback(|()| Message::Dismiss))
                    .into(),
            );
        }
        views.extend(match self.page {
            Page::General => self.general(context),
            Page::Languages => self.languages(context),
            Page::Shortcuts => self.shortcuts(context),
            Page::Korean => self.korean(context),
            Page::Japanese => self.japanese(context),
            Page::Chinese => self.chinese(context),
            Page::Appearance => self.appearance(context),
        });
        ScrollViewer::new()
            .vertical_scroll_bar_visibility(ScrollBarVisibility::Auto)
            .content(
                StackPanel::new()
                    .spacing(16.0)
                    .margin(32.0)
                    .max_width(760.0)
                    .horizontal_alignment(HorizontalAlignment::Left)
                    .keyed_children(views.into_iter().enumerate()),
            )
    }

    fn general(&self, context: &mut ViewContext<Self>) -> Vec<View> {
        let w = &self.words;
        let mut views = Vec::new();
        if self.model.languages().is_empty() {
            views.push(
                InfoBar::new()
                    .message(w.t(
                        "지금은 영어로만 입력됩니다. 한국어·日本語·中文으로도 입력하려면 언어 화면에서 켜 주세요.",
                    ))
                    .severity(InfoBarSeverity::Informational)
                    .is_open(true)
                    .is_closable(false)
                    .into(),
            );
            views.push(
                Button::new()
                    .on_click(context.callback(|()| Message::Show(Some("languages".into()))))
                    .content(w.t("언어 화면 열기")),
            );
        }
        views.push(paragraph(w.t(
            "바꾼 내용은 바로 설정 파일에 저장되고, 실행 중인 easime가 곧 다시 읽습니다. 다시 시작할 필요는 없습니다.",
        )));
        if w.is_draft() {
            views.push(paragraph(w.t(
                "이 설정 창의 번역은 초안이며 원어민 검토를 거치지 않았습니다.",
            )));
        }
        views.push(label(w.t("설정 파일:")));
        views.push(self.path_with_open_button(self.model.path().map(PathBuf::from), context));
        views.push(label(w.t("로그 파일:")));
        views.push(self.path_with_open_button(easime_config::log_path(), context));
        views.push(label(w.t("직접 고쳤다면:")));
        views.push(
            Button::new()
                .on_click(context.callback(|()| Message::Reload))
                .content(w.t("다시 읽기")),
        );

        views.push(heading(w.t("지원 상태")));
        for (name, state) in [
            (
                "한국어:",
                "두벌식 입력 · 조합 중 한 글자 한자 변환(시험 중)",
            ),
            (
                "日本語:",
                "로마자 → 가나 입력 · 단어 단위 한자 변환(시험 중)",
            ),
            (
                "中文:",
                "병음 입력 · 문장 단위 한자 변환 · 간체와 번체(시험 중)",
            ),
        ] {
            views.push(row(vec![label(w.t(name)), paragraph(w.t(state))]));
        }
        let [japanese, chinese] = &self.dictionaries;
        for (name, state, found, missing, broken, partly) in [
            (
                "일본어 사전:",
                japanese,
                "있음 (파일 %1개). 단어 단위로 한자를 고를 수 있습니다.",
                "찾지 못했습니다. 일본어를 켜도 가나만 후보로 나옵니다. easime 패키지를 다시 설치하거나 사전 파일을 아래 폴더 중 한 곳에 두세요:\n%1",
                "사전 파일 %1개를 모두 읽지 못해 일본어를 켜도 가나만 후보로 나옵니다. 로그 파일에서 이유를 확인하고 easime 패키지를 다시 설치해 주세요.",
                "읽지 못한 사전 파일이 %1개 있습니다. 나머지로 변환하며, 자세한 이유는 로그 파일에 있습니다.",
            ),
            (
                "중국어 사전:",
                chinese,
                "있음 (파일 %1개). 병음을 한자로 바꿉니다.",
                "찾지 못했습니다. 중국어를 켜도 병음이 글자 그대로 입력됩니다. easime 패키지를 다시 설치하거나 사전 파일을 아래 폴더 중 한 곳에 두세요:\n%1",
                "사전 파일 %1개를 모두 읽지 못해 중국어를 켜도 병음이 글자 그대로 입력됩니다. 로그 파일에서 이유를 확인하고 easime 패키지를 다시 설치해 주세요.",
                "사전 파일 %1개를 읽지 못해 그 문자(간체 또는 번체)로는 병음이 글자 그대로 입력됩니다. 로그 파일에서 이유를 확인하고 easime 패키지를 다시 설치해 주세요.",
            ),
        ] {
            let text = match state {
                DictionaryState::Found(_) => found,
                DictionaryState::Missing(_) => missing,
                DictionaryState::Unreadable { .. } => partly,
                DictionaryState::Broken(_) => broken,
            };
            views.push(label(w.t(name)));
            views.push(paragraph(w.t1(text, &state.detail())));
        }

        let current_ui_lang = self.model.config().general.ui_language;
        let has_backup_path = !self.backup_path.trim().is_empty();
        let advanced = vec![
            ComboBox::new()
                .items_source(UI_LANGUAGES.iter().map(|(_, text)| w.t(text)))
                .selected_index(UI_LANGUAGES.iter().position(|(l, _)| *l == current_ui_lang))
                .on_selection_changed(context.callback(Message::UiLanguage))
                .min_width(240.0)
                .slot(ComboBoxSlot::Header, w.t("표시 언어:")),
            paragraph(w.t("설정한 언어로 이 창을 바로 표시합니다.")),
            label(w.t("설정 백업 및 복원")),
            TextBox::new()
                .text(self.backup_path.clone())
                .on_text_changed(context.callback(Message::BackupPathChanged))
                .slot(TextBoxSlot::Header, w.t("백업 파일:")),
            row(vec![
                Button::new()
                    .is_enabled(has_backup_path)
                    .on_click(context.callback(|()| Message::ExportSettings))
                    .content(w.t("설정 내보내기")),
                Button::new()
                    .is_enabled(has_backup_path)
                    .on_click(context.callback(|()| Message::AskImportSettings))
                    .content(w.t("설정 가져오기…")),
            ]),
            label(w.t("진단 로그")),
            ToggleSwitch::new()
                .is_on(self.model.config().general.debug_key_log)
                .on_toggled(context.callback(Message::DebugKeyLog))
                .automation_name(w.t("로그 파일에 키 입력 흐름 기록하기"))
                .slot(ToggleSwitchSlot::Header, w.t("키 이벤트 로그:")),
            paragraph(w.t(
                "문제 해결용입니다. 입력한 글자나 키 조합이 로그 파일에 남을 수 있으니 평소에는 꺼 두세요.",
            )),
            label(w.t("처음부터 다시")),
            label(w.t("설정 초기화:")),
            Button::new()
                .on_click(context.callback(|()| Message::AskReset))
                .content(w.t("easime 설정을 기본값으로 되돌리기")),
        ];
        views.push(self.advanced_section(Page::General, context, advanced));

        views.push(
            ContentDialog::new()
                .is_open(self.confirming_import)
                .title(w.t("설정을 가져올까요?"))
                .primary_button_text(w.t("확인"))
                .close_button_text(w.t("취소"))
                .on_closed(context.callback(Message::ImportSettings))
                .content(paragraph(w.t(
                    "선택한 파일의 설정으로 바꿉니다. 지금 설정 파일은 config.toml.bak으로 보관됩니다.",
                ))),
        );
        views.push(
            ContentDialog::new()
                .is_open(self.confirming_reset)
                .title(w.t("기본값으로 되돌릴까요?"))
                .primary_button_text(w.t("확인"))
                .close_button_text(w.t("취소"))
                .on_closed(context.callback(Message::Reset))
                .content(paragraph(w.t(
                    "easime의 설정이 모두 기본값으로 바뀝니다. 지금 설정 파일은 config.toml.bak으로 보관되며, 입력기 선택이나 다른 프로그램의 설정은 바뀌지 않습니다.",
                ))),
        );
        views
    }

    fn languages(&self, context: &mut ViewContext<Self>) -> Vec<View> {
        let w = &self.words;
        let enabled = self.model.languages();
        // The switched-on languages in their order, then the others.
        let mut order = enabled.clone();
        order.extend(SELECTABLE.iter().filter(|l| !enabled.contains(l)));
        let mut views = vec![paragraph(w.t(
            "쓰는 언어만 켜 두세요. 어느 언어도 꼭 켜야 하는 것은 아닙니다. 아래 순서는 Shift를 누른 채 전환 키를 누르거나 순환을 고른 경우에 전환되는 순서입니다. 켠 언어는 열려 있는 모든 창에 똑같이 적용됩니다.",
        ))];
        if self.model.follows_system_language() {
            views.push(paragraph(w.t(
                "아직 직접 고르지 않아 시스템 언어에 맞춰져 있습니다. 직접 바꾸면 그 선택이 저장됩니다.",
            )));
        }
        for language in order {
            let on = enabled.contains(&language);
            let place = enabled.iter().position(|&l| l == language);
            let name = language_name(w, language);
            views.push(row(vec![
                ToggleSwitch::new()
                    .is_on(on)
                    .on_toggled(context.callback(move |on| Message::Language(language, on)))
                    .automation_name(name.clone())
                    .min_width(160.0)
                    .slot(ToggleSwitchSlot::Header, name.clone()),
                Button::new()
                    .is_enabled(place.is_some_and(|p| p > 0))
                    .on_click(context.callback(move |()| Message::Move(language, true)))
                    .automation_name(w.t1("%1: 전환 순서 앞으로", &name))
                    .content("↑"),
                Button::new()
                    .is_enabled(place.is_some_and(|p| p + 1 < enabled.len()))
                    .on_click(context.callback(move |()| Message::Move(language, false)))
                    .automation_name(w.t1("%1: 전환 순서 뒤로", &name))
                    .content("↓"),
            ]));
        }
        let cycle: Vec<String> = std::iter::once(w.t("영어"))
            .chain(enabled.iter().map(|&l| language_name(w, l)))
            .chain(std::iter::once(w.t("영어")))
            .collect();
        views.push(paragraph(w.t1("전환 순서: %1", &cycle.join(" → "))));
        if enabled.is_empty() {
            views.push(paragraph(w.t("켜진 언어가 없어 영어로만 입력합니다.")));
        }

        let initial = self.model.config().languages.initial;
        let mut advanced = vec![
            ComboBox::new()
                .items_source(INITIAL_LANGUAGES.iter().map(|(_, text)| w.t(text)))
                .selected_index(INITIAL_LANGUAGES.iter().position(|(l, _)| *l == initial))
                .on_selection_changed(context.callback(Message::InitialLanguage))
                .min_width(240.0)
                .slot(ComboBoxSlot::Header, w.t("시작 언어:")),
            paragraph(w.t(
                "입력기가 처음 시작할 때의 언어입니다. '처음 켠 언어'는 위 목록의 첫 번째 언어로 시작합니다.",
            )),
            ToggleSwitch::new()
                .is_on(self.model.config().languages.share_mode)
                .on_toggled(context.callback(Message::WindowsShareMode))
                .automation_name(w.t("모든 앱에서 같은 입력 언어 유지하기"))
                .slot(ToggleSwitchSlot::Header, w.t("창 간 언어 공유:")),
            paragraph(w.t(
                "끄면 앱이나 창마다 다른 입력 언어를 유지할 수 있습니다.",
            )),
        ];
        let extra: Vec<(u16, Language)> = EXTRA_KEYBOARDS
            .into_iter()
            .filter(|(lang_id, language)| {
                enabled.contains(language) || self.extra_keyboards.contains(lang_id)
            })
            .collect();
        if !extra.is_empty() {
            advanced.push(label(w.t("Excel 같은 오래된 방식의 프로그램:")));
            for (lang_id, language) in extra {
                let name = language_name(w, language);
                advanced.push(
                    ToggleSwitch::new()
                        // On while asked about, so that "Cancel" turns it off again.
                        .is_on(
                            self.extra_keyboards.contains(&lang_id)
                                || self.confirming_keyboard == Some(lang_id),
                        )
                        .on_toggled(context.callback(move |on| Message::ExtraKeyboard(lang_id, on)))
                        .automation_name(w.t1("%1: 문서 안에 바로 입력하기", &name))
                        .slot(
                            ToggleSwitchSlot::Header,
                            w.t1("%1: 문서 안에 바로 입력하기", &name),
                        ),
                );
            }
            advanced.push(paragraph(w.t(
                "켜면 Windows의 언어 목록에 그 언어와 easime를 추가하고, 이런 프로그램에서만 Windows 키보드를 입력 언어에 맞춰 자동으로 바꿉니다. 끄면 추가한 easime를 빼고, 조합 중인 글자를 커서 옆 창에 보여 줍니다. 추가된 언어는 Windows 설정에서 지울 수 있습니다.",
            )));
        }
        views.push(self.advanced_section(Page::Languages, context, advanced));
        let adding = self
            .confirming_keyboard
            .and_then(|id| EXTRA_KEYBOARDS.into_iter().find(|&(other, _)| other == id))
            .map_or(String::new(), |(_, language)| language_name(w, language));
        views.push(
            ContentDialog::new()
                .is_open(self.confirming_keyboard.is_some())
                .title(w.t("Windows 언어 목록에 추가할까요?"))
                .primary_button_text(w.t("확인"))
                .close_button_text(w.t("취소"))
                .on_closed(context.callback(Message::AddKeyboard))
                .content(paragraph(w.t1(
                    "Windows 설정의 언어 목록에 %1와(과) 그 아래의 easime를 추가합니다. 열려 있는 프로그램은 다시 열어야 합니다. 이 스위치를 끄면 추가한 easime를 다시 뺍니다. 추가된 언어 자체는 Windows 설정에서 지울 수 있습니다.",
                    &adding,
                ))),
        );
        views
    }

    fn shortcuts(&self, context: &mut ViewContext<Self>) -> Vec<View> {
        let w = &self.words;
        let shortcuts = &self.model.config().shortcuts;
        let current = shortcuts.toggle_key;
        let mode = self.model.config().languages.switch;
        let mut views = vec![
            RadioButtons::new()
                .items_source(TOGGLE_KEYS.iter().map(|(_, text)| w.t(text)))
                .selected_index(TOGGLE_KEYS.iter().position(|(key, _)| *key == current))
                .on_selection_changed(context.callback(Message::ToggleKey))
                .slot(RadioButtonsSlot::Header, w.t("언어 전환 키:")),
            paragraph(w.t(
                "한/영 키는 누르는 즉시 전환합니다. 오른쪽 Alt는 다른 키를 누르지 않고 눌렀다 뗄 때만 전환하므로, Alt와 다른 키를 함께 누르는 단축키는 그대로 쓸 수 있습니다.",
            )),
            RadioButtons::new()
                .items_source(SWITCH_MODES.iter().map(|(_, text)| w.t(text)))
                .selected_index(SWITCH_MODES.iter().position(|(m, _)| *m == mode))
                .on_selection_changed(context.callback(Message::SwitchMode))
                .slot(RadioButtonsSlot::Header, w.t("언어 전환 방식:")),
            paragraph(w.t(
                "전환 키를 한 번 누르면 영어와 마지막으로 쓴 언어 사이를 오갑니다. 한국어와 영어를 섞어 쓸 때 늘 한 번이면 됩니다. Shift를 누른 채 전환 키를 누르면 다음 언어로 갑니다. 순환을 고르면 전환 키가 영어, 한국어, 일본어 순서로 한 바퀴씩 돕니다. 켠 언어가 영어와 하나뿐이면 두 방식이 같습니다.",
            )),
            ToggleSwitch::new()
                .is_on(shortcuts.right_ctrl_hanja)
                .on_toggled(context.callback(Message::RightCtrlHanja))
                .automation_name(w.t("오른쪽 Ctrl을 혼자 눌렀다 떼면 한자/기호 후보 열기"))
                .slot(ToggleSwitchSlot::Header, w.t("한자/기호 변환:")),
            paragraph(w.t(
                "오른쪽 Ctrl과 다른 키를 함께 누르는 단축키는 그대로 동작합니다.",
            )),
            TextBox::new()
                .text(self.shortcut_test_text.clone())
                .placeholder_text(w.t("여기에 직접 입력해 단축키와 전환을 확인해 보세요"))
                .on_text_changed(context.callback(Message::ShortcutTestText))
                .slot(TextBoxSlot::Header, w.t("입력 테스트:")),
        ];

        let advanced = vec![
            label(w.t("추가 언어 전환 키:")),
            CheckBox::new()
                .is_checked(shortcuts.shift_space_toggle)
                .on_is_checked_changed(context.callback(Message::ShiftSpaceToggle))
                .content(w.t("Shift+Space로 언어 전환하기")),
            CheckBox::new()
                .is_checked(shortcuts.ctrl_space_toggle)
                .on_is_checked_changed(context.callback(Message::CtrlSpaceToggle))
                .content(w.t("Ctrl+Space로 언어 전환하기")),
            CheckBox::new()
                .is_checked(shortcuts.caps_lock_toggle)
                .on_is_checked_changed(context.callback(Message::CapsLockToggle))
                .content(w.t("Caps Lock으로 언어 전환하기")),
            paragraph(w.t(
                "보조 전환 키를 켜면 기본 전환 키와 함께 동작합니다. 앱이나 시스템의 기존 단축키와 겹칠 수 있으니 필요한 것만 켜세요.",
            )),
            label(w.t("추가 한자/기호 키:")),
            CheckBox::new()
                .is_checked(shortcuts.f9_hanja)
                .on_is_checked_changed(context.callback(Message::F9Hanja))
                .content(w.t("F9 키로 한자/기호 후보 열기")),
        ];
        views.push(self.advanced_section(Page::Shortcuts, context, advanced));
        views
    }

    fn korean(&self, context: &mut ViewContext<Self>) -> Vec<View> {
        let w = &self.words;
        let korean = &self.model.config().korean;
        let current = korean.backspace;
        let mut views = vec![
            RadioButtons::new()
                .items_source(BACKSPACE.iter().map(|(_, text)| w.t(text)))
                .selected_index(BACKSPACE.iter().position(|(unit, _)| *unit == current))
                .on_selection_changed(context.callback(Message::Backspace))
                .slot(RadioButtonsSlot::Header, w.t("Backspace로 지우는 단위:")),
            paragraph(w.t(
                "글자를 조합하는 중에만 적용됩니다. 이미 입력을 마친 글자는 앱의 Backspace 동작을 따릅니다.",
            )),
        ];

        let advanced = vec![
            ToggleSwitch::new()
                .is_on(korean.consonant_symbols)
                .on_toggled(context.callback(Message::KoreanConsonantSymbols))
                .automation_name(w.t("자음만 입력하고 한자 키를 누르면 특수문자·기호 후보 열기"))
                .slot(ToggleSwitchSlot::Header, w.t("자음 기호 입력:")),
            paragraph(w.t(
                "ㄱ·ㄴ·ㅁ 같은 자음 한 글자 뒤 한자 키로 문장부호·도형·화살표 등을 입력합니다.",
            )),
        ];
        views.push(self.advanced_section(Page::Korean, context, advanced));
        views
    }

    fn japanese(&self, context: &mut ViewContext<Self>) -> Vec<View> {
        let w = &self.words;
        let japanese = &self.model.config().japanese;
        let mut views = vec![
            ToggleSwitch::new()
                .is_on(japanese.learning)
                .on_toggled(context.callback(Message::JapaneseLearning))
                .automation_name(w.t("마지막으로 고른 후보를 첫 후보로 기억하기"))
                .slot(ToggleSwitchSlot::Header, w.t("변환 학습:")),
            paragraph(w.t(
                "같은 읽기에서 마지막으로 고른 후보만 이 기기에 저장합니다. 외부로 전송하지 않습니다.",
            )),
            label(w.t("학습 기록:")),
            Button::new()
                .on_click(context.callback(|()| Message::AskClearLearning))
                .content(w.t("기록 지우기")),
        ];

        let advanced = vec![
            ComboBox::new()
                .items_source(JAPANESE_KANA_MODES.iter().map(|(_, text)| w.t(text)))
                .selected_index(
                    JAPANESE_KANA_MODES
                        .iter()
                        .position(|(m, _)| *m == japanese.kana_mode),
                )
                .on_selection_changed(context.callback(Message::JapaneseKanaMode))
                .min_width(240.0)
                .slot(ComboBoxSlot::Header, w.t("기본 가나 모드:")),
            ComboBox::new()
                .items_source(
                    JAPANESE_PUNCTUATION_STYLES
                        .iter()
                        .map(|(_, text)| w.t(text)),
                )
                .selected_index(
                    JAPANESE_PUNCTUATION_STYLES
                        .iter()
                        .position(|(s, _)| *s == japanese.punctuation_style),
                )
                .on_selection_changed(context.callback(Message::JapanesePunctuationStyle))
                .min_width(240.0)
                .slot(ComboBoxSlot::Header, w.t("문장부호 스타일:")),
            ToggleSwitch::new()
                .is_on(japanese.commit_punctuation)
                .on_toggled(context.callback(Message::JapaneseCommitPunctuation))
                .automation_name(w.t("문장부호를 입력하면 조합 중인 가나를 바로 확정하기"))
                .slot(ToggleSwitchSlot::Header, w.t("문장부호 자동 확정:")),
            ToggleSwitch::new()
                .is_on(japanese.quick_conversion_keys)
                .on_toggled(context.callback(Message::JapaneseQuickConversionKeys))
                .automation_name(
                    w.t("F6(히라가나)·F7(가타카나)·F8(반각)·F9(전각)·F10(영문) 사용하기"),
                )
                .slot(ToggleSwitchSlot::Header, w.t("빠른 변환 키:")),
        ];
        views.push(self.advanced_section(Page::Japanese, context, advanced));

        views.push(
            ContentDialog::new()
                .is_open(self.confirming_clear_learning == Some(Page::Japanese))
                .title(w.t("일본어 학습 기록을 지울까요?"))
                .primary_button_text(w.t("확인"))
                .close_button_text(w.t("취소"))
                .on_closed(context.callback(Message::ClearLearning))
                .content(paragraph(w.t(
                    "이 기기에 저장된 일본어 후보 학습 기록을 삭제합니다. 설정 파일과 사전은 바뀌지 않습니다.",
                ))),
        );
        views
    }

    fn chinese(&self, context: &mut ViewContext<Self>) -> Vec<View> {
        let w = &self.words;
        let chinese = &self.model.config().chinese;
        let mut views = vec![
            paragraph(w.t(
                "병음을 치면 후보가 바로 나옵니다. Space는 강조된 후보를, 숫자 키는 그 번호의 후보를 고르고, Enter는 친 글자를 그대로 넣습니다. 성조는 치지 않으며 ü는 v로 칩니다.",
            )),
            ToggleSwitch::new()
                .is_on(chinese.learning)
                .on_toggled(context.callback(Message::ChineseLearning))
                .automation_name(w.t("마지막으로 고른 후보를 첫 후보로 기억하기"))
                .slot(ToggleSwitchSlot::Header, w.t("변환 학습:")),
            paragraph(w.t(
                "같은 병음에서 고른 후보만 이 기기에 저장합니다. 외부로 전송하지 않습니다.",
            )),
            label(w.t("학습 기록:")),
            Button::new()
                .on_click(context.callback(|()| Message::AskClearLearning))
                .content(w.t("기록 지우기")),
        ];
        let advanced = vec![
            ComboBox::new()
                .items_source(CHINESE_PUNCTUATION_STYLES.iter().map(|(_, text)| w.t(text)))
                .selected_index(
                    CHINESE_PUNCTUATION_STYLES
                        .iter()
                        .position(|(s, _)| *s == chinese.punctuation_style),
                )
                .on_selection_changed(context.callback(Message::ChinesePunctuationStyle))
                .min_width(240.0)
                .slot(ComboBoxSlot::Header, w.t("문장부호 스타일:")),
        ];
        views.push(self.advanced_section(Page::Chinese, context, advanced));
        views.push(
            ContentDialog::new()
                .is_open(self.confirming_clear_learning == Some(Page::Chinese))
                .title(w.t("중국어 학습 기록을 지울까요?"))
                .primary_button_text(w.t("확인"))
                .close_button_text(w.t("취소"))
                .on_closed(context.callback(Message::ClearLearning))
                .content(paragraph(w.t(
                    "이 기기에 저장된 중국어 후보 학습 기록(간체와 번체)을 삭제합니다. 설정 파일과 사전은 바뀌지 않습니다.",
                ))),
        );
        views
    }

    fn appearance(&self, context: &mut ViewContext<Self>) -> Vec<View> {
        let w = &self.words;
        let appearance = &self.model.config().appearance;
        let mut views = vec![
            ToggleSwitch::new()
                .is_on(appearance.indicator_box)
                .on_toggled(context.callback(Message::IndicatorBox))
                .slot(
                    ToggleSwitchSlot::Header,
                    w.t("언어를 바꿀 때 커서 옆에 상자로 알려 주기"),
                ),
            NumberBox::new()
                .minimum(0.1)
                .maximum(10.0)
                .value(f64::from(appearance.indicator_ms) / 1000.0)
                .is_enabled(appearance.indicator_box)
                .on_value_changed(context.callback(Message::IndicatorSeconds))
                .automation_name(w.t("표시 시간 (초)"))
                .slot(NumberBoxSlot::Header, w.t("표시 시간 (초)")),
            paragraph(w.t(
                "입력창을 누르거나 창을 옮길 때는 표시하지 않고, 사용자가 언어를 바꿀 때만 잠깐 나타납니다.",
            )),
            ComboBox::new()
                .items_source(THEME_MODES.iter().map(|(_, text)| w.t(text)))
                .selected_index(
                    THEME_MODES
                        .iter()
                        .position(|(m, _)| *m == appearance.theme),
                )
                .on_selection_changed(context.callback(Message::ThemeMode))
                .min_width(240.0)
                .slot(ComboBoxSlot::Header, w.t("테마:")),
            paragraph(w.t("후보 창과 상태 표시 상자에 적용됩니다.")),
        ];

        let advanced = vec![
            NumberBox::new()
                .minimum(5.0)
                .maximum(9.0)
                .value(appearance.clamped_page_size() as f64)
                .on_value_changed(context.callback(Message::CandidatePageSize))
                .automation_name(w.t("한 페이지 후보 수:"))
                .slot(NumberBoxSlot::Header, w.t("한 페이지 후보 수:")),
            ComboBox::new()
                .items_source(UI_SCALES.iter().map(|(_, text)| w.t(text)))
                .selected_index(
                    UI_SCALES
                        .iter()
                        .position(|(s, _)| *s == appearance.candidate_scale),
                )
                .on_selection_changed(context.callback(Message::CandidateScale))
                .min_width(240.0)
                .slot(ComboBoxSlot::Header, w.t("후보 창 크기:")),
            ComboBox::new()
                .items_source(UI_SCALES.iter().map(|(_, text)| w.t(text)))
                .selected_index(
                    UI_SCALES
                        .iter()
                        .position(|(s, _)| *s == appearance.indicator_size),
                )
                .on_selection_changed(context.callback(Message::IndicatorSize))
                .min_width(240.0)
                .slot(ComboBoxSlot::Header, w.t("상태 표시 크기:")),
            ToggleSwitch::new()
                .is_on(appearance.hide_indicator_on_type)
                .is_enabled(appearance.indicator_box)
                .on_toggled(context.callback(Message::HideIndicatorOnType))
                .automation_name(w.t("글자를 입력하기 시작하면 상태 표시 상자를 바로 숨기기"))
                .slot(ToggleSwitchSlot::Header, w.t("입력 시작 시 숨기기:")),
        ];
        views.push(self.advanced_section(Page::Appearance, context, advanced));
        views
    }
}
