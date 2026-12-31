//! The QObject the QML pages talk to. It owns the [`Model`], turns the
//! model's state into properties (so bindings update), and reports what
//! happened after each action in `resultKind` / `resultDetail`.

use crate::activation::{Activation, Failure as ActivationFailure};
use crate::model::{
    Failure, FailureKind, Model, backspace_from_code, chinese_punctuation_from_code,
    initial_language_from_code, japanese_kana_mode_from_code, japanese_punctuation_from_code,
    language_from_code, switch_mode_from_code, theme_mode_from_code, toggle_key_from_code,
    ui_language_from_code, ui_scale_from_code,
};
use crate::view::{ActivationView, View, failure_code};
use core::pin::Pin;
use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;
use std::path::PathBuf;

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        #[qproperty(QString, activation_state, cxx_name = "activationState")]
        #[qproperty(QString, activation_current, cxx_name = "activationCurrent")]
        #[qproperty(bool, activation_can_undo, cxx_name = "activationCanUndo")]
        #[qproperty(QString, activation_undo_name, cxx_name = "activationUndoName")]
        #[qproperty(QString, activation_file, cxx_name = "activationFile")]
        #[qproperty(QString, ui_language, cxx_name = "uiLanguage")]
        #[qproperty(bool, debug_key_log, cxx_name = "debugKeyLog")]
        #[qproperty(QString, languages)]
        #[qproperty(bool, languages_follow_system, cxx_name = "languagesFollowSystem")]
        #[qproperty(QString, initial_language, cxx_name = "initialLanguage")]
        #[qproperty(QString, toggle_key, cxx_name = "toggleKey")]
        #[qproperty(bool, right_ctrl_hanja, cxx_name = "rightCtrlHanja")]
        #[qproperty(bool, shift_space_toggle, cxx_name = "shiftSpaceToggle")]
        #[qproperty(bool, ctrl_space_toggle, cxx_name = "ctrlSpaceToggle")]
        #[qproperty(bool, caps_lock_toggle, cxx_name = "capsLockToggle")]
        #[qproperty(bool, f9_hanja, cxx_name = "f9Hanja")]
        #[qproperty(QString, switch_mode, cxx_name = "switchMode")]
        #[qproperty(QString, backspace)]
        #[qproperty(bool, korean_consonant_symbols, cxx_name = "koreanConsonantSymbols")]
        #[qproperty(bool, japanese_learning, cxx_name = "japaneseLearning")]
        #[qproperty(QString, japanese_kana_mode, cxx_name = "japaneseKanaMode")]
        #[qproperty(
            QString,
            japanese_punctuation_style,
            cxx_name = "japanesePunctuationStyle"
        )]
        #[qproperty(
            bool,
            japanese_commit_punctuation,
            cxx_name = "japaneseCommitPunctuation"
        )]
        #[qproperty(
            bool,
            japanese_quick_conversion_keys,
            cxx_name = "japaneseQuickConversionKeys"
        )]
        #[qproperty(bool, chinese_learning, cxx_name = "chineseLearning")]
        #[qproperty(
            QString,
            chinese_punctuation_style,
            cxx_name = "chinesePunctuationStyle"
        )]
        #[qproperty(bool, indicator_box, cxx_name = "indicatorBox")]
        #[qproperty(i32, indicator_ms, cxx_name = "indicatorMs")]
        #[qproperty(QString, theme_mode, cxx_name = "themeMode")]
        #[qproperty(i32, candidate_page_size, cxx_name = "candidatePageSize")]
        #[qproperty(QString, candidate_scale, cxx_name = "candidateScale")]
        #[qproperty(QString, indicator_size, cxx_name = "indicatorSize")]
        #[qproperty(bool, hide_indicator_on_type, cxx_name = "hideIndicatorOnType")]
        #[qproperty(bool, clipboard_enabled, cxx_name = "clipboardEnabled")]
        #[qproperty(i32, clipboard_max_items, cxx_name = "clipboardMaxItems")]
        #[qproperty(
            bool,
            clipboard_exclude_password_hints,
            cxx_name = "clipboardExcludePasswordHints"
        )]
        #[qproperty(QString, problem_kind, cxx_name = "problemKind")]
        #[qproperty(QString, problem_detail, cxx_name = "problemDetail")]
        #[qproperty(QString, result_kind, cxx_name = "resultKind")]
        #[qproperty(QString, result_detail, cxx_name = "resultDetail")]
        #[qproperty(QString, dictionary_state, cxx_name = "dictionaryState")]
        #[qproperty(QString, dictionary_detail, cxx_name = "dictionaryDetail")]
        #[qproperty(QString, chinese_dictionary_state, cxx_name = "chineseDictionaryState")]
        #[qproperty(
            QString,
            chinese_dictionary_detail,
            cxx_name = "chineseDictionaryDetail"
        )]
        #[qproperty(QString, missing_fonts, cxx_name = "missingFonts")]
        #[qproperty(QString, config_path, cxx_name = "configPath")]
        #[qproperty(QString, log_path, cxx_name = "logPath")]
        #[qproperty(QString, default_backup_path, cxx_name = "defaultBackupPath")]
        type EasimeSettings = super::EasimeSettingsRust;

        #[qinvokable]
        #[cxx_name = "applyUiLanguage"]
        fn apply_ui_language(self: Pin<&mut EasimeSettings>, code: &QString);

        #[qinvokable]
        #[cxx_name = "applyDebugKeyLog"]
        fn apply_debug_key_log(self: Pin<&mut EasimeSettings>, enabled: bool);

        #[qinvokable]
        #[cxx_name = "setLanguageEnabled"]
        fn set_language_enabled(self: Pin<&mut EasimeSettings>, code: &QString, enabled: bool);

        #[qinvokable]
        #[cxx_name = "moveLanguage"]
        fn move_language(self: Pin<&mut EasimeSettings>, code: &QString, up: bool);

        #[qinvokable]
        #[cxx_name = "applyInitialLanguage"]
        fn apply_initial_language(self: Pin<&mut EasimeSettings>, code: &QString);

        #[qinvokable]
        #[cxx_name = "applyToggleKey"]
        fn set_toggle_key_code(self: Pin<&mut EasimeSettings>, code: &QString);

        #[qinvokable]
        #[cxx_name = "applyRightCtrlHanja"]
        fn apply_right_ctrl_hanja(self: Pin<&mut EasimeSettings>, enabled: bool);

        #[qinvokable]
        #[cxx_name = "applyShiftSpaceToggle"]
        fn apply_shift_space_toggle(self: Pin<&mut EasimeSettings>, enabled: bool);

        #[qinvokable]
        #[cxx_name = "applyCtrlSpaceToggle"]
        fn apply_ctrl_space_toggle(self: Pin<&mut EasimeSettings>, enabled: bool);

        #[qinvokable]
        #[cxx_name = "applyCapsLockToggle"]
        fn apply_caps_lock_toggle(self: Pin<&mut EasimeSettings>, enabled: bool);

        #[qinvokable]
        #[cxx_name = "applyF9Hanja"]
        fn apply_f9_hanja(self: Pin<&mut EasimeSettings>, enabled: bool);

        #[qinvokable]
        #[cxx_name = "applySwitchMode"]
        fn set_switch_mode_code(self: Pin<&mut EasimeSettings>, code: &QString);

        #[qinvokable]
        #[cxx_name = "applyBackspace"]
        fn set_backspace_code(self: Pin<&mut EasimeSettings>, code: &QString);

        #[qinvokable]
        #[cxx_name = "applyKoreanConsonantSymbols"]
        fn apply_korean_consonant_symbols(self: Pin<&mut EasimeSettings>, enabled: bool);

        #[qinvokable]
        #[cxx_name = "applyJapaneseLearning"]
        fn set_japanese_learning_enabled(self: Pin<&mut EasimeSettings>, enabled: bool);

        #[qinvokable]
        #[cxx_name = "applyJapaneseKanaMode"]
        fn apply_japanese_kana_mode(self: Pin<&mut EasimeSettings>, code: &QString);

        #[qinvokable]
        #[cxx_name = "applyJapanesePunctuationStyle"]
        fn apply_japanese_punctuation_style(self: Pin<&mut EasimeSettings>, code: &QString);

        #[qinvokable]
        #[cxx_name = "applyJapaneseCommitPunctuation"]
        fn apply_japanese_commit_punctuation(self: Pin<&mut EasimeSettings>, enabled: bool);

        #[qinvokable]
        #[cxx_name = "applyJapaneseQuickConversionKeys"]
        fn apply_japanese_quick_conversion_keys(self: Pin<&mut EasimeSettings>, enabled: bool);

        #[qinvokable]
        #[cxx_name = "clearJapaneseLearning"]
        fn clear_japanese_learning(self: Pin<&mut EasimeSettings>);

        #[qinvokable]
        #[cxx_name = "applyChineseLearning"]
        fn apply_chinese_learning(self: Pin<&mut EasimeSettings>, enabled: bool);

        #[qinvokable]
        #[cxx_name = "applyChinesePunctuationStyle"]
        fn apply_chinese_punctuation_style(self: Pin<&mut EasimeSettings>, code: &QString);

        #[qinvokable]
        #[cxx_name = "clearChineseLearning"]
        fn clear_chinese_learning(self: Pin<&mut EasimeSettings>);

        #[qinvokable]
        #[cxx_name = "applyIndicatorBox"]
        fn apply_chinese_learning(self: Pin<&mut Self>, enabled: bool) {
            self.run(|model| {
                model.set_chinese_learning(enabled)?;
                Ok(Outcome::Done("saved", String::new()))
            });
        }

        fn apply_chinese_punctuation_style(self: Pin<&mut Self>, code: &QString) {
            let style = chinese_punctuation_from_code(&code.to_string());
            self.run(|model| {
                model.set_chinese_punctuation_style(style.ok_or_else(invalid)?)?;
                Ok(Outcome::Done("saved", String::new()))
            });
        }

        fn clear_chinese_learning(self: Pin<&mut Self>) {
            self.run(|_| {
                let removed =
                    Model::clear_chinese_learning(easime_config::learning_path().as_deref())?;
                Ok(Outcome::Done(
                    if removed {
                        "chinese_learning_cleared"
                    } else {
                        "chinese_learning_empty"
                    },
                    String::new(),
                ))
            });
        }

        fn set_indicator_box_shown(self: Pin<&mut EasimeSettings>, shown: bool);

        #[qinvokable]
        #[cxx_name = "applyIndicatorMs"]
        fn set_indicator_milliseconds(self: Pin<&mut EasimeSettings>, milliseconds: i32);

        #[qinvokable]
        #[cxx_name = "applyThemeMode"]
        fn apply_theme_mode(self: Pin<&mut EasimeSettings>, code: &QString);

        #[qinvokable]
        #[cxx_name = "applyCandidatePageSize"]
        fn apply_candidate_page_size(self: Pin<&mut EasimeSettings>, size: i32);

        #[qinvokable]
        #[cxx_name = "applyCandidateScale"]
        fn apply_candidate_scale(self: Pin<&mut EasimeSettings>, code: &QString);

        #[qinvokable]
        #[cxx_name = "applyIndicatorSize"]
        fn apply_indicator_size(self: Pin<&mut EasimeSettings>, code: &QString);

        #[qinvokable]
        #[cxx_name = "applyHideIndicatorOnType"]
        fn apply_hide_indicator_on_type(self: Pin<&mut EasimeSettings>, hide: bool);

        #[qinvokable]
        #[cxx_name = "applyClipboardEnabled"]
        fn apply_clipboard_enabled(self: Pin<&mut EasimeSettings>, enabled: bool);

        #[qinvokable]
        #[cxx_name = "applyClipboardMaxItems"]
        fn apply_clipboard_max_items(self: Pin<&mut EasimeSettings>, max_items: i32);

        #[qinvokable]
        #[cxx_name = "applyClipboardExcludePasswordHints"]
        fn apply_clipboard_exclude_password_hints(self: Pin<&mut EasimeSettings>, exclude: bool);

        #[qinvokable]
        #[cxx_name = "exportSettings"]
        fn export_settings(self: Pin<&mut EasimeSettings>, path: &QString);

        #[qinvokable]
        #[cxx_name = "importSettings"]
        fn import_settings(self: Pin<&mut EasimeSettings>, path: &QString);

        #[qinvokable]
        #[cxx_name = "applyActivation"]
        fn apply_activation(self: Pin<&mut EasimeSettings>);

        #[qinvokable]
        #[cxx_name = "undoActivation"]
        fn undo_activation(self: Pin<&mut EasimeSettings>);

        #[qinvokable]
        #[cxx_name = "clearResult"]
        fn clear_result(self: Pin<&mut EasimeSettings>);

        #[qinvokable]
        fn reload(self: Pin<&mut EasimeSettings>);

        /// Look for the dictionaries, once (not at start: it opens the
        /// files, tens of megabytes). "Reload" looks again.
        #[qinvokable]
        #[cxx_name = "refreshDictionary"]
        fn refresh_dictionary(self: Pin<&mut EasimeSettings>);

        #[qinvokable]
        #[cxx_name = "resetToDefaults"]
        fn reset_to_defaults(self: Pin<&mut EasimeSettings>);
    }
}

