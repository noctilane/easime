//! The engines for the enabled languages and the rules around them.
//!
//! One [`Session`] is what "the input method is running" means: it knows which
//! language is active, gives a key to that language's engine, and keeps text
//! from being lost when the language, the settings or the focus change. A
//! frontend creates one, feeds it keys and shows what comes back.

use crate::dictionary::Dictionaries;
use easime_config::{
    BackspaceUnit, Chinese, ChinesePunctuationStyle, Config, InitialLanguage, Japanese,
    JapaneseKanaMode, JapanesePunctuationStyle, Korean,
};
use engine_chinese::{ChineseEngine, Script};
use engine_hangul::{BackspaceMode, HangulEngine};
use engine_japanese::{JapaneseEngine, KanaMode, PunctuationStyle};
use ime_core::{
    CandidateList, CandidateNotice, EngineOutput, InputEngine, Key, KeyEvent, Language,
    LanguageSwitcher,
};
use std::collections::HashMap;

/// Where a session reports what it did (the frontend's own log).
pub type LogFn = Box<dyn Fn(&str) + Send>;

pub struct Session {
    engines: HashMap<Language, Box<dyn InputEngine>>,
    /// Which language is active and what the switch key moves to next.
    switcher: LanguageSwitcher,
    /// Kept for engines built when the settings change.
    dictionaries: Dictionaries,
    /// The languages that match the system language, read once: it cannot
    /// change while the process runs.
    system: Vec<Language>,
    /// The engine-relevant choices currently active, so reloading appearance or
    /// shortcut settings keeps text in progress untouched.
    applied_languages: Vec<Language>,
    applied_korean: Korean,
    applied_japanese: Japanese,
    applied_chinese: Chinese,
    applied_page_size: usize,
    /// Where Japanese choices are remembered; the Chinese files are next to it.
    learning_path: Option<std::path::PathBuf>,
    /// Candidate list from the active engine's latest output, if any.
    candidates: Option<CandidateList>,
    /// Active one-time notice for the current conversion or failed lookup.
    notice: Option<CandidateNotice>,
    log: LogFn,
}

impl Session {
    /// A session for `config`. Languages the user has not chosen follow the
    /// system language (`easime_config::system_languages`).
    pub fn new(config: &Config, dictionaries: Dictionaries, log: LogFn) -> Self {
        Self::with_system_languages_and_learning(
            config,
            dictionaries,
            log,
            &easime_config::system_languages(),
            easime_config::learning_path(),
        )
    }

    /// Like [`Session::new`], with the languages that match the system language
    /// given instead of read from the environment (tests).
    pub fn with_system_languages(
        config: &Config,
        dictionaries: Dictionaries,
        log: LogFn,
        system: &[Language],
    ) -> Self {
        Self::with_system_languages_and_learning(config, dictionaries, log, system, None)
    }

    /// Like [`Session::with_system_languages`], with an explicit local path for
    /// Japanese candidate learning (Chinese learning goes next to it, see
    /// [`easime_config::chinese_learning_path`]).
    pub fn with_system_languages_and_learning(
        config: &Config,
        mut dictionaries: Dictionaries,
        log: LogFn,
        system: &[Language],
        learning_path: Option<std::path::PathBuf>,
    ) -> Self {
        let applied_languages = config.languages.resolved(system);
        let applied_korean = config.korean.clone();
        let applied_japanese = config.japanese.clone();
        let applied_chinese = config.chinese.clone();
        let applied_page_size = config.appearance.clamped_page_size();
        let (engines, mut switcher) = build_engines(
            config,
            &mut dictionaries,
            learning_path.as_deref(),
            &*log,
            &applied_languages,
        );
        if config.languages.initial == InitialLanguage::English {
            switcher.select(Language::English);
        }
        Self {
            engines,
            switcher,
            dictionaries,
            system: system.to_vec(),
            applied_languages,
            applied_korean,
            applied_japanese,
            applied_chinese,
            applied_page_size,
            learning_path,
            candidates: None,
            notice: None,
            log,
        }
    }

    /// Switch to new settings while running. If only non-engine settings
    /// (such as appearance or shortcuts) or the switch mode changed, returns
    /// `None` without disturbing any composition in progress. Otherwise the
    /// text in progress is finished first (returned as `Some(...)`) and the
    /// current language is kept if it is still enabled.
    #[must_use = "the text in progress has to be committed"]
    pub fn apply_config(&mut self, config: &Config) -> Option<String> {
        let resolved = config.languages.resolved(&self.system);
        let page_size = config.appearance.clamped_page_size();
        if resolved == self.applied_languages
            && config.korean == self.applied_korean
            && config.japanese == self.applied_japanese
            && config.chinese == self.applied_chinese
            && page_size == self.applied_page_size
        {
            self.switcher.set_mode(config.languages.switch);
            return None;
        }
        let leftover = self.flush();
        let previous = self.switcher.current();
        let last = self.switcher.last();
        let (engines, mut switcher) = build_engines(
            config,
            &mut self.dictionaries,
            self.learning_path.as_deref(),
            &*self.log,
            &resolved,
        );
        if let Some(last) = last {
            switcher.remember(last);
        }
        switcher.select(previous);
        self.engines = engines;
        self.switcher = switcher;
        self.applied_languages = resolved;
        self.applied_korean = config.korean.clone();
        self.applied_japanese = config.japanese.clone();
        self.applied_chinese = config.chinese.clone();
        self.applied_page_size = page_size;
        Some(leftover)
    }

