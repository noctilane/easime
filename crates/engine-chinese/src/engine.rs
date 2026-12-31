//! The keys of the Chinese engine.
//!
//! | key | while composing |
//! |---|---|
//! | letters, `'` | go on typing; `'` ends a syllable |
//! | Space | take the selected candidate |
//! | 1 to 9 | take that candidate of the page; without candidates, a digit |
//! | Up, Down, Tab, Page Up, Page Down, `-`, `=` | move the selection |
//! | Enter | keep the letters as typed |
//! | Backspace | take back a letter, or a choice right after it was made |
//! | Escape | drop what is being composed |
//! | punctuation | take the first candidate, then the Chinese mark |
//!
//! A candidate for only the first letters is kept in the composition and the
//! rest goes on being converted. A capital letter makes the whole composition
//! Latin text (a name in the middle of a sentence).

use crate::Script;
use crate::convert::{Candidate, Conversion, convert};
use crate::dictionary::{Dictionary, EmptyDictionary};
use crate::punctuation::Marks;
use crate::syllable::Pieces;
use ime_core::{
    CandidateList, CandidateNotice, EngineOutput, InputEngine, Key, KeyEvent, LearningStore,
    Preedit,
};
use std::path::PathBuf;

/// Phrases put together from choices are remembered up to this many syllables.
const LONGEST_PHRASE: usize = 8;

/// More letters than anyone converts at once. What a stuck key types must not
/// grow without end: every key would take longer, and a text too long for one
/// message ends the connection to the Wayland compositor.
const LONGEST_TYPED: usize = 128;

/// Which marks the punctuation keys type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PunctuationStyle {
    /// Full-width Chinese marks: `，。？！、“”`.
    #[default]
    Chinese,
    /// The marks on the keys.
    Ascii,
}

/// A choice for the first letters, waiting for the rest.
#[derive(Debug, Clone)]
struct Chosen {
    text: String,
    reading: String,
    /// What was typed for it.
    typed: String,
    /// How much was left to convert when it was chosen. Anything longer has
    /// been typed since.
    left: usize,
    /// Not what the engine offered first: worth remembering.
    picked: bool,
}

/// The Chinese engine: pinyin in, characters of one [`Script`] out.
pub struct ChineseEngine {
    script: Script,
    dictionary: Box<dyn Dictionary>,
    style: PunctuationStyle,
    page_size: usize,
    learning: LearningStore,
    chosen: Vec<Chosen>,
    /// The letters and separators after what is chosen.
    typed: String,
    conversion: Conversion,
    selected: usize,
    /// The candidates are not on screen, so no key takes one.
    withdrawn: bool,
    marks: Marks,
    /// The last key was a digit for the application: a point after it is a
    /// decimal point.
    after_digit: bool,
    warned_missing: bool,
}

impl ChineseEngine {
    pub fn new(script: Script) -> Self {
        Self {
            script,
            dictionary: Box::new(EmptyDictionary),
            style: PunctuationStyle::default(),
            page_size: CandidateList::PAGE_SIZE,
            learning: LearningStore::default(),
            chosen: Vec::new(),
            typed: String::new(),
            conversion: Conversion::default(),
            selected: 0,
            withdrawn: false,
            marks: Marks::default(),
            after_digit: false,
            warned_missing: false,
        }
    }

    /// Use `dictionary`, which has the words of this engine's script.
    pub fn with_dictionary(mut self, dictionary: Box<dyn Dictionary>) -> Self {
        self.dictionary = dictionary;
        self
    }

    pub fn with_punctuation_style(mut self, style: PunctuationStyle) -> Self {
        self.style = style;
        self
    }

    pub fn with_page_size(mut self, page_size: usize) -> Self {
        self.page_size = page_size.clamp(CandidateList::MIN_PAGE_SIZE, CandidateList::PAGE_SIZE);
        self
    }