pub struct EasimeSettingsRust {
    activation_state: QString,
    activation_current: QString,
    activation_can_undo: bool,
    activation_undo_name: QString,
    activation_file: QString,
    ui_language: QString,
    debug_key_log: bool,
    languages: QString,
    languages_follow_system: bool,
    initial_language: QString,
    toggle_key: QString,
    right_ctrl_hanja: bool,
    shift_space_toggle: bool,
    ctrl_space_toggle: bool,
    caps_lock_toggle: bool,
    f9_hanja: bool,
    switch_mode: QString,
    backspace: QString,
    korean_consonant_symbols: bool,
    japanese_learning: bool,
    japanese_kana_mode: QString,
    japanese_punctuation_style: QString,
    japanese_commit_punctuation: bool,
    japanese_quick_conversion_keys: bool,
    chinese_learning: bool,
    chinese_punctuation_style: QString,
    indicator_box: bool,
    indicator_ms: i32,
    theme_mode: QString,
    candidate_page_size: i32,
    candidate_scale: QString,
    indicator_size: QString,
    hide_indicator_on_type: bool,
    clipboard_enabled: bool,
    clipboard_max_items: i32,
    clipboard_exclude_password_hints: bool,
    problem_kind: QString,
    problem_detail: QString,
    result_kind: QString,
    result_detail: QString,
    dictionary_state: QString,
    dictionary_detail: QString,
    chinese_dictionary_state: QString,
    chinese_dictionary_detail: QString,
    missing_fonts: QString,
    config_path: QString,
    log_path: QString,
    default_backup_path: QString,
    model: Model,
    activation: Activation,
}