    /// The active language.
    pub fn language(&self) -> Language {
        self.switcher.current()
    }

    /// The non-English language that toggling from English returns to, if any.
    pub fn last_language(&self) -> Option<Language> {
        self.switcher.last()
    }

    /// Remember `language` as the last non-English language without switching.
    pub fn remember_last(&mut self, language: Language) {
        self.switcher.remember(language);
    }

    /// The languages the switch key cycles through, English first.
    pub fn cycle(&self) -> &[Language] {
        self.switcher.languages()
    }

    /// The engine of the active language, or `None` for English.
    pub fn engine(&mut self) -> Option<&mut (dyn InputEngine + 'static)> {
        let language = self.switcher.current();
        self.engines.get_mut(&language).map(|e| e.as_mut())
    }

    /// Whether the active language's engine has anything to do with this key
    /// (see [`InputEngine::wants_key`]), without changing anything. English
    /// never does.
    pub fn wants_key(&self, event: KeyEvent) -> bool {
        self.engines
            .get(&self.switcher.current())
            .is_some_and(|engine| engine.wants_key(event))
    }

    /// Whether the active language's engine would keep this key from the
    /// application (see [`InputEngine::takes_key`]), without changing
    /// anything. English never does.
    pub fn takes_key(&self, event: KeyEvent) -> bool {
        self.engines
            .get(&self.switcher.current())
            .is_some_and(|engine| engine.takes_key(event))
    }

    /// Give a key to the active language. `None` means English: nothing is
    /// composed and the application gets the key untouched.
    pub fn process_key(&mut self, event: KeyEvent) -> Option<EngineOutput> {
        let output = self.engine().map(|engine| engine.process_key(event));
        self.took(output)
    }

    /// [`Session::process_key`] for a place that has no candidate window, such
    /// as the search box of the clipboard list. Candidates that are only seen
    /// in a window (those offered while typing, and Hanja) are withdrawn there
    /// and the text stays. A Japanese conversion goes on: its choice stands in
    /// the text itself.
    pub fn process_key_without_window(&mut self, event: KeyEvent) -> Option<EngineOutput> {
        let output = self.process_key(event)?;
        if !self
            .candidates
            .as_ref()
            .is_some_and(|list| list.while_typing || list.reading.is_empty())
        {
            return Some(output);
        }
        Some(self.without_candidates(output))
    }

    /// The candidates of `output`, the engine's last answer, cannot be shown:
    /// take the conversion back, so that nothing is chosen that the user could
    /// not see. The text `output` finishes stays.
    pub fn without_candidates(&mut self, output: EngineOutput) -> EngineOutput {
        match self.cancel_conversion() {
            Some(letters) => EngineOutput {
                commit: output.commit + &letters.commit,
                handled: output.handled,
                ..letters
            },
            None => output,
        }
    }

    /// Keep track of the candidates and the notice of an engine's `output`.
    fn took(&mut self, output: Option<EngineOutput>) -> Option<EngineOutput> {
        let was_converting = self.candidates.is_some();
        self.candidates = output.as_ref().and_then(|o| o.candidates.clone());
        self.notice = match output.as_ref() {
            Some(o) if o.notice.is_some() => o.notice,
            Some(o) if o.candidates.is_some() && was_converting => self.notice,
            _ => None,
        };
        output
    }

    /// Finish the text in progress and return it for committing.
    pub fn flush(&mut self) -> String {
        self.candidates = None;
        self.notice = None;
        self.engine().map(|e| e.flush()).unwrap_or_default()
    }

    /// Forget everything in progress, in every language (a new text field got
    /// focus).
    pub fn reset(&mut self) {
        self.candidates = None;
        self.notice = None;
        for engine in self.engines.values_mut() {
            engine.reset();
        }
    }

    /// The active candidate list, if the current engine is offering choices.
    pub fn candidates(&self) -> Option<&CandidateList> {
        self.candidates.as_ref()
    }

    /// Active one-time notice to display alongside candidates or by itself.
    pub fn notice(&self) -> Option<CandidateNotice> {
        self.notice
    }

    /// Move the active candidate selection to zero-based `index` without
    /// committing, keeping engine and session state synchronized via synthesized
    /// navigation keys. Returns `None` when no candidates are active, `index`
    /// is out of range, or `index` is already selected.
    pub fn move_candidate_to(&mut self, index: usize) -> Option<EngineOutput> {
        let (selected, count) = self
            .candidates
            .as_ref()
            .map(|list| (list.selected, list.items.len()))?;
        if index >= count || index == selected {
            return None;
        }
        let forward = (index + count - selected) % count;
        let backward = (selected + count - index) % count;
        let key = if forward <= backward {
            Key::Down
        } else {
            Key::Up
        };
        let mut last = None;
        for _ in 0..(count + 2) {
            let output = self.process_key(KeyEvent::new(key))?;
            let current = output.candidates.as_ref()?.selected;
            last = Some(output);
            if current == index {
                return last;
            }
        }
        last
    }