    /// Remember what the user chooses, in the file at `path` (in memory only
    /// without one).
    pub fn with_learning(mut self, enabled: bool, path: Option<PathBuf>) -> Self {
        self.learning = LearningStore::new(enabled, path);
        self
    }

    fn composing(&self) -> bool {
        !self.typed.is_empty() || !self.chosen.is_empty()
    }

    /// Whether the letters are Latin text and not pinyin.
    fn is_latin(&self) -> bool {
        self.typed.bytes().any(|b| b.is_ascii_uppercase())
    }

    /// Convert what is typed now, from the first candidate.
    fn convert(&mut self) {
        self.selected = 0;
        self.withdrawn = false;
        self.conversion = if self.is_latin() {
            Conversion {
                candidates: vec![Candidate {
                    text: self.typed.clone(),
                    reading: String::new(),
                    letters: self.typed.len(),
                }],
                ends: Vec::new(),
            }
        } else {
            // The file is looked at once for a composition, not for each key.
            let learned = if self.typed.len() <= 1 && self.chosen.is_empty() {
                self.learning.history()
            } else {
                self.learning.remembered()
            };
            convert(&Pieces::new(&self.typed), &*self.dictionary, learned)
        };
    }

    fn candidates(&self) -> &[Candidate] {
        if self.withdrawn {
            &[]
        } else {
            &self.conversion.candidates
        }
    }

    /// The letters with their syllables apart, as shown.
    fn spelled(&self) -> String {
        if self.is_latin() || self.typed.is_empty() {
            return self.typed.clone();
        }
        let mut out = String::with_capacity(self.typed.len() * 2);
        let mut letters = 0;
        for c in self.typed.chars() {
            if c != '\'' {
                if letters > 0 && self.conversion.ends.contains(&letters) && !out.ends_with('\'') {
                    out.push('\'');
                }
                letters += 1;
            }
            out.push(c);
        }
        out
    }

    fn output(&self, commit: String, handled: bool) -> EngineOutput {
        let mut text: String = self.chosen.iter().map(|c| c.text.as_str()).collect();
        text.push_str(&self.spelled());
        let candidates = self.candidates();
        EngineOutput {
            commit,
            preedit: Preedit::new(text),
            candidates: (!candidates.is_empty()).then(|| CandidateList {
                items: candidates.iter().map(|c| c.text.clone()).collect(),
                selected: self.selected,
                page_size: self.page_size,
                while_typing: true,
                ..CandidateList::default()
            }),
            // Said during the whole first word, so that it can be read.
            notice: (!self.typed.is_empty()
                && !self.warned_missing
                && !self.dictionary.is_available())
            .then_some(CandidateNotice::PinyinDictionaryMissing),
            handled,
        }
    }

    fn clear(&mut self) {
        self.warned_missing |= !self.typed.is_empty() && !self.dictionary.is_available();
        self.chosen.clear();
        self.typed.clear();
        self.conversion = Conversion::default();
        self.selected = 0;
        self.withdrawn = false;
    }

    /// Finish the composition with the letters as they were typed. What was
    /// chosen reaches the document, so it is remembered now and not when it
    /// was chosen: until here it could be taken back.
    fn finish_as_typed(&mut self) -> String {
        for chosen in self.chosen.iter().filter(|chosen| chosen.picked) {
            self.learning.record(&chosen.reading, &chosen.text);
        }
        if self.typed.is_empty() {
            self.learn_phrase();
        }
        let mut text: String = self.chosen.iter().map(|c| c.text.as_str()).collect();
        text.push_str(&self.typed);
        self.clear();
        text
    }

    /// Take candidate `index`. The text to commit when nothing is left to
    /// convert.
    fn choose(&mut self, index: usize) -> String {
        let Some(candidate) = self.candidates().get(index).cloned() else {
            return String::new();
        };
        let rest = self.after(candidate.letters);
        let typed = self.typed[..self.typed.len() - rest.len()].to_owned();
        self.chosen.push(Chosen {
            // The first one is what the engine would offer anyway.
            picked: index > 0 && !candidate.reading.is_empty(),
            text: candidate.text,
            reading: candidate.reading,
            typed,
            left: rest.len(),
        });
        self.typed = rest;
        if !self.typed.is_empty() {
            self.convert();
            return String::new();
        }
        self.finish_as_typed()
    }