impl Default for EasimeSettingsRust {
    fn default() -> Self {
        let model = Model::open(easime_config::config_path());
        let view = View::of(&model);
        let activation = Activation::from_env(&|name| std::env::var_os(name));
        let shown = ActivationView::of(&activation);
        let path_text = |path: Option<&std::path::Path>| {
            path.map(|p| QString::from(p.to_string_lossy().as_ref()))
                .unwrap_or_default()
        };
        let default_backup = model.default_backup_path();
        Self {
            activation_state: QString::from(shown.state.as_str()),
            activation_current: QString::from(shown.current.as_str()),
            activation_can_undo: shown.can_undo,
            activation_undo_name: QString::from(shown.undo_name.as_str()),
            activation_file: QString::from(shown.file.as_str()),
            ui_language: QString::from(view.ui_language.as_str()),
            debug_key_log: view.debug_key_log,
            languages: QString::from(view.languages.as_str()),
            languages_follow_system: view.languages_follow_system,
            initial_language: QString::from(view.initial_language.as_str()),
            toggle_key: QString::from(view.toggle_key.as_str()),
            right_ctrl_hanja: view.right_ctrl_hanja,
            shift_space_toggle: view.shift_space_toggle,
            ctrl_space_toggle: view.ctrl_space_toggle,
            caps_lock_toggle: view.caps_lock_toggle,
            f9_hanja: view.f9_hanja,
            switch_mode: QString::from(view.switch_mode.as_str()),
            backspace: QString::from(view.backspace.as_str()),
            korean_consonant_symbols: view.korean_consonant_symbols,
            japanese_learning: view.japanese_learning,
            japanese_kana_mode: QString::from(view.japanese_kana_mode.as_str()),
            japanese_punctuation_style: QString::from(view.japanese_punctuation_style.as_str()),
            japanese_commit_punctuation: view.japanese_commit_punctuation,
            japanese_quick_conversion_keys: view.japanese_quick_conversion_keys,
            chinese_learning: view.chinese_learning,
            chinese_punctuation_style: QString::from(view.chinese_punctuation_style.as_str()),
            indicator_box: view.indicator_box,
            indicator_ms: view.indicator_ms,
            theme_mode: QString::from(view.theme_mode.as_str()),
            candidate_page_size: view.candidate_page_size,
            candidate_scale: QString::from(view.candidate_scale.as_str()),
            indicator_size: QString::from(view.indicator_size.as_str()),
            hide_indicator_on_type: view.hide_indicator_on_type,
            clipboard_enabled: view.clipboard_enabled,
            clipboard_max_items: view.clipboard_max_items,
            clipboard_exclude_password_hints: view.clipboard_exclude_password_hints,
            problem_kind: QString::from(view.problem_kind.as_str()),
            problem_detail: QString::from(view.problem_detail.as_str()),
            result_kind: QString::default(),
            result_detail: QString::default(),
            dictionary_state: QString::from("unknown"),
            dictionary_detail: QString::default(),
            chinese_dictionary_state: QString::from("unknown"),
            chinese_dictionary_detail: QString::default(),
            missing_fonts: QString::default(),
            config_path: path_text(model.path()),
            log_path: path_text(easime_config::log_path().as_deref()),
            default_backup_path: path_text(default_backup.as_deref()),
            model,
            activation,
        }
    }
}