    /// Commit the candidate at zero-based `index` (moving selection first if
    /// needed). Returns `None` when no candidates are active or `index` is
    /// out of range.
    pub fn choose_candidate(&mut self, index: usize) -> Option<EngineOutput> {
        let count = self.candidates.as_ref().map(|list| list.items.len())?;
        if index >= count {
            return None;
        }
        let _ = self.move_candidate_to(index);
        if self
            .candidates
            .as_ref()
            .is_some_and(|list| list.selected == index)
        {
            self.commit_candidate()
        } else {
            None
        }
    }

    /// Take the currently selected candidate, as its key does: Enter, or Space
    /// where candidates are offered while typing. (Chinese can go on composing
    /// after it: the candidate may be for the first letters only.)
    pub fn commit_candidate(&mut self) -> Option<EngineOutput> {
        let key = if self.candidates.as_ref()?.while_typing {
            Key::Space
        } else {
            Key::Enter
        };
        self.process_key(KeyEvent::new(key))
    }

    /// Jump one candidate page forward (`PageDown`) or backward (`PageUp`).
    pub fn turn_candidate_page(&mut self, forward: bool) -> Option<EngineOutput> {
        self.candidates.as_ref()?;
        let key = if forward { Key::PageDown } else { Key::PageUp };
        self.process_key(KeyEvent::new(key))
    }

    /// What the plain switch key does: go between English and the language
    /// last typed in, or to the next language of the cycle, as the settings say
    /// ([`ime_core::SwitchMode`]). The text in progress is finished first and
    /// returned for committing, so nothing is lost or typed in the wrong
    /// language.
    #[must_use = "the text in progress has to be committed"]
    pub fn switch_language(&mut self) -> (String, Language) {
        let leftover = self.flush();
        let language = self.switcher.toggle();
        (leftover, language)
    }

    /// Move to the next language of the cycle whatever the settings say (Shift
    /// with the switch key). The text in progress is finished first and
    /// returned for committing.
    #[must_use = "the text in progress has to be committed"]
    pub fn next_language(&mut self) -> (String, Language) {
        let leftover = self.flush();
        let language = self.switcher.advance();
        (leftover, language)
    }

    /// Move to `language` (the user chose it, for example from the tray menu).
    /// The text in progress is finished first and returned for committing.
    /// `None` if nothing changed: it is already the active language, or it is
    /// not one of the cycle.
    #[must_use = "the text in progress has to be committed"]
    pub fn select_language(&mut self, language: Language) -> Option<(String, Language)> {
        if self.switcher.current() == language || !self.switcher.languages().contains(&language) {
            return None;
        }
        let leftover = self.flush();
        self.switcher.select(language);
        Some((leftover, language))
    }

    /// The candidate list could not be shown, and a selection the user cannot
    /// see must never be made: take the conversion back and keep what was
    /// typed ([`InputEngine::withdraw_candidates`]). The result replaces the
    /// output that carried the candidates. `None` if there are none.
    pub fn cancel_conversion(&mut self) -> Option<EngineOutput> {
        self.candidates.as_ref()?;
        let output = self.engine().map(InputEngine::withdraw_candidates);
        self.took(output)
    }
}