    /// What is typed after the first `letters` letters.
    fn after(&self, letters: usize) -> String {
        let mut left = letters;
        let end = self
            .typed
            .char_indices()
            .find(|&(_, c)| {
                if c != '\'' {
                    if left == 0 {
                        return true;
                    }
                    left -= 1;
                }
                false
            })
            .map_or(self.typed.len(), |(at, _)| at);
        self.typed[end..].to_owned()
    }

    /// Several choices made one phrase: offer it whole next time.
    fn learn_phrase(&mut self) {
        if self.chosen.len() < 2 || self.chosen.iter().any(|c| c.reading.is_empty()) {
            return;
        }
        let readings: Vec<&str> = self.chosen.iter().map(|c| c.reading.as_str()).collect();
        let reading = readings.join("'");
        if reading.split('\'').count() <= LONGEST_PHRASE {
            let text: String = self.chosen.iter().map(|c| c.text.as_str()).collect();
            self.learning.record(&reading, &text);
        }
    }

    /// What a mark after the letters commits before itself: the selected
    /// candidate if it is for all of them, else the best one that is.
    fn finish_with_best(&mut self) -> String {
        let all =
            Pieces::new(&self.typed)
                .len()
                .max(if self.is_latin() { self.typed.len() } else { 0 });
        let index = [self.selected, 0].into_iter().find(|&index| {
            self.candidates()
                .get(index)
                .is_some_and(|candidate| candidate.letters == all)
        });
        match index {
            Some(index) => self.choose(index),
            None => self.finish_as_typed(),
        }
    }

    /// The text a mark key types.
    fn mark(&mut self, c: char) -> String {
        let mark = match self.style {
            PunctuationStyle::Chinese => self.marks.of(c, self.script),
            PunctuationStyle::Ascii => None,
        };
        mark.map_or_else(|| c.to_string(), str::to_owned)
    }

    fn move_selection(&mut self, key: Key) {
        let count = self.candidates().len();
        if count == 0 {
            return;
        }
        let size = self.page_size;
        self.selected = match key {
            Key::Up => (self.selected + count - 1) % count,
            Key::PageUp => (self.selected / size).saturating_sub(1) * size,
            Key::PageDown => ((self.selected / size + 1) * size).min(count - 1),
            _ => (self.selected + 1) % count,
        };
    }

    fn process_composing(&mut self, key: Key) -> EngineOutput {
        let mut commit = String::new();
        match key {
            Key::Char(c)
                if c.is_ascii_alphabetic()
                    || c == '\''
                    || c.is_ascii_digit() && self.is_latin() =>
            {
                if self.typed.len() >= LONGEST_TYPED {
                    commit = self.finish_with_best();
                }
                self.typed.push(c);
                self.convert();
            }
            // With nothing to choose from they are only characters.
            Key::Char(c @ ('0'..='9' | '-' | '=')) if self.candidates().is_empty() => {
                commit = self.finish_as_typed();
                commit.push(c);
                self.after_digit = c.is_ascii_digit();
            }
            Key::Char(c @ '0'..='9') => {
                let start = self.selected / self.page_size * self.page_size;
                let row = c as usize - '0' as usize;
                if (1..=self.page_size).contains(&row) {
                    commit = self.choose(start + row - 1);
                }
            }
            Key::Char('-') if !self.is_latin() => self.move_selection(Key::PageUp),
            Key::Char('=') if !self.is_latin() => self.move_selection(Key::PageDown),
            Key::Char(c) => {
                commit = self.finish_with_best();
                commit.push_str(&self.mark(c));
            }
            Key::Space => {
                commit = if self.candidates().is_empty() {
                    self.finish_as_typed()
                } else {
                    self.choose(self.selected)
                };
            }
            Key::Enter => commit = self.finish_as_typed(),
            Key::Escape => self.clear(),
            Key::Backspace => {
                match self.chosen.last() {
                    Some(last) if self.typed.len() <= last.left => {
                        self.typed.insert_str(0, &last.typed);
                        self.chosen.pop();
                    }
                    _ => {
                        self.typed.pop();
                    }
                }
                self.convert();
            }
            Key::Up | Key::Down | Key::Tab | Key::PageUp | Key::PageDown => {
                self.move_selection(key);
            }
            _ => {}
        }
        self.output(commit, true)
    }
}