/// What an action reports back to the pages.
enum Outcome {
    /// Saved (a change) or done (reload, reset, with an optional detail).
    Done(&'static str, String),
    Failed(Failure),
}

impl qobject::EasimeSettings {
    /// Run `action` on the model, show what it did, and refresh the pages.
    fn run(mut self: Pin<&mut Self>, action: impl FnOnce(&mut Model) -> Result<Outcome, Failure>) {
        // Start from a blank result: two "saved" in a row are still two changes
        // for the pages that react to them.
        self.as_mut().set_result_kind(QString::default());
        let outcome = {
            let rust = self.as_mut().rust_mut();
            let rust = rust.get_mut();
            action(&mut rust.model).unwrap_or_else(Outcome::Failed)
        };
        let (kind, detail) = match outcome {
            Outcome::Done(kind, detail) => (kind.to_owned(), detail),
            Outcome::Failed(failure) => (failure_code(failure.kind).to_owned(), failure.detail),
        };
        // The detail first: a page reads it when the kind changes.
        self.as_mut()
            .set_result_detail(QString::from(detail.as_str()));
        self.as_mut().set_result_kind(QString::from(kind.as_str()));
        self.refresh();
    }

    /// Put the model's current state into the properties.
    fn refresh(mut self: Pin<&mut Self>) {
        let view = View::of(&self.as_ref().rust().model);
        self.as_mut()
            .set_ui_language(QString::from(view.ui_language.as_str()));
        self.as_mut().set_debug_key_log(view.debug_key_log);
        self.as_mut()
            .set_languages(QString::from(view.languages.as_str()));
        self.as_mut()
            .set_languages_follow_system(view.languages_follow_system);
        self.as_mut()
            .set_initial_language(QString::from(view.initial_language.as_str()));
        self.as_mut()
            .set_toggle_key(QString::from(view.toggle_key.as_str()));
        self.as_mut().set_right_ctrl_hanja(view.right_ctrl_hanja);
        self.as_mut()
            .set_shift_space_toggle(view.shift_space_toggle);
        self.as_mut().set_ctrl_space_toggle(view.ctrl_space_toggle);
        self.as_mut().set_caps_lock_toggle(view.caps_lock_toggle);
        self.as_mut().set_f9_hanja(view.f9_hanja);
        self.as_mut()
            .set_switch_mode(QString::from(view.switch_mode.as_str()));
        self.as_mut()
            .set_backspace(QString::from(view.backspace.as_str()));
        self.as_mut()
            .set_korean_consonant_symbols(view.korean_consonant_symbols);
        self.as_mut().set_japanese_learning(view.japanese_learning);
        self.as_mut()
            .set_japanese_kana_mode(QString::from(view.japanese_kana_mode.as_str()));
        self.as_mut().set_japanese_punctuation_style(QString::from(
            view.japanese_punctuation_style.as_str(),
        ));
        self.as_mut()
            .set_japanese_commit_punctuation(view.japanese_commit_punctuation);
        self.as_mut()
            .set_japanese_quick_conversion_keys(view.japanese_quick_conversion_keys);
        self.as_mut().set_chinese_learning(view.chinese_learning);
        self.as_mut()
            .set_chinese_punctuation_style(QString::from(view.chinese_punctuation_style.as_str()));
        self.as_mut().set_indicator_box(view.indicator_box);
        self.as_mut().set_indicator_ms(view.indicator_ms);
        self.as_mut()
            .set_theme_mode(QString::from(view.theme_mode.as_str()));
        self.as_mut()
            .set_candidate_page_size(view.candidate_page_size);
        self.as_mut()
            .set_candidate_scale(QString::from(view.candidate_scale.as_str()));
        self.as_mut()
            .set_indicator_size(QString::from(view.indicator_size.as_str()));
        self.as_mut()
            .set_hide_indicator_on_type(view.hide_indicator_on_type);
        self.as_mut().set_clipboard_enabled(view.clipboard_enabled);
        self.as_mut()
            .set_clipboard_max_items(view.clipboard_max_items);
        self.as_mut()
            .set_clipboard_exclude_password_hints(view.clipboard_exclude_password_hints);
        self.as_mut()
            .set_problem_kind(QString::from(view.problem_kind.as_str()));
        self.as_mut()
            .set_problem_detail(QString::from(view.problem_detail.as_str()));
    }