/// Engines for the enabled languages and the cycle over them.
///
/// Only languages that have an engine take part in the cycle.
fn build_engines(
    config: &Config,
    dictionaries: &mut Dictionaries,
    learning_path: Option<&std::path::Path>,
    log: &dyn Fn(&str),
    enabled: &[Language],
) -> (HashMap<Language, Box<dyn InputEngine>>, LanguageSwitcher) {
    let backspace = match config.korean.backspace {
        BackspaceUnit::Jamo => BackspaceMode::Jamo,
        BackspaceUnit::Syllable => BackspaceMode::Syllable,
    };
    let kana_mode = match config.japanese.kana_mode {
        JapaneseKanaMode::Hiragana => KanaMode::Hiragana,
        JapaneseKanaMode::Katakana => KanaMode::Katakana,
    };
    let punctuation_style = match config.japanese.punctuation_style {
        JapanesePunctuationStyle::Japanese => PunctuationStyle::Japanese,
        JapanesePunctuationStyle::Ascii => PunctuationStyle::Ascii,
    };
    let chinese_punctuation = match config.chinese.punctuation_style {
        ChinesePunctuationStyle::Chinese => engine_chinese::PunctuationStyle::Chinese,
        ChinesePunctuationStyle::Ascii => engine_chinese::PunctuationStyle::Ascii,
    };
    let page_size = config.appearance.clamped_page_size();
    let mut engines: HashMap<Language, Box<dyn InputEngine>> = HashMap::new();
    if config.languages.follows_system() {
        log(&format!(
            "languages not chosen in the settings; following the system language: {enabled:?}"
        ));
    } else {
        log(&format!("languages chosen in the settings: {enabled:?}"));
    }
    for &language in enabled {
        match language {
            Language::Korean => {
                engines.insert(
                    language,
                    Box::new(
                        HangulEngine::with_backspace_mode(backspace)
                            .with_consonant_symbols(config.korean.consonant_symbols)
                            .with_page_size(page_size),
                    ),
                );
            }
            Language::Japanese => {
                engines.insert(
                    language,
                    Box::new(
                        JapaneseEngine::with_dictionary(Box::new(dictionaries.japanese(log)))
                            .with_kana_mode(kana_mode)
                            .with_punctuation_style(punctuation_style)
                            .with_commit_punctuation(config.japanese.commit_punctuation)
                            .with_quick_conversion_keys(config.japanese.quick_conversion_keys)
                            .with_page_size(page_size)
                            .with_learning(
                                config.japanese.learning,
                                learning_path.map(std::path::Path::to_path_buf),
                            ),
                    ),
                );
            }
            // English is always present first in LanguageSwitcher::new; ignore
            // explicit entries silently instead of reporting it unavailable.
            Language::English => {}
            Language::ChineseSimplified | Language::ChineseTraditional => {
                let script = if language == Language::ChineseSimplified {
                    Script::Simplified
                } else {
                    Script::Traditional
                };
                engines.insert(
                    language,
                    Box::new(
                        ChineseEngine::new(script)
                            .with_dictionary(Box::new(dictionaries.chinese(script, log)))
                            .with_punctuation_style(chinese_punctuation)
                            .with_page_size(page_size)
                            .with_learning(
                                config.chinese.learning,
                                learning_path.map(|japanese| {
                                    easime_config::chinese_learning_path(japanese, language)
                                }),
                            ),
                    ),
                );
            }
        }
    }
    let usable: Vec<Language> = enabled
        .iter()
        .copied()
        .filter(|l| engines.contains_key(l))
        .collect();
    (
        engines,
        LanguageSwitcher::new(&usable).with_mode(config.languages.switch),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use easime_config::Languages;
    use engine_japanese::Dictionary;
    use engine_japanese::dictionary::MemoryDictionary;
    use std::sync::{Arc, Mutex};

    fn config(languages: Option<Vec<Language>>) -> Config {
        Config {
            languages: Languages {
                enabled: languages,
                ..Languages::default()
            },
            ..Config::default()
        }
    }

    fn dictionary() -> Dictionaries {
        let words: Arc<dyn Dictionary> = Arc::new(MemoryDictionary::parse("にほん\t日本\n").0);
        Dictionaries::fixed(words)
    }

    /// A session and what it logged.
    fn start(config: &Config, system: &[Language]) -> (Session, Arc<Mutex<Vec<String>>>) {
        let messages = Arc::new(Mutex::new(Vec::new()));
        let sink = messages.clone();
        let log: LogFn = Box::new(move |m| sink.lock().unwrap().push(m.to_owned()));
        let session = Session::with_system_languages(config, dictionary(), log, system);
        (session, messages)
    }

    fn press(session: &mut Session, text: &str) -> Option<EngineOutput> {
        let mut last = None;
        for c in text.chars() {
            last = session.process_key(KeyEvent::new(Key::Char(c)));
        }
        last
    }

    #[test]
    fn wants_key_is_about_the_active_language_only() {
        let (mut session, _) = start(&config(Some(vec![Language::Korean])), &[]);
        assert_eq!(
            session.language(),
            Language::Korean,
            "starts on the language"
        );
        assert!(session.wants_key(KeyEvent::ch('g')));
        assert!(!session.wants_key(KeyEvent::ch('1')));
        session.process_key(KeyEvent::ch('g'));
        assert!(
            session.wants_key(KeyEvent::new(Key::Space)),
            "to finish what is composed"
        );
        let _ = session.switch_language();
        assert_eq!(session.language(), Language::English);
        assert!(
            !session.wants_key(KeyEvent::ch('g')),
            "English wants no key"
        );
    }

    #[test]
    fn the_cycle_is_english_then_the_chosen_languages() {
        let chosen = config(Some(vec![Language::Japanese, Language::Korean]));
        let (session, _) = start(&chosen, &[]);
        assert_eq!(
            session.cycle(),
            [Language::English, Language::Japanese, Language::Korean]
        );
        assert_eq!(session.language(), Language::Japanese);
    }

    #[test]
    fn until_chosen_the_system_language_decides() {
        let (session, log) = start(&config(None), &[Language::Japanese]);
        assert_eq!(session.cycle(), [Language::English, Language::Japanese]);
        assert!(log.lock().unwrap()[0].contains("following the system language"));

        let (session, _) = start(&config(None), &[]);
        assert_eq!(session.cycle(), [Language::English]);
        assert_eq!(session.language(), Language::English);
    }

    #[test]
    fn a_choice_wins_over_the_system_language() {
        let (session, log) = start(&config(Some(vec![Language::Korean])), &[Language::Japanese]);
        assert_eq!(session.cycle(), [Language::English, Language::Korean]);
        assert!(log.lock().unwrap()[0].contains("chosen in the settings"));
    }

    fn chinese(script: Script, words: &str) -> Dictionaries {
        dictionary().with_chinese(
            script,
            Arc::new(engine_chinese::dictionary::MemoryDictionary::parse(words)),
        )
    }

    #[test]
    fn each_chinese_script_is_a_language_with_its_own_words() {
        let both = [Language::ChineseSimplified, Language::ChineseTraditional];
        let words = chinese(Script::Simplified, "guo\t国\t100\n").with_chinese(
            Script::Traditional,
            Arc::new(engine_chinese::dictionary::MemoryDictionary::parse(
                "guo\t國\t100\n",
            )),
        );
        let mut session = Session::with_system_languages(
            &config(Some(both.to_vec())),
            words,
            Box::new(|_| {}),
            &[],
        );
        assert_eq!(session.cycle(), [Language::English, both[0], both[1]]);
        for (language, text) in both.into_iter().zip(["国", "國"]) {
            let _ = session.select_language(language);
            let output = press(&mut session, "guo").unwrap();
            assert_eq!(output.candidates.unwrap().items[0], text);
            assert_eq!(session.commit_candidate().unwrap().commit, text);
        }
        // Nothing is lost by switching in the middle of a word.
        press(&mut session, "guo");
        assert_eq!(session.next_language().0, "guo");
    }

    #[test]
    fn without_a_window_no_word_is_taken_unseen() {
        let mut session = Session::with_system_languages(
            &config(Some(vec![Language::ChineseSimplified])),
            chinese(Script::Simplified, "guo\t国\t100\n"),
            Box::new(|_| {}),
            &[],
        );
        let mut key = |key| {
            session
                .process_key_without_window(KeyEvent::new(key))
                .unwrap()
        };
        key(Key::Char('g'));
        key(Key::Char('u'));
        let typed = key(Key::Char('o'));
        assert!(typed.handled && typed.candidates.is_none());
        assert_eq!(typed.preedit.text, "guo");
        assert_eq!(key(Key::Space).commit, "guo", "not 国");

        // A Japanese conversion shows its choice in the text, and goes on.
        let (mut session, _) = start(&config(Some(vec![Language::Japanese])), &[]);
        for c in "ka".chars() {
            session.process_key_without_window(KeyEvent::new(Key::Char(c)));
        }
        let converted = session.process_key_without_window(KeyEvent::new(Key::Space));
        assert!(converted.unwrap().candidates.is_some());
    }

    #[test]
    fn chinese_without_its_dictionary_types_letters_and_says_so() {
        let chosen = config(Some(vec![Language::ChineseSimplified]));
        let (mut session, _) = start(&chosen, &[]);
        press(&mut session, "guo");
        assert_eq!(
            session.notice(),
            Some(CandidateNotice::PinyinDictionaryMissing)
        );
        assert_eq!(session.flush(), "guo");
    }

    #[test]
    fn chinese_choices_are_remembered_next_to_the_japanese_ones() {
        let dir = std::env::temp_dir().join(format!("easime-chinese-next-{}", std::process::id()));
        let japanese = dir.join("japanese-learning.tsv");
        let mut session = Session::with_system_languages_and_learning(
            &config(Some(vec![Language::ChineseSimplified])),
            chinese(Script::Simplified, "shi\t是\t100\nshi\t时\t200\n"),
            Box::new(|_| {}),
            &[],
            Some(japanese.clone()),
        );
        press(&mut session, "shi");
        assert_eq!(session.choose_candidate(1).unwrap().commit, "时");
        let output = press(&mut session, "shi").unwrap();
        assert_eq!(output.candidates.unwrap().items[0], "时");
        assert!(!japanese.exists());
        assert!(
            easime_config::chinese_learning_path(&japanese, Language::ChineseSimplified).exists()
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn english_hands_the_key_back() {
        let (mut session, _) = start(&config(Some(vec![])), &[]);
        assert!(session.engine().is_none());
        assert_eq!(press(&mut session, "a"), None);
        assert_eq!(session.flush(), "");
    }

    #[test]
    fn keys_go_to_the_active_languages_engine() {
        let (mut session, _) = start(&config(Some(vec![Language::Korean])), &[]);
        let output = press(&mut session, "gk").unwrap();
        assert_eq!(output.preedit.text, "하");
        assert!(output.handled);
    }

    #[test]
    fn switching_language_finishes_the_text_in_progress() {
        let (mut session, _) = start(&config(Some(vec![Language::Korean])), &[]);
        press(&mut session, "gk");
        let (leftover, language) = session.switch_language();
        assert_eq!(leftover, "하");
        assert_eq!(language, Language::English);
        // Back in Korean nothing of it is left to type into.
        let (leftover, language) = session.switch_language();
        assert_eq!((leftover.as_str(), language), ("", Language::Korean));
        assert_eq!(press(&mut session, "g").unwrap().preedit.text, "ㅎ");
    }

    #[test]
    fn a_chosen_language_finishes_the_text_and_becomes_active() {
        let chosen = config(Some(vec![Language::Korean, Language::Japanese]));
        let (mut session, _) = start(&chosen, &[]);
        press(&mut session, "gk");
        let (leftover, language) = session.select_language(Language::Japanese).unwrap();
        assert_eq!((leftover.as_str(), language), ("하", Language::Japanese));
        assert_eq!(session.language(), Language::Japanese);
        // English is part of every cycle.
        let (leftover, language) = session.select_language(Language::English).unwrap();
        assert_eq!((leftover.as_str(), language), ("", Language::English));
        assert!(session.engine().is_none());
    }

    #[test]
    fn choosing_the_active_or_an_unavailable_language_changes_nothing() {
        let (mut session, _) = start(&config(Some(vec![Language::Korean])), &[]);
        press(&mut session, "gk");
        assert_eq!(session.select_language(Language::Korean), None);
        assert_eq!(
            session.select_language(Language::Japanese),
            None,
            "not in the cycle"
        );
        assert_eq!(
            session.select_language(Language::ChineseSimplified),
            None,
            "nor this one"
        );
        // Nothing was finished by the refused choices.
        assert_eq!(session.flush(), "하");
    }

    #[test]
    fn new_settings_commit_the_text_and_keep_the_language() {
        let (mut session, _) = start(
            &config(Some(vec![Language::Korean, Language::Japanese])),
            &[],
        );
        press(&mut session, "gk");
        let leftover =
            session.apply_config(&config(Some(vec![Language::Japanese, Language::Korean])));
        assert_eq!(leftover.as_deref(), Some("하"));
        assert_eq!(session.language(), Language::Korean, "still Korean");
        assert_eq!(
            session.cycle(),
            [Language::English, Language::Japanese, Language::Korean]
        );
    }

    #[test]
    fn new_settings_fall_back_when_the_language_is_gone() {
        let (mut session, _) = start(&config(Some(vec![Language::Korean])), &[]);
        let leftover = session.apply_config(&config(Some(vec![Language::Japanese])));
        assert_eq!(leftover.as_deref(), Some(""));
        assert_eq!(session.language(), Language::Japanese);
    }

    #[test]
    fn appearance_or_shortcut_reload_keeps_korean_composition() {
        let base = config(Some(vec![Language::Korean, Language::Japanese]));
        let (mut session, _) = start(&base, &[]);
        press(&mut session, "gk"); // 하

        let mut updated = base;
        updated.appearance.indicator_ms = 250;
        updated.appearance.indicator_box = false;
        updated.shortcuts.toggle_key = easime_config::ToggleKey::RightAlt;
        updated.languages.switch = ime_core::SwitchMode::Cycle;
        assert_eq!(session.apply_config(&updated), None);

        let output = press(&mut session, "s").unwrap();
        assert_eq!(output.preedit.text, "한");
        assert_eq!(session.flush(), "한");
    }

    #[test]
    fn appearance_or_shortcut_reload_keeps_japanese_reading_and_conversion() {
        let base = config(Some(vec![Language::Japanese]));
        let (mut session, _) = start(&base, &[]);
        press(&mut session, "nihon");
        let _ = session.process_key(KeyEvent::new(Key::Space));

        let mut updated = base;
        updated.appearance.indicator_ms = 300;
        updated.shortcuts.toggle_key = easime_config::ToggleKey::Hangul;
        assert_eq!(session.apply_config(&updated), None);

        let out = session.process_key(KeyEvent::new(Key::Enter)).unwrap();
        assert_eq!(out.commit, "日本");
    }

    #[test]
    fn engine_change_commits_active_japanese_conversion() {
        let base = config(Some(vec![Language::Japanese]));
        let (mut session, _) = start(&base, &[]);
        press(&mut session, "nihon");
        let _ = session.process_key(KeyEvent::new(Key::Space));

        let leftover =
            session.apply_config(&config(Some(vec![Language::Japanese, Language::Korean])));
        assert_eq!(leftover.as_deref(), Some("日本"));
    }

    #[test]
    fn explicit_english_in_enabled_does_not_log_unavailable() {
        let chosen = config(Some(vec![Language::English, Language::Korean]));
        let (session, log) = start(&chosen, &[]);
        assert_eq!(session.cycle(), [Language::English, Language::Korean]);
        assert!(
            !log.lock()
                .unwrap()
                .iter()
                .any(|m| m.contains("English") && m.contains("not available")),
            "{:?}",
            *log.lock().unwrap()
        );
    }

    #[test]
    fn reset_forgets_the_composition_of_every_language() {
        let (mut session, _) = start(&config(Some(vec![Language::Korean])), &[]);
        press(&mut session, "gk");
        session.reset();
        assert_eq!(session.flush(), "");
    }

    #[test]
    fn a_conversion_that_cannot_be_shown_is_taken_back() {
        let (mut session, _) = start(&config(Some(vec![Language::Korean])), &[]);
        press(&mut session, "gks"); // 한
        let opened = session.process_key(KeyEvent::new(Key::Hanja)).unwrap();
        assert!(
            opened.candidates.is_some(),
            "a Hanja key opens the candidates"
        );
        let taken_back = session.cancel_conversion().unwrap();
        assert!(taken_back.candidates.is_none());
        assert_eq!(taken_back.preedit.text, "한", "the Hangul is still there");
        assert!(session.cancel_conversion().is_none(), "there is none now");
        assert_eq!(session.flush(), "한");
    }

    #[test]
    fn hanja_that_cannot_be_seen_are_not_chosen() {
        let (mut session, _) = start(&config(Some(vec![Language::Korean])), &[]);
        press(&mut session, "gks");
        let output = session
            .process_key_without_window(KeyEvent::new(Key::Hanja))
            .unwrap();
        assert!(output.candidates.is_none());
        assert_eq!(output.preedit.text, "한");
        assert_eq!(session.flush(), "한");
    }

    #[test]
    fn withdrawing_candidates_never_takes_what_is_typed() {
        use Language::{ChineseSimplified, Japanese, Korean};
        for (language, keys) in [
            (Korean, "gks"),
            (Japanese, "kana"),
            (ChineseSimplified, "ni"),
        ] {
            let (mut session, _) = start(&config(Some(vec![language])), &[]);
            let typed = press(&mut session, keys).unwrap();
            let output = session.engine().unwrap().withdraw_candidates();
            assert_eq!(output.commit, "");
            assert!(output.candidates.is_none());
            assert_eq!(output.preedit.text, typed.preedit.text, "{language:?}");
        }
    }

    #[test]
    fn new_settings_for_the_other_options_apply_while_running() {
        let mut syllable = config(Some(vec![Language::Korean]));
        syllable.korean.backspace = easime_config::BackspaceUnit::Syllable;
        let (mut session, _) = start(&config(Some(vec![Language::Korean])), &[]);
        press(&mut session, "gks");
        assert_eq!(session.apply_config(&syllable).as_deref(), Some("한"));
        press(&mut session, "gks");
        let output = session.process_key(KeyEvent::new(Key::Backspace)).unwrap();
        assert_eq!(output.preedit.text, "", "a syllable at a time now");
    }

    #[test]
    fn the_japanese_engine_uses_the_dictionary_given() {
        let (mut session, _) = start(&config(Some(vec![Language::Japanese])), &[]);
        press(&mut session, "nihon");
        let output = session.process_key(KeyEvent::new(Key::Space)).unwrap();
        let list = output.candidates.expect("conversion opens candidates");
        assert!(list.items.contains(&"日本".to_string()), "{:?}", list.items);
    }

    #[test]
    fn candidate_helpers_return_none_when_idle() {
        let (mut session, _) = start(&config(Some(vec![Language::Korean])), &[]);
        assert!(session.candidates().is_none());
        assert_eq!(session.move_candidate_to(0), None);
        assert_eq!(session.choose_candidate(0), None);
        assert_eq!(session.commit_candidate(), None);
        press(&mut session, "gks");
        assert!(session.candidates().is_none());
        assert_eq!(session.move_candidate_to(0), None);
        assert_eq!(session.choose_candidate(0), None);
        assert_eq!(session.commit_candidate(), None);
    }

    #[test]
    fn hangul_hanja_candidate_navigation_and_choice_across_pages() {
        let (mut session, _) = start(&config(Some(vec![Language::Korean])), &[]);
        press(&mut session, "gks"); // 한
        let opened = session.process_key(KeyEvent::new(Key::Hanja)).unwrap();
        let list = opened.candidates.expect("Hanja candidates");
        assert!(
            list.items.len() > CandidateList::PAGE_SIZE,
            "{:?}",
            list.items
        );
        let page1_choice = list.items[3].clone();
        let page2_choice = list.items[10].clone();
        let count = list.items.len();

        // Out of range leaves the active candidates untouched.
        assert_eq!(session.move_candidate_to(count), None);
        assert_eq!(session.choose_candidate(count), None);
        assert_eq!(session.candidates().unwrap().selected, 0);

        // Move within page 1 and check commit_candidate.
        let moved1 = session.move_candidate_to(3).unwrap();
        assert_eq!(moved1.candidates.as_ref().unwrap().selected, 3);
        assert_eq!(session.candidates().unwrap().selected, 3);

        // Move to page 2 (backward/forward shortest path).
        let moved2 = session.move_candidate_to(10).unwrap();
        assert_eq!(moved2.candidates.as_ref().unwrap().selected, 10);
        assert_eq!(session.candidates().unwrap().selected, 10);

        // Moving to the already selected index is a no-op.
        assert_eq!(session.move_candidate_to(10), None);

        let back = session.turn_candidate_page(false).unwrap();
        assert_eq!(back.candidates.as_ref().unwrap().selected, 0);
        let next = session.turn_candidate_page(true).unwrap();
        assert_eq!(next.candidates.as_ref().unwrap().selected, 9);

        // Choose directly across pages commits and clears candidates.
        let committed = session.choose_candidate(3).unwrap();
        assert_eq!(committed.commit, page1_choice);
        assert!(committed.candidates.is_none());
        assert!(session.candidates().is_none());

        // Re-open, move to page 2, and commit with commit_candidate.
        press(&mut session, "gks");
        let _ = session.process_key(KeyEvent::new(Key::Hanja)).unwrap();
        let _ = session.move_candidate_to(10).unwrap();
        let committed2 = session.commit_candidate().unwrap();
        assert_eq!(committed2.commit, page2_choice);
        assert!(session.candidates().is_none());
    }

    #[test]
    fn japanese_candidate_navigation_and_choice_across_pages() {
        let mut dict_text = String::new();
        for i in 1..=12 {
            dict_text.push_str(&format!("こうしょう\t候補{i}\n"));
        }
        let words: Arc<dyn Dictionary> = Arc::new(MemoryDictionary::parse(&dict_text).0);
        let log: LogFn = Box::new(|_| {});
        let mut session = Session::with_system_languages(
            &config(Some(vec![Language::Japanese])),
            Dictionaries::fixed(words),
            log,
            &[],
        );

        press(&mut session, "koushou");
        let opened = session.process_key(KeyEvent::new(Key::Space)).unwrap();
        let list = opened.candidates.expect("Japanese candidates");
        assert!(list.items.len() >= 12, "{:?}", list.items);
        let page1_item = list.items[2].clone();
        let page2_item = list.items[11].clone();
        let count = list.items.len();

        assert_eq!(session.move_candidate_to(count + 1), None);
        assert_eq!(session.choose_candidate(count + 1), None);

        let moved_p2 = session.move_candidate_to(11).unwrap();
        assert_eq!(moved_p2.candidates.as_ref().unwrap().selected, 11);
        assert_eq!(moved_p2.preedit.text, page2_item);
        assert_eq!(session.candidates().unwrap().selected, 11);

        let moved_p1 = session.move_candidate_to(2).unwrap();
        assert_eq!(moved_p1.candidates.as_ref().unwrap().selected, 2);
        assert_eq!(moved_p1.preedit.text, page1_item);

        // Selecting index 0 (or current index 2) directly commits that item.
        let chosen = session.choose_candidate(2).unwrap();
        assert_eq!(chosen.commit, page1_item);
        assert!(session.candidates().is_none());

        // Reset clears active candidates cleanly.
        press(&mut session, "koushou");
        let _ = session.process_key(KeyEvent::new(Key::Space)).unwrap();
        assert!(session.candidates().is_some());
        session.reset();
        assert!(session.candidates().is_none());
    }

    #[test]
    fn session_keeps_dictionary_notice_for_one_conversion_and_clears_after() {
        let mut session = Session::with_system_languages(
            &config(Some(vec![Language::Korean, Language::Japanese])),
            Dictionaries::fixed(Arc::new(engine_japanese::dictionary::EmptyDictionary)),
            Box::new(|_| {}),
            &[],
        );
        // Korean is active initially; failed lookup shows NoCandidates until the next key.
        assert_eq!(session.language(), Language::Korean);
        press(&mut session, "W");
        let hanja = session.process_key(KeyEvent::new(Key::Hanja)).unwrap();
        assert_eq!(hanja.notice, Some(CandidateNotice::NoCandidates));
        assert_eq!(session.notice(), Some(CandidateNotice::NoCandidates));
        press(&mut session, "k");
        assert_eq!(session.notice(), None);

        // Japanese missing dictionary keeps its notice while moving within the
        // first conversion, clears on commit, and does not repeat next time.
        assert_eq!(
            session.select_language(Language::Japanese).unwrap().1,
            Language::Japanese
        );
        press(&mut session, "nihon");
        let first = session.process_key(KeyEvent::new(Key::Space)).unwrap();
        assert_eq!(first.notice, Some(CandidateNotice::DictionaryMissing));
        assert_eq!(session.notice(), Some(CandidateNotice::DictionaryMissing));
        let _ = session.process_key(KeyEvent::new(Key::Down)).unwrap();
        assert_eq!(session.notice(), Some(CandidateNotice::DictionaryMissing));
        let _ = session.process_key(KeyEvent::new(Key::Enter)).unwrap();
        assert_eq!(session.notice(), None);

        press(&mut session, "nihon");
        let second = session.process_key(KeyEvent::new(Key::Space)).unwrap();
        assert_eq!(second.notice, None);
        assert_eq!(session.notice(), None);
    }

    #[test]
    fn initial_english_starts_in_english_and_remembers_first_language() {
        let mut cfg = config(Some(vec![Language::Korean, Language::Japanese]));
        cfg.languages.initial = InitialLanguage::English;
        let mut session = Session::with_system_languages(&cfg, dictionary(), Box::new(|_| {}), &[]);
        assert_eq!(session.language(), Language::English);
        assert_eq!(session.last_language(), Some(Language::Korean));
        assert_eq!(session.switch_language(), (String::new(), Language::Korean));
    }

    #[test]
    fn session_wires_japanese_kana_mode_and_candidate_page_size() {
        let mut cfg = config(Some(vec![Language::Japanese]));
        cfg.japanese.kana_mode = JapaneseKanaMode::Katakana;
        cfg.appearance.candidate_page_size = 6;
        let mut session = Session::with_system_languages(&cfg, dictionary(), Box::new(|_| {}), &[]);
        let out = press(&mut session, "nihon").unwrap();
        assert_eq!(out.preedit.text, "ニホn");
        let opened = session.process_key(KeyEvent::new(Key::Space)).unwrap();
        assert_eq!(opened.candidates.unwrap().page_size(), 6);
    }
}