impl InputEngine for ChineseEngine {
    fn process_key(&mut self, event: KeyEvent) -> EngineOutput {
        if !self.takes_key(event) {
            let digit = matches!(event.key, Key::Char(c) if c.is_ascii_digit());
            // A point that was passed on counts as one more digit, so asking
            // twice about it gives the same answer.
            self.after_digit = !event.modifiers.any()
                && !self.composing()
                && (digit || self.after_digit && matches!(event.key, Key::Char('.' | ':')));
            let commit = self.finish_as_typed();
            return self.output(commit, false);
        }
        self.after_digit = false;
        if self.composing() {
            return self.process_composing(event.key);
        }
        match event.key {
            Key::Char(c) if c.is_ascii_alphabetic() => {
                self.typed.push(c);
                self.convert();
                self.output(String::new(), true)
            }
            Key::Char(c) => {
                let mark = self.mark(c);
                self.output(mark, true)
            }
            _ => self.output(String::new(), true),
        }
    }

    fn wants_key(&self, event: KeyEvent) -> bool {
        // A digit is the application's, but a point after it depends on it.
        let digit = matches!(event.key, Key::Char(c) if c.is_ascii_digit())
            && !event.modifiers.any()
            && self.style == PunctuationStyle::Chinese;
        self.composing() || self.after_digit || digit || self.takes_key(event)
    }

    fn takes_key(&self, event: KeyEvent) -> bool {
        if event.modifiers.any() {
            return false;
        }
        match event.key {
            Key::Char(_) if self.composing() => true,
            Key::Char('.' | ':') if self.after_digit => false,
            Key::Char(c) => {
                c.is_ascii_alphabetic()
                    || self.style == PunctuationStyle::Chinese && self.marks.has(c, self.script)
            }
            Key::Space
            | Key::Enter
            | Key::Backspace
            | Key::Escape
            | Key::Tab
            | Key::Left
            | Key::Right
            | Key::Up
            | Key::Down
            | Key::PageUp
            | Key::PageDown => self.composing(),
            _ => false,
        }
    }

    fn withdraw_candidates(&mut self) -> EngineOutput {
        self.withdrawn = true;
        self.selected = 0;
        self.output(String::new(), true)
    }

    fn reset(&mut self) {
        self.clear();
        self.marks = Marks::default();
        self.after_digit = false;
    }