    fn apply_ui_language(self: Pin<&mut Self>, code: &QString) {
        let language = ui_language_from_code(&code.to_string());
        self.run(|model| {
            model.set_ui_language(language.ok_or_else(invalid)?)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn apply_debug_key_log(self: Pin<&mut Self>, enabled: bool) {
        self.run(|model| {
            model.set_debug_key_log(enabled)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn set_language_enabled(self: Pin<&mut Self>, code: &QString, enabled: bool) {
        let language = language_from_code(&code.to_string());
        self.run(|model| {
            let language = language.ok_or_else(invalid)?;
            model.set_language_enabled(language, enabled)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn move_language(self: Pin<&mut Self>, code: &QString, up: bool) {
        let language = language_from_code(&code.to_string());
        self.run(|model| {
            let language = language.ok_or_else(invalid)?;
            model.move_language(language, up)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn apply_initial_language(self: Pin<&mut Self>, code: &QString) {
        let initial = initial_language_from_code(&code.to_string());
        self.run(|model| {
            model.set_initial_language(initial.ok_or_else(invalid)?)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn set_toggle_key_code(self: Pin<&mut Self>, code: &QString) {
        let key = toggle_key_from_code(&code.to_string());
        self.run(|model| {
            model.set_toggle_key(key.ok_or_else(invalid)?)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn apply_right_ctrl_hanja(self: Pin<&mut Self>, enabled: bool) {
        self.run(|model| {
            model.set_right_ctrl_hanja(enabled)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn apply_shift_space_toggle(self: Pin<&mut Self>, enabled: bool) {
        self.run(|model| {
            model.set_shift_space_toggle(enabled)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn apply_ctrl_space_toggle(self: Pin<&mut Self>, enabled: bool) {
        self.run(|model| {
            model.set_ctrl_space_toggle(enabled)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn apply_caps_lock_toggle(self: Pin<&mut Self>, enabled: bool) {
        self.run(|model| {
            model.set_caps_lock_toggle(enabled)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn apply_f9_hanja(self: Pin<&mut Self>, enabled: bool) {
        self.run(|model| {
            model.set_f9_hanja(enabled)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn set_switch_mode_code(self: Pin<&mut Self>, code: &QString) {
        let mode = switch_mode_from_code(&code.to_string());
        self.run(|model| {
            model.set_switch_mode(mode.ok_or_else(invalid)?)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn set_backspace_code(self: Pin<&mut Self>, code: &QString) {
        let unit = backspace_from_code(&code.to_string());
        self.run(|model| {
            model.set_backspace(unit.ok_or_else(invalid)?)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn apply_korean_consonant_symbols(self: Pin<&mut Self>, enabled: bool) {
        self.run(|model| {
            model.set_korean_consonant_symbols(enabled)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn set_japanese_learning_enabled(self: Pin<&mut Self>, enabled: bool) {
        self.run(|model| {
            model.set_japanese_learning(enabled)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn apply_japanese_kana_mode(self: Pin<&mut Self>, code: &QString) {
        let mode = japanese_kana_mode_from_code(&code.to_string());
        self.run(|model| {
            model.set_japanese_kana_mode(mode.ok_or_else(invalid)?)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn apply_japanese_punctuation_style(self: Pin<&mut Self>, code: &QString) {
        let style = japanese_punctuation_from_code(&code.to_string());
        self.run(|model| {
            model.set_japanese_punctuation_style(style.ok_or_else(invalid)?)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn apply_japanese_commit_punctuation(self: Pin<&mut Self>, enabled: bool) {
        self.run(|model| {
            model.set_japanese_commit_punctuation(enabled)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn apply_japanese_quick_conversion_keys(self: Pin<&mut Self>, enabled: bool) {
        self.run(|model| {
            model.set_japanese_quick_conversion_keys(enabled)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn clear_japanese_learning(self: Pin<&mut Self>) {
        self.run(|_| {
            let removed =
                Model::clear_japanese_learning(easime_config::learning_path().as_deref())?;
            Ok(Outcome::Done(
                if removed {
                    "learning_cleared"
                } else {
                    "learning_empty"
                },
                String::new(),
            ))
        });
    }

    fn set_indicator_box_shown(self: Pin<&mut Self>, shown: bool) {
        self.run(|model| {
            model.set_indicator_box(shown)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn set_indicator_milliseconds(self: Pin<&mut Self>, milliseconds: i32) {
        self.run(|model| {
            let milliseconds = u32::try_from(milliseconds).map_err(|_| invalid())?;
            model.set_indicator_ms(milliseconds)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn apply_theme_mode(self: Pin<&mut Self>, code: &QString) {
        let mode = theme_mode_from_code(&code.to_string());
        self.run(|model| {
            model.set_theme(mode.ok_or_else(invalid)?)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn apply_candidate_page_size(self: Pin<&mut Self>, size: i32) {
        self.run(|model| {
            let size = u8::try_from(size).map_err(|_| invalid())?;
            model.set_candidate_page_size(size)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn apply_candidate_scale(self: Pin<&mut Self>, code: &QString) {
        let scale = ui_scale_from_code(&code.to_string());
        self.run(|model| {
            model.set_candidate_scale(scale.ok_or_else(invalid)?)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn apply_indicator_size(self: Pin<&mut Self>, code: &QString) {
        let scale = ui_scale_from_code(&code.to_string());
        self.run(|model| {
            model.set_indicator_size(scale.ok_or_else(invalid)?)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn apply_hide_indicator_on_type(self: Pin<&mut Self>, hide: bool) {
        self.run(|model| {
            model.set_hide_indicator_on_type(hide)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn apply_clipboard_enabled(self: Pin<&mut Self>, enabled: bool) {
        self.run(|model| {
            model.set_clipboard_enabled(enabled)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn apply_clipboard_max_items(self: Pin<&mut Self>, max_items: i32) {
        self.run(|model| {
            let max_items = u16::try_from(max_items).map_err(|_| invalid())?;
            model.set_clipboard_max_items(max_items)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn apply_clipboard_exclude_password_hints(self: Pin<&mut Self>, exclude: bool) {
        self.run(|model| {
            model.set_clipboard_exclude_password_hints(exclude)?;
            Ok(Outcome::Done("saved", String::new()))
        });
    }

    fn export_settings(self: Pin<&mut Self>, path: &QString) {
        let target = PathBuf::from(path.to_string().trim());
        self.run(|model| {
            model.export_to(&target)?;
            Ok(Outcome::Done("exported", target.display().to_string()))
        });
    }

    fn import_settings(self: Pin<&mut Self>, path: &QString) {
        let source = PathBuf::from(path.to_string().trim());
        self.run(|model| {
            let backup = model.import_from(&source)?;
            let detail = backup
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            Ok(Outcome::Done("imported", detail))
        });
    }

    /// Show the state of the input method selection again.
    fn refresh_activation(mut self: Pin<&mut Self>) {
        let view = ActivationView::of(&self.as_ref().rust().activation);
        self.as_mut()
            .set_activation_state(QString::from(view.state.as_str()));
        self.as_mut()
            .set_activation_current(QString::from(view.current.as_str()));
        self.as_mut().set_activation_can_undo(view.can_undo);
        self.as_mut()
            .set_activation_undo_name(QString::from(view.undo_name.as_str()));
        self.as_mut()
            .set_activation_file(QString::from(view.file.as_str()));
    }

    /// Run an input method change, report it like any other action, and show
    /// the new state.
    fn run_activation(
        mut self: Pin<&mut Self>,
        done: &'static str,
        action: impl FnOnce(&Activation) -> Result<(), ActivationFailure>,
    ) {
        self.as_mut().set_result_kind(QString::default());
        let outcome = action(&self.as_ref().rust().activation);
        let (kind, detail) = match outcome {
            Ok(()) => (done.to_owned(), String::new()),
            Err(ActivationFailure::Changed) => (
                failure_code(FailureKind::ActivationChanged).to_owned(),
                String::new(),
            ),
            Err(ActivationFailure::NotPossible) => {
                (failure_code(FailureKind::Invalid).to_owned(), String::new())
            }
            Err(ActivationFailure::Io(detail)) => {
                (failure_code(FailureKind::WriteFailed).to_owned(), detail)
            }
        };
        self.as_mut()
            .set_result_detail(QString::from(detail.as_str()));
        self.as_mut().set_result_kind(QString::from(kind.as_str()));
        self.refresh_activation();
    }

    fn apply_activation(self: Pin<&mut Self>) {
        self.run_activation("activated", Activation::activate);
    }

    fn undo_activation(self: Pin<&mut Self>) {
        self.run_activation("deactivated", Activation::undo);
    }

    /// Forget what the last action reported, for example when the user moves
    /// to another page: "saved" belongs to the page where it was saved.
    fn clear_result(mut self: Pin<&mut Self>) {
        self.as_mut().set_result_kind(QString::default());
        self.as_mut().set_result_detail(QString::default());
    }

    fn refresh_dictionary(mut self: Pin<&mut Self>) {
        // The page asks each time it opens; reading the files again each time
        // would make switching pages stall.
        if self.dictionary_state().to_string() != "unknown" {
            return;
        }
        let state = crate::dictionary::inspect_installed();
        self.as_mut()
            .set_dictionary_detail(QString::from(state.detail().as_str()));
        self.as_mut()
            .set_dictionary_state(QString::from(state.code()));
        use crate::dictionary::{Script, inspect_installed_chinese};
        let state = inspect_installed_chinese(&[Script::Simplified, Script::Traditional]);
        self.as_mut()
            .set_chinese_dictionary_detail(QString::from(state.detail().as_str()));
        self.as_mut()
            .set_chinese_dictionary_state(QString::from(state.code()));
        let missing = crate::fonts::missing_languages();
        self.as_mut()
            .set_missing_fonts(QString::from(missing.as_str()));
    }

    fn reload(mut self: Pin<&mut Self>) {
        self.as_mut().run(|model| {
            model.reload();
            Ok(Outcome::Done("reloaded", String::new()))
        });
        // "Reload" also looks for the dictionary again (it may have been
        // installed while the window was open).
        self.as_mut().set_dictionary_state(QString::from("unknown"));
        self.refresh_dictionary();
    }

    fn reset_to_defaults(self: Pin<&mut Self>) {
        self.run(|model| {
            let backup = model.reset_to_defaults()?;
            let detail = backup
                .map(|path| path.to_string_lossy().into_owned())
                .unwrap_or_default();
            Ok(Outcome::Done("reset", detail))
        });
    }
}

fn invalid() -> Failure {
    Failure {
        kind: crate::model::FailureKind::Invalid,
        detail: String::new(),
    }
}