    fn flush(&mut self) -> String {
        self.after_digit = false;
        self.finish_as_typed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictionary::MemoryDictionary;
    use ime_core::Modifiers;
    use ime_core::contract::check_wants_key;

    fn engine() -> ChineseEngine {
        ChineseEngine::new(Script::Simplified).with_dictionary(Box::new(MemoryDictionary::parse(
            include_str!("../tests/words.tsv"),
        )))
    }

    /// Type `keys`: characters as they are, and ` ` for Space, `\n` for Enter,
    /// `\u{8}` for Backspace, `\u{1b}` for Escape.
    fn events(keys: &str) -> Vec<KeyEvent> {
        keys.chars()
            .map(|c| {
                KeyEvent::new(match c {
                    ' ' => Key::Space,
                    '\n' => Key::Enter,
                    '\u{8}' => Key::Backspace,
                    '\u{1b}' => Key::Escape,
                    '\t' => Key::Tab,
                    c => Key::Char(c),
                })
            })
            .collect()
    }

    /// What ends up in the document, and the last output.
    fn typed(engine: &mut ChineseEngine, keys: &str) -> (String, EngineOutput) {
        let mut document = String::new();
        let mut last = EngineOutput::default();
        for event in events(keys) {
            last = engine.process_key(event);
            document.push_str(&last.commit);
            if !last.handled
                && let Key::Char(c) = event.key
            {
                document.push(c);
            } else if !last.handled && event.key == Key::Space {
                document.push(' ');
            }
        }
        (document, last)
    }

    fn document(keys: &str) -> String {
        typed(&mut engine(), keys).0
    }

    #[test]
    fn the_promises_about_keys_hold_in_every_state() {
        let latin = "Hell";
        for style in [PunctuationStyle::Chinese, PunctuationStyle::Ascii] {
            for script in [Script::Simplified, Script::Traditional] {
                let make = move || -> Box<dyn InputEngine> {
                    let dictionary = MemoryDictionary::parse(include_str!("../tests/words.tsv"));
                    Box::new(
                        ChineseEngine::new(script)
                            .with_dictionary(Box::new(dictionary))
                            .with_punctuation_style(style),
                    )
                };
                let states: Vec<Vec<KeyEvent>> = [
                    "", "n", "nihao", "nihao\t", "nihao2", "v", "3", "3.", "\"", latin, "ni'",
                    "nihao\n",
                ]
                .iter()
                .map(|keys| events(keys))
                .collect();
                check_wants_key(&make, &states);
            }
        }
    }

    #[test]
    fn space_takes_the_best_and_the_next_space_is_a_space() {
        let mut engine = engine();
        let (_, composing) = typed(&mut engine, "nihao");
        assert_eq!(composing.preedit.text, "ni'hao");
        let list = composing.candidates.unwrap();
        assert_eq!(list.items[0], "你好");
        assert!(list.while_typing);
        let (text, after) = typed(&mut engine, " ");
        assert_eq!(text, "你好");
        assert!(after.handled && after.preedit.is_empty() && after.candidates.is_none());
        assert_eq!(typed(&mut engine, " ").0, " ");
        assert_eq!(document("womenquzhongguo "), "我们去中国");
    }

    #[test]
    fn enter_keeps_the_letters_and_escape_drops_them() {
        assert_eq!(document("nihao\n"), "nihao");
        assert_eq!(document("ni'hao\n"), "ni'hao", "as typed");
        let (text, after) = typed(&mut engine(), "nihao\u{1b}");
        assert_eq!(text, "");
        assert!(after.handled && after.preedit.is_empty());
    }

    #[test]
    fn numbers_take_a_candidate_and_the_rest_goes_on() {
        let mut engine = engine();
        let (_, first) = typed(&mut engine, "nihao3");
        assert_eq!(first.preedit.text, "尼hao");
        assert_eq!(first.candidates.unwrap().items[0], "好");
        let (_, back) = typed(&mut engine, "\u{8}");
        assert_eq!(
            back.preedit.text, "ni'hao",
            "the choice is taken back whole"
        );
        assert_eq!(typed(&mut engine, "31").0, "尼好");
        // A number without a candidate does nothing.
        assert_eq!(document("nihao9 "), "你好");
        assert_eq!(document("nihao0 "), "你好");
    }

    #[test]
    fn what_was_put_together_is_offered_whole_next_time() {
        let mut engine = engine();
        assert_eq!(typed(&mut engine, "nihao31").0, "尼好");
        assert_eq!(typed(&mut engine, "nihao ").0, "尼好");
        // And the other one again after it is chosen again.
        let (_, list) = typed(&mut engine, "nihao");
        let items = list.candidates.unwrap().items;
        let place = items.iter().position(|item| item == "你好").unwrap() + 1;
        assert_eq!(typed(&mut engine, &place.to_string()).0, "你好");
        assert_eq!(typed(&mut engine, "nihao ").0, "你好");

        let mut forgetful = super::tests::engine().with_learning(false, None);
        assert_eq!(typed(&mut forgetful, "nihao31nihao ").0, "尼好你好");
    }

    #[test]
    fn the_selection_moves_by_one_and_by_page() {
        let mut engine = engine().with_page_size(5);
        let select = |engine: &mut ChineseEngine, key| {
            let output = engine.process_key(KeyEvent::new(key));
            output.candidates.unwrap().selected
        };
        let (_, list) = typed(&mut engine, "womenquzhongguo");
        let last = list.candidates.unwrap().items.len() - 1;
        assert_eq!(last, 2, "the sentence, 我们, 我");
        assert_eq!(select(&mut engine, Key::Down), 1);
        assert_eq!(select(&mut engine, Key::Up), 0);
        assert_eq!(select(&mut engine, Key::Up), last, "round to the end");
        assert_eq!(select(&mut engine, Key::Tab), 0);
        assert_eq!(select(&mut engine, Key::PageDown), last);
        assert_eq!(select(&mut engine, Key::Char('-')), 0);
        assert_eq!(select(&mut engine, Key::Char('=')), last);
        assert_eq!(select(&mut engine, Key::Left), last, "nothing is lost");
    }

    #[test]
    fn marks_are_chinese_and_finish_the_sentence() {
        assert_eq!(document("nihao,women."), "你好，我们。");
        assert_eq!(document("\"nihao\""), "“你好”");
        assert_eq!(document("nihao@"), "你好@");
        let mut ascii = engine().with_punctuation_style(PunctuationStyle::Ascii);
        assert_eq!(typed(&mut ascii, "nihao, women.").0, "你好, 我们.");
        // The selected word is only for the first letters: the mark still
        // takes the whole sentence.
        assert_eq!(document("womenquzhongguo\t."), "我们去中国。");
    }

    #[test]
    fn a_point_after_a_digit_is_a_decimal_point() {
        assert_eq!(document("3.14"), "3.14");
        assert_eq!(document("10:30"), "10:30");
        assert_eq!(document("3\n."), "3。", "another key came between");
        assert_eq!(document("nihao1."), "你好。", "that digit was a choice");
        // No word has a v, so the digit is one here too.
        assert_eq!(document("v3.14"), "v3.14");
    }

    #[test]
    fn a_stuck_key_does_not_make_one_endless_composition() {
        for stuck in ["a", "n", "v", "A", "'"] {
            let start = if stuck == "'" { "n" } else { "" };
            let typed_text = format!("{start}{}", stuck.repeat(500));
            let mut engine = engine();
            let (committed, shown) = typed(&mut engine, &typed_text);
            assert!(shown.preedit.text.len() <= 2 * LONGEST_TYPED, "{stuck}");
            // Letters without a word come out as they went in.
            if !["n", "'"].contains(&stuck) {
                let all = committed + &engine.flush();
                assert!(all == typed_text, "{stuck}: nothing is lost");
            }
        }
    }

    #[test]
    fn a_capital_letter_makes_latin_text() {
        assert_eq!(document("Hello "), "Hello");
        assert_eq!(document("Win11,"), "Win11，");
        let (_, shown) = typed(&mut engine(), "iPhone");
        assert_eq!(shown.preedit.text, "iPhone");
        assert_eq!(shown.candidates.unwrap().items, ["iPhone"]);
    }

    #[test]
    fn a_shortcut_finishes_the_letters_and_goes_to_the_application() {
        let mut engine = engine();
        typed(&mut engine, "ni");
        let output = engine.process_key(KeyEvent {
            key: Key::Char('c'),
            modifiers: Modifiers {
                ctrl: true,
                ..Modifiers::NONE
            },
        });
        assert_eq!((output.commit.as_str(), output.handled), ("ni", false));
    }

    #[test]
    fn candidates_that_are_not_shown_are_not_taken() {
        let mut engine = engine();
        typed(&mut engine, "nihao");
        let output = engine.withdraw_candidates();
        assert_eq!(output.preedit.text, "ni'hao");
        assert!(output.candidates.is_none() && output.commit.is_empty());
        assert_eq!(typed(&mut engine, " ").0, "nihao", "the letters are kept");
        for key in ["1", "0", "-", "="] {
            typed(&mut engine, "nihao");
            engine.withdraw_candidates();
            let text = typed(&mut engine, key).0;
            assert_eq!(text, format!("nihao{key}"), "it picks nothing");
        }
    }

    #[test]
    fn without_candidates_numbers_and_signs_are_not_lost() {
        let mut engine = ChineseEngine::new(Script::Simplified);
        assert_eq!(typed(&mut engine, "test-1").0, "test-1");
        assert_eq!(typed(&mut engine, "a=2 ").0, "a=2 ");
        assert_eq!(document("v2"), "v2", "no word starts with it");
    }

    #[test]
    fn backspace_takes_back_the_last_thing_that_was_done() {
        let mut engine = engine();
        // 我们, then the rest with a letter too many.
        let (_, shown) = typed(&mut engine, "womenqu2zhonggup");
        assert_eq!(shown.preedit.text, "我们qu'zhong'gu'p");
        let (_, shown) = typed(&mut engine, "\u{8}");
        assert_eq!(shown.preedit.text, "我们qu'zhong'gu", "only that letter");
        let (_, shown) = typed(&mut engine, &"\u{8}".repeat(7));
        assert_eq!(shown.preedit.text, "我们qu");
        let (_, shown) = typed(&mut engine, "\u{8}");
        assert_eq!(shown.preedit.text, "wo'men'qu", "then the choice");

        // Two choices one after the other come back one by one.
        let (_, shown) = typed(&mut engine, "\u{1b}womenquni2");
        assert_eq!(shown.preedit.text, "我们qu'ni");
        let last = shown.candidates.unwrap().items;
        let one = last.iter().position(|item| item == "去").unwrap() + 1;
        let (_, shown) = typed(&mut engine, &one.to_string());
        assert_eq!(shown.preedit.text, "我们去ni");
        let (_, shown) = typed(&mut engine, "\u{8}");
        assert_eq!(shown.preedit.text, "我们qu'ni");
        let (_, shown) = typed(&mut engine, "\u{8}");
        assert_eq!(shown.preedit.text, "wo'men'qu'ni");
    }

    #[test]
    fn a_choice_that_is_taken_back_is_not_remembered() {
        for undo in ["\u{8}\u{1b}", "\u{1b}"] {
            let mut engine = engine();
            typed(&mut engine, "nihao3");
            typed(&mut engine, undo);
            assert_eq!(typed(&mut engine, "ni ").0, "你", "{undo:?}");
        }
        // With the text in the document it is, also when the rest stayed
        // letters.
        let mut engine = engine();
        assert_eq!(typed(&mut engine, "nihao3\n").0, "尼hao");
        assert_eq!(typed(&mut engine, "ni ").0, "尼");
    }

    #[test]
    fn without_a_dictionary_the_letters_stay_and_the_user_is_told_once() {
        let mut engine = ChineseEngine::new(Script::Simplified);
        let (_, first) = typed(&mut engine, "n");
        assert_eq!(first.notice, Some(CandidateNotice::PinyinDictionaryMissing));
        let (_, next) = typed(&mut engine, "i");
        assert_eq!(next.notice, first.notice, "for the whole word");
        let (text, _) = typed(&mut engine, "hao ");
        assert_eq!(text, "nihao");
        assert_eq!(typed(&mut engine, "n").1.notice, None);
    }

    #[test]
    fn leaving_keeps_the_letters_and_what_was_chosen() {
        let mut engine = engine();
        typed(&mut engine, "nihao3");
        assert_eq!(engine.flush(), "尼hao");
        typed(&mut engine, "ni");
        engine.reset();
        assert_eq!(engine.flush(), "");
    }
}
