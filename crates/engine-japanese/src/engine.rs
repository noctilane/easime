//! The Japanese engine: romaji to kana and dictionary conversion.

use crate::dictionary::{Dictionary, EmptyDictionary};
use crate::kana::to_katakana;
use crate::learning::LearningHistory;
use crate::romaji::Romaji;
use ime_core::{CandidateList, CandidateNotice, EngineOutput, InputEngine, Key, KeyEvent, Preedit};
use std::path::PathBuf;
use std::time::SystemTime;

/// Which script the engine writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KanaMode {
    #[default]
    Hiragana,
    Katakana,
}

/// Punctuation style for sentence marks (`,.?![]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PunctuationStyle {
    /// Full-width Japanese punctuation: `、。？！「」`.
    #[default]
    Japanese,
    /// Half-width ASCII punctuation: `,.?![]`.
    Ascii,
}

/// Punctuation keys that are part of the romaji table.
const PUNCTUATION: &str = "-,./[]~?!";

/// Sentence punctuation marks that finish the current reading or choice and
/// commit immediately when `commit_punctuation` is enabled.
const SENTENCE_PUNCTUATION: &str = ",.?![]";

/// Quick script conversion requested via F6 / F7 / F10 while composing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QuickMode {
    Hiragana,
    Katakana,
    HalfwidthAscii,
}

impl QuickMode {
    fn from_key(key: Key) -> Option<Self> {
        match key {
            Key::ConvertHiragana => Some(Self::Hiragana),
            Key::ConvertKatakana => Some(Self::Katakana),
            Key::ConvertHalfwidthAscii => Some(Self::HalfwidthAscii),
            _ => None,
        }
    }
}

/// Replay raw ASCII characters through a fresh `Romaji` buffer to align raw
/// input length after `Romaji::backspace`.
fn replay_romaji(raw: &str, ascii_punctuation: bool) -> (String, String) {
    let mut r = Romaji::new();
    for c in raw.chars() {
        if ascii_punctuation && SENTENCE_PUNCTUATION.contains(c) {
            r.push_literal(c);
        } else {
            r.push(c);
        }
    }
    let preedit = r.preedit();
    let flushed = r.flush();
    (preedit, flushed)
}

/// A conversion in progress: the reading and its candidates.
#[derive(Debug)]
struct Conversion {
    reading: String,
    saved_romaji: Romaji,
    saved_raw: String,
    candidates: Vec<String>,
    selected: usize,
}

impl Conversion {
    fn current(&self) -> &str {
        &self.candidates[self.selected]
    }
}

/// Romaji input to kana, with dictionary conversion.
///
/// While composing: Enter commits the kana (and is consumed), Space starts a
/// conversion, F6/F7/F10 preview hiragana/katakana/halfwidth ASCII, Escape
/// cancels, Backspace edits. While converting: Space/Down and Up move through
/// the candidates, PageDown/PageUp jump a page, Enter commits the chosen one,
/// Escape or Backspace go back to the kana, a digit 1-9 picks that candidate
/// of the page being shown, and any other key commits the chosen candidate first.
///
/// For keys it does not consume (`handled == false`), `commit` holds finished
/// text that the frontend must insert before forwarding the key.
pub struct JapaneseEngine {
    romaji: Romaji,
    raw_input: String,
    quick_mode: Option<QuickMode>,
    mode: KanaMode,
    punctuation_style: PunctuationStyle,
    commit_punctuation: bool,
    quick_conversion_keys: bool,
    page_size: usize,
    dictionary: Box<dyn Dictionary>,
    conversion: Option<Conversion>,
    warned_missing_dict: bool,
    learning_enabled: bool,
    learning_path: Option<PathBuf>,
    learning: LearningHistory,
    learning_stamp: Option<(SystemTime, u64)>,
}

impl Default for JapaneseEngine {
    fn default() -> Self {
        Self {
            romaji: Romaji::new(),
            raw_input: String::new(),
            quick_mode: None,
            mode: KanaMode::default(),
            punctuation_style: PunctuationStyle::default(),
            commit_punctuation: true,
            quick_conversion_keys: true,
            page_size: CandidateList::PAGE_SIZE,
            dictionary: Box::new(EmptyDictionary),
            conversion: None,
            warned_missing_dict: false,
            learning_enabled: true,
            learning_path: None,
            learning: LearningHistory::new(),
            learning_stamp: None,
        }
    }
}

impl JapaneseEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_mode(mode: KanaMode) -> Self {
        Self {
            mode,
            ..Self::default()
        }
    }

    /// Use `dictionary` for kana to kanji conversion.
    pub fn with_dictionary(dictionary: Box<dyn Dictionary>) -> Self {
        Self {
            dictionary,
            ..Self::default()
        }
    }

    pub fn with_kana_mode(mut self, mode: KanaMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn with_punctuation_style(mut self, style: PunctuationStyle) -> Self {
        self.punctuation_style = style;
        self
    }

    pub fn with_commit_punctuation(mut self, enabled: bool) -> Self {
        self.commit_punctuation = enabled;
        self
    }

    pub fn with_quick_conversion_keys(mut self, enabled: bool) -> Self {
        self.quick_conversion_keys = enabled;
        self
    }

    pub fn with_page_size(mut self, page_size: usize) -> Self {
        self.page_size = page_size.clamp(CandidateList::MIN_PAGE_SIZE, CandidateList::PAGE_SIZE);
        self
    }

    /// Configure local candidate learning (enabled by default). When `path` is
    /// `None`, learning stays purely in memory (tests).
    pub fn with_learning(mut self, enabled: bool, path: Option<PathBuf>) -> Self {
        self.learning_enabled = enabled;
        self.learning_path = path;
        self.learning_stamp = None;
        self.sync_learning();
        self
    }

    pub fn set_mode(&mut self, mode: KanaMode) {
        self.mode = mode;
    }

    pub fn set_learning(&mut self, enabled: bool) {
        self.learning_enabled = enabled;
    }

    fn sync_learning(&mut self) {
        let Some(path) = &self.learning_path else {
            return;
        };
        let Ok(meta) = std::fs::metadata(path) else {
            // Deleted (for example via "Clear history" in Settings) or absent.
            self.learning.clear();
            self.learning_stamp = None;
            return;
        };
        let stamp = meta.modified().ok().map(|modified| (modified, meta.len()));
        if stamp.is_none() || stamp != self.learning_stamp {
            self.learning = LearningHistory::load_from(path);
            self.learning_stamp = stamp;
        }
    }

    fn commit_conversion(&mut self) -> String {
        let conv = self.conversion.take().expect("active conversion");
        self.raw_input.clear();
        self.quick_mode = None;
        let chosen = conv.current().to_string();
        if self.learning_enabled {
            self.sync_learning();
            if self.learning.record(&conv.reading, &chosen)
                && let Some(path) = &self.learning_path
                && self.learning.save_to(path).is_ok()
                && let Ok(meta) = std::fs::metadata(path)
            {
                self.learning_stamp = meta.modified().ok().map(|modified| (modified, meta.len()));
            }
        }
        chosen
    }

    fn render(&self, text: String) -> String {
        match self.mode {
            KanaMode::Hiragana => text,
            KanaMode::Katakana => to_katakana(&text),
        }
    }

    fn quick_text(&self, quick: QuickMode) -> String {
        let mut copy = self.romaji.clone();
        let hiragana = copy.flush();
        match quick {
            QuickMode::Hiragana => hiragana,
            QuickMode::Katakana => to_katakana(&hiragana),
            QuickMode::HalfwidthAscii => self.raw_input.clone(),
        }
    }

    fn sync_raw_after_backspace(&mut self) {
        if self.romaji.is_empty() {
            self.raw_input.clear();
            return;
        }
        let ascii_punct = self.punctuation_style == PunctuationStyle::Ascii;
        let target = self.romaji.preedit();
        let original = self.raw_input.clone();
        let mut candidate = original.clone();
        while !candidate.is_empty() {
            let (preedit, flushed) = replay_romaji(&candidate, ascii_punct);
            if preedit == target || flushed == target {
                self.raw_input = candidate;
                return;
            }
            candidate.pop();
        }
        // Backspace split a multi-kana syllable (e.g. "kya" -> "きゃ" -> "き" or
        // "kitte" -> "きって" -> "きっ"). Keep the longest cleanly-resolved
        // prefix of `original` and spell the remaining kana suffix in romaji so
        // F10 never empties `raw_input` or loses composed text.
        let mut prefix = original.clone();
        let mut matched_bytes = 0usize;
        while !prefix.is_empty() {
            let (preedit, flushed) = replay_romaji(&prefix, ascii_punct);
            if !preedit.is_empty() && preedit == flushed && target.starts_with(&preedit) {
                matched_bytes = preedit.len();
                break;
            }
            prefix.pop();
        }
        let mut first_orig_char = original[prefix.len()..].chars().next();
        for ch in target[matched_bytes..].chars() {
            let mut buf = [0u8; 4];
            let s = ch.encode_utf8(&mut buf);
            if let Some((romaji, _)) = crate::table::ROMAJI.iter().find(|(_, k)| *k == s) {
                let mut romaji_chars = romaji.chars();
                if let Some(first) = romaji_chars.next() {
                    if first_orig_char.take().is_some_and(|orig| {
                        orig.is_ascii_uppercase() && orig.to_ascii_lowercase() == first
                    }) {
                        prefix.push(first.to_ascii_uppercase());
                    } else {
                        prefix.push(first);
                    }
                    prefix.push_str(romaji_chars.as_str());
                }
            } else {
                first_orig_char = None;
                prefix.push(ch);
            }
        }
        self.raw_input = prefix;
    }

    fn push_reading_char(&mut self, c: char) {
        if self.punctuation_style == PunctuationStyle::Ascii && SENTENCE_PUNCTUATION.contains(c) {
            self.romaji.push_literal(c);
        } else {
            self.romaji.push(c);
        }
        self.raw_input.push(c);
    }

    fn output(&self, commit: String, handled: bool) -> EngineOutput {
        if let Some(conv) = &self.conversion {
            let text = conv.current().to_string();
            let mut preedit = Preedit::new(text.clone());
            preedit.highlight = Some(0..text.chars().count());
            return EngineOutput {
                commit,
                preedit,
                candidates: Some(CandidateList {
                    items: conv.candidates.clone(),
                    selected: conv.selected,
                    annotations: Vec::new(),
                    reading: conv.reading.clone(),
                    page_size: self.page_size,
                }),
                notice: None,
                handled,
            };
        }
        let text = match self.quick_mode {
            Some(quick) => self.quick_text(quick),
            None => self.render(self.romaji.preedit()),
        };
        let mut preedit = Preedit::new(text.clone());
        if self.quick_mode.is_some() && !text.is_empty() {
            preedit.highlight = Some(0..text.chars().count());
        }
        EngineOutput {
            commit,
            preedit,
            candidates: None,
            notice: None,
            handled,
        }
    }

    /// Finish whatever is in progress and return the text to commit.
    fn finish(&mut self) -> String {
        if let Some(conv) = self.conversion.take() {
            self.raw_input.clear();
            self.quick_mode = None;
            return conv.current().to_string();
        }
        if let Some(quick) = self.quick_mode.take() {
            let text = self.quick_text(quick);
            self.romaji.reset();
            self.raw_input.clear();
            return text;
        }
        let text = self.romaji.flush();
        self.raw_input.clear();
        self.render(text)
    }

    /// Begin converting the kana typed so far.
    fn start_conversion(&mut self) -> Option<CandidateNotice> {
        self.quick_mode = None;
        let mut saved_romaji = self.romaji.clone();
        let saved_raw = self.raw_input.clone();
        let reading = self.romaji.flush();
        // A trailing lone 'n' became 'ん' when starting conversion; if the user
        // cancels back to the reading, keep that 'ん' as kana rather than a
        // waiting 'n', while preserving any other incomplete romaji prefix.
        if saved_romaji.preedit().ends_with('n') && reading.ends_with('ん') {
            saved_romaji.restore(&reading);
        }
        let mut candidates = self.dictionary.lookup(&reading);
        let notice = if !self.dictionary.is_available() && !self.warned_missing_dict {
            self.warned_missing_dict = true;
            Some(CandidateNotice::DictionaryMissing)
        } else {
            None
        };
        // Kana is always an option, after what the dictionary suggests.
        let fallbacks = match self.mode {
            KanaMode::Hiragana => [reading.clone(), to_katakana(&reading)],
            KanaMode::Katakana => [to_katakana(&reading), reading.clone()],
        };
        for fallback in fallbacks {
            if !candidates.contains(&fallback) {
                candidates.push(fallback);
            }
        }
        if self.learning_enabled {
            self.sync_learning();
            self.learning.promote(&reading, &mut candidates);
        }
        self.conversion = Some(Conversion {
            reading,
            saved_romaji,
            saved_raw,
            candidates,
            selected: 0,
        });
        notice
    }

    /// Give up the conversion and return to editing the kana.
    fn cancel_conversion(&mut self) {
        if let Some(conv) = self.conversion.take() {
            self.romaji = conv.saved_romaji;
            self.raw_input = conv.saved_raw;
            self.quick_mode = None;
        }
    }

    fn move_selection(&mut self, forward: bool) {
        if let Some(conv) = &mut self.conversion {
            let n = conv.candidates.len();
            conv.selected = if forward {
                (conv.selected + 1) % n
            } else {
                (conv.selected + n - 1) % n
            };
        }
    }

    /// Jump to the first candidate of the next or previous page (the last
    /// candidate when there is no further page). The candidate window shows
    /// `self.page_size` candidates at a time, numbered from 1 on every page.
    fn move_page(&mut self, forward: bool) {
        if let Some(conv) = &mut self.conversion {
            let size = self.page_size;
            let page = conv.selected / size;
            conv.selected = if forward {
                ((page + 1) * size).min(conv.candidates.len() - 1)
            } else {
                page.saturating_sub(1) * size
            };
        }
    }

    fn process_converting(&mut self, event: KeyEvent) -> EngineOutput {
        if self.quick_conversion_keys
            && let Some(quick) = QuickMode::from_key(event.key)
        {
            self.cancel_conversion();
            self.quick_mode = Some(quick);
            return self.output(String::new(), true);
        }
        match event.key {
            Key::Space | Key::Down => {
                self.move_selection(true);
                self.output(String::new(), true)
            }
            Key::Up => {
                self.move_selection(false);
                self.output(String::new(), true)
            }
            Key::PageDown | Key::PageUp => {
                self.move_page(event.key == Key::PageDown);
                self.output(String::new(), true)
            }
            Key::Left | Key::Right => self.output(String::new(), true),
            Key::Enter => {
                let commit = self.commit_conversion();
                self.output(commit, true)
            }
            Key::Escape | Key::Backspace => {
                self.cancel_conversion();
                self.output(String::new(), true)
            }
            Key::Char(c @ '1'..='9') => {
                // The number on screen counts from 1 on the page being shown.
                // A number beyond the candidates on this page is ignored (same
                // as Korean Hanja), never committing a different candidate.
                let offset = c as usize - '1' as usize;
                let size = self.page_size;
                let (page_start, count) = self
                    .conversion
                    .as_ref()
                    .map_or((0, 0), |c| (c.selected / size * size, c.candidates.len()));
                let index = page_start + offset;
                if offset < size && index < count {
                    if let Some(conv) = &mut self.conversion {
                        conv.selected = index;
                    }
                    let commit = self.commit_conversion();
                    self.output(commit, true)
                } else {
                    self.output(String::new(), true)
                }
            }
            Key::Char(c) if SENTENCE_PUNCTUATION.contains(c) && self.commit_punctuation => {
                let mut commit = self.commit_conversion();
                self.push_reading_char(c);
                commit.push_str(&self.finish());
                self.output(commit, true)
            }
            Key::Char(c) if c.is_ascii_alphabetic() || PUNCTUATION.contains(c) => {
                // Typing on: commit the choice and start the next word or mark.
                let commit = self.commit_conversion();
                self.push_reading_char(c);
                self.output(commit, true)
            }
            _ => {
                let commit = self.finish();
                self.output(commit, false)
            }
        }
    }

    fn accepts_reading_char(&self, c: char) -> bool {
        c.is_ascii_alphabetic()
            || PUNCTUATION.contains(c)
            || (c == '\''
                && self.conversion.is_none()
                && self.quick_mode.is_none()
                && self.romaji.pending_is_n())
    }
}

impl InputEngine for JapaneseEngine {
    fn process_key(&mut self, event: KeyEvent) -> EngineOutput {
        // Shortcuts are not text: finish and pass through.
        if event.modifiers.any() {
            let commit = self.finish();
            return self.output(commit, false);
        }

        if self.conversion.is_some() {
            return self.process_converting(event);
        }

        let composing = !self.romaji.is_empty();
        if self.quick_conversion_keys
            && let Some(quick) = QuickMode::from_key(event.key)
        {
            if composing {
                self.quick_mode = Some(quick);
                return self.output(String::new(), true);
            }
            return self.output(String::new(), false);
        }
        match event.key {
            Key::Space if composing => {
                let notice = self.start_conversion();
                let mut out = self.output(String::new(), true);
                out.notice = notice;
                out
            }
            Key::Char(c) if SENTENCE_PUNCTUATION.contains(c) && self.commit_punctuation => {
                let mut commit = if self.quick_mode.is_some() {
                    self.finish()
                } else {
                    String::new()
                };
                self.push_reading_char(c);
                commit.push_str(&self.finish());
                self.output(commit, true)
            }
            Key::Char(c) if self.accepts_reading_char(c) => {
                let commit = if self.quick_mode.is_some() {
                    self.finish()
                } else {
                    String::new()
                };
                self.push_reading_char(c);
                self.output(commit, true)
            }
            Key::Backspace => {
                if self.quick_mode.take().is_some() {
                    return self.output(String::new(), true);
                }
                let handled = self.romaji.backspace();
                if handled {
                    self.sync_raw_after_backspace();
                }
                self.output(String::new(), handled)
            }
            Key::Enter if composing => {
                let commit = self.finish();
                self.output(commit, true)
            }
            Key::Escape if composing => {
                if self.quick_mode.take().is_some() {
                    return self.output(String::new(), true);
                }
                self.romaji.reset();
                self.raw_input.clear();
                self.output(String::new(), true)
            }
            _ => {
                let commit = self.finish();
                self.output(commit, false)
            }
        }
    }

    fn wants_key(&self, event: KeyEvent) -> bool {
        // Anything in progress is finished or edited by whatever key comes.
        if self.conversion.is_some() || !self.romaji.is_empty() {
            return true;
        }
        // Otherwise only a key that starts a reading does anything.
        !event.modifiers.any()
            && matches!(event.key, Key::Char(c) if c.is_ascii_alphabetic() || PUNCTUATION.contains(c))
    }

    fn takes_key(&self, event: KeyEvent) -> bool {
        if event.modifiers.any() {
            return false;
        }
        let reading = matches!(event.key, Key::Char(c) if self.accepts_reading_char(c));
        if self.conversion.is_some() {
            let converting_reading = matches!(
                event.key,
                Key::Char(c) if c.is_ascii_alphabetic() || PUNCTUATION.contains(c)
            );
            return converting_reading
                || (self.quick_conversion_keys && QuickMode::from_key(event.key).is_some())
                || matches!(
                    event.key,
                    Key::Space
                        | Key::Down
                        | Key::Up
                        | Key::PageDown
                        | Key::PageUp
                        | Key::Left
                        | Key::Right
                        | Key::Enter
                        | Key::Escape
                        | Key::Backspace
                        | Key::Char('1'..='9')
                );
        }
        let composing = !self.romaji.is_empty();
        if self.quick_conversion_keys && QuickMode::from_key(event.key).is_some() {
            return composing;
        }
        match event.key {
            Key::Space | Key::Backspace | Key::Enter | Key::Escape => composing,
            _ => reading,
        }
    }

    fn reset(&mut self) {
        self.conversion = None;
        self.romaji.reset();
        self.raw_input.clear();
        self.quick_mode = None;
    }

    fn flush(&mut self) -> String {
        self.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ime_core::Modifiers;

    /// Type keys and return (all commits, final preedit).
    fn type_keys(e: &mut JapaneseEngine, keys: &str) -> (String, String) {
        let mut committed = String::new();
        let mut preedit = String::new();
        for c in keys.chars() {
            let out = e.process_key(KeyEvent::ch(c));
            committed.push_str(&out.commit);
            preedit = out.preedit.text;
        }
        (committed, preedit)
    }

    #[test]
    fn composes_kana_in_the_preedit() {
        let mut e = JapaneseEngine::new();
        assert_eq!(type_keys(&mut e, "nihon"), (String::new(), "にほn".into()));
    }

    #[test]
    fn enter_commits_and_is_consumed() {
        let mut e = JapaneseEngine::new();
        type_keys(&mut e, "nihongo");
        let out = e.process_key(KeyEvent::new(Key::Enter));
        assert_eq!(out.commit, "にほんご");
        assert!(out.handled);
        assert!(out.preedit.is_empty());
    }

    #[test]
    fn enter_without_composition_is_forwarded() {
        let mut e = JapaneseEngine::new();
        let out = e.process_key(KeyEvent::new(Key::Enter));
        assert!(!out.handled);
        assert!(out.commit.is_empty());
    }

    #[test]
    fn space_without_composition_is_forwarded() {
        let mut e = JapaneseEngine::new();
        let out = e.process_key(KeyEvent::new(Key::Space));
        assert!(!out.handled);
        assert!(out.commit.is_empty());
        assert!(out.candidates.is_none());
    }

    #[test]
    fn trailing_n_becomes_n_on_commit() {
        let mut e = JapaneseEngine::new();
        type_keys(&mut e, "han");
        assert_eq!(e.process_key(KeyEvent::new(Key::Enter)).commit, "はん");
    }

    #[test]
    fn escape_cancels_the_composition() {
        let mut e = JapaneseEngine::new();
        type_keys(&mut e, "kana");
        let out = e.process_key(KeyEvent::new(Key::Escape));
        assert!(out.handled && out.commit.is_empty() && out.preedit.is_empty());
        // With nothing composed, Escape goes to the application.
        assert!(!e.process_key(KeyEvent::new(Key::Escape)).handled);
    }

    #[test]
    fn backspace_edits_then_passes_through() {
        let mut e = JapaneseEngine::new();
        type_keys(&mut e, "ka");
        let out = e.process_key(KeyEvent::new(Key::Backspace));
        assert!(out.handled && out.preedit.is_empty());
        assert!(!e.process_key(KeyEvent::new(Key::Backspace)).handled);
    }

    #[test]
    fn digits_flush_and_pass_through() {
        let mut e = JapaneseEngine::new();
        type_keys(&mut e, "ka");
        let out = e.process_key(KeyEvent::ch('1'));
        assert_eq!(out.commit, "か");
        assert!(!out.handled);
    }

    #[test]
    fn word_marks_join_the_composition() {
        let mut e = JapaneseEngine::new();
        assert_eq!(type_keys(&mut e, "a-"), (String::new(), "あー".into()));
        e.reset();
        assert_eq!(type_keys(&mut e, "a/"), (String::new(), "あ・".into()));
        e.reset();
        assert_eq!(type_keys(&mut e, "a~"), (String::new(), "あ〜".into()));
    }

    #[test]
    fn shortcuts_pass_through() {
        let mut e = JapaneseEngine::new();
        type_keys(&mut e, "ka");
        let ctrl_c = KeyEvent {
            key: Key::Char('c'),
            modifiers: Modifiers {
                ctrl: true,
                ..Modifiers::NONE
            },
        };
        let out = e.process_key(ctrl_c);
        assert_eq!(out.commit, "か");
        assert!(!out.handled);
    }

    #[test]
    fn katakana_mode_converts_preedit_and_commit() {
        let mut e = JapaneseEngine::with_mode(KanaMode::Katakana);
        let (_, preedit) = type_keys(&mut e, "nihon");
        assert_eq!(preedit, "ニホn");
        assert_eq!(e.flush(), "ニホン");
    }

    #[test]
    fn reset_drops_the_composition() {
        let mut e = JapaneseEngine::new();
        type_keys(&mut e, "ka");
        e.reset();
        assert_eq!(e.flush(), "");
    }

    // ---- conversion -------------------------------------------------------

    use crate::dictionary::MemoryDictionary;

    fn engine_with_dictionary() -> JapaneseEngine {
        let (dict, _) =
            MemoryDictionary::parse("にほん\t日本,二本\nにほんご\t日本語\nかな\t仮名,かな\n");
        JapaneseEngine::with_dictionary(Box::new(dict))
    }

    fn key(e: &mut JapaneseEngine, key: Key) -> EngineOutput {
        e.process_key(KeyEvent::new(key))
    }

    #[test]
    fn space_starts_a_conversion_with_dictionary_then_kana_candidates() {
        let mut e = engine_with_dictionary();
        type_keys(&mut e, "nihon");
        let out = key(&mut e, Key::Space);
        assert!(out.handled && out.commit.is_empty());
        assert_eq!(out.preedit.text, "日本");
        assert_eq!(out.preedit.highlight, Some(0..2));
        let list = out.candidates.unwrap();
        assert_eq!(list.items, ["日本", "二本", "にほん", "ニホン"]);
        assert_eq!(list.selected, 0);
    }

    #[test]
    fn the_candidate_list_keeps_the_reading_while_the_preedit_shows_the_choice() {
        let mut e = engine_with_dictionary();
        type_keys(&mut e, "nihon");
        let out = key(&mut e, Key::Space);
        assert_eq!(out.preedit.text, "日本");
        assert_eq!(out.candidates.unwrap().reading, "にほん");
        let out = key(&mut e, Key::Space);
        assert_eq!(out.preedit.text, "二本");
        assert_eq!(out.candidates.unwrap().reading, "にほん");
        // Back at the kana the reading is the preedit and no list remains.
        let out = key(&mut e, Key::Escape);
        assert_eq!(out.preedit.text, "にほん");
        assert!(out.candidates.is_none());
    }

    #[test]
    fn unknown_words_offer_hiragana_then_katakana() {
        let mut e = JapaneseEngine::new();
        type_keys(&mut e, "kuruma");
        let out = key(&mut e, Key::Space);
        assert_eq!(out.preedit.text, "くるま");
        assert_eq!(out.candidates.unwrap().items, ["くるま", "クルマ"]);
    }

    #[test]
    fn a_dictionary_candidate_equal_to_the_reading_is_not_repeated() {
        let mut e = engine_with_dictionary();
        type_keys(&mut e, "kana");
        let out = key(&mut e, Key::Space);
        assert_eq!(out.candidates.unwrap().items, ["仮名", "かな", "カナ"]);
    }

    #[test]
    fn trailing_n_is_part_of_the_reading() {
        let mut e = engine_with_dictionary();
        type_keys(&mut e, "nihon");
        // The waiting "n" must count as ん before the lookup.
        assert_eq!(key(&mut e, Key::Space).preedit.text, "日本");
    }

    #[test]
    fn space_and_down_move_forward_and_wrap_up_moves_back() {
        let mut e = engine_with_dictionary();
        type_keys(&mut e, "nihon");
        key(&mut e, Key::Space);
        assert_eq!(key(&mut e, Key::Space).preedit.text, "二本");
        assert_eq!(key(&mut e, Key::Down).preedit.text, "にほん");
        assert_eq!(key(&mut e, Key::Down).preedit.text, "ニホン");
        assert_eq!(key(&mut e, Key::Space).preedit.text, "日本"); // wrapped
        assert_eq!(key(&mut e, Key::Up).preedit.text, "ニホン"); // wrapped back
        assert_eq!(key(&mut e, Key::Up).candidates.unwrap().selected, 2);
    }

    #[test]
    fn enter_commits_the_selected_candidate() {
        let mut e = engine_with_dictionary();
        type_keys(&mut e, "nihon");
        key(&mut e, Key::Space);
        key(&mut e, Key::Space);
        let out = key(&mut e, Key::Enter);
        assert_eq!(out.commit, "二本");
        assert!(out.handled && out.preedit.is_empty() && out.candidates.is_none());
    }

    #[test]
    fn escape_returns_to_the_kana() {
        let mut e = engine_with_dictionary();
        type_keys(&mut e, "nihon");
        key(&mut e, Key::Space);
        let out = key(&mut e, Key::Escape);
        assert!(out.handled && out.candidates.is_none());
        assert_eq!(out.preedit.text, "にほん");
        // And editing continues from there.
        assert_eq!(type_keys(&mut e, "go"), (String::new(), "にほんご".into()));
        assert_eq!(key(&mut e, Key::Enter).commit, "にほんご");
    }

    #[test]
    fn backspace_also_returns_to_the_kana_without_deleting() {
        let mut e = engine_with_dictionary();
        type_keys(&mut e, "nihon");
        key(&mut e, Key::Space);
        let out = key(&mut e, Key::Backspace);
        assert!(out.handled);
        assert_eq!(out.preedit.text, "にほん");
    }

    #[test]
    fn typing_a_letter_commits_the_choice_and_starts_a_new_word() {
        let mut e = engine_with_dictionary();
        type_keys(&mut e, "nihon");
        key(&mut e, Key::Space);
        let out = e.process_key(KeyEvent::ch('k'));
        assert_eq!(out.commit, "日本");
        assert!(out.handled);
        assert_eq!(out.preedit.text, "k");
        assert!(out.candidates.is_none());
    }

    #[test]
    fn sentence_punctuation_commits_immediately_while_word_marks_compose() {
        // Idle sentence punctuation commits immediately without needing Enter.
        let mut e = JapaneseEngine::new();
        for (ch, expected) in [
            (',', "、"),
            ('.', "。"),
            ('?', "？"),
            ('!', "！"),
            ('[', "「"),
            (']', "」"),
        ] {
            let out = e.process_key(KeyEvent::ch(ch));
            assert!(out.handled);
            assert_eq!(out.commit, expected);
            assert!(out.preedit.is_empty());
        }

        // Composing text + '.' commits kana + '。' immediately (pending 'n' -> 'ん').
        type_keys(&mut e, "nihon");
        let out = e.process_key(KeyEvent::ch('.'));
        assert!(out.handled);
        assert_eq!(out.commit, "にほん。");
        assert!(out.preedit.is_empty());

        // Long vowel mark '-' stays in the reading.
        assert_eq!(type_keys(&mut e, "ra-men"), ("".into(), "らーめn".into()));
        assert_eq!(e.flush(), "らーめん");

        // Converting + '.' commits candidate + '。' immediately.
        let mut e = engine_with_dictionary();
        type_keys(&mut e, "nihon");
        key(&mut e, Key::Space);
        let out = e.process_key(KeyEvent::ch('.'));
        assert_eq!(out.commit, "日本。");
        assert!(out.handled);
        assert!(out.preedit.is_empty());
        assert!(out.candidates.is_none());

        // Converting + '-' commits candidate and starts a new reading.
        type_keys(&mut e, "nihon");
        key(&mut e, Key::Space);
        let out = e.process_key(KeyEvent::ch('-'));
        assert_eq!(out.commit, "日本");
        assert!(out.handled);
        assert_eq!(out.preedit.text, "ー");
        assert!(out.candidates.is_none());
    }

    #[test]
    fn escape_restores_incomplete_romaji_prefix_for_continued_typing() {
        let mut e = engine_with_dictionary();
        type_keys(&mut e, "nihok");
        key(&mut e, Key::Space);
        let out = key(&mut e, Key::Escape);
        assert!(out.handled && out.candidates.is_none());
        assert_eq!(out.preedit.text, "にほk");
        let out = e.process_key(KeyEvent::ch('a'));
        assert_eq!(out.preedit.text, "にほか");
    }

    #[test]
    fn katakana_mode_offers_katakana_before_hiragana_on_conversion() {
        let mut e = JapaneseEngine::with_mode(KanaMode::Katakana);
        type_keys(&mut e, "kuruma");
        let out = key(&mut e, Key::Space);
        assert_eq!(out.preedit.text, "クルマ");
        assert_eq!(out.candidates.unwrap().items, ["クルマ", "くるま"]);
    }

    #[test]
    fn a_digit_picks_that_candidate() {
        let mut e = engine_with_dictionary();
        type_keys(&mut e, "nihon");
        key(&mut e, Key::Space);
        let out = e.process_key(KeyEvent::ch('2'));
        assert_eq!(out.commit, "二本");
        assert!(out.handled);
    }

    #[test]
    fn a_digit_without_such_a_candidate_is_ignored_without_committing() {
        let mut e = engine_with_dictionary();
        type_keys(&mut e, "nihon");
        key(&mut e, Key::Space);
        let out = e.process_key(KeyEvent::ch('9'));
        assert!(out.commit.is_empty());
        assert!(out.handled);
        assert_eq!(out.preedit.text, "日本");
        assert!(out.candidates.is_some());
    }

    /// "かな" with 20 dictionary candidates, so 22 with the two kana ones:
    /// three pages of 9, 9 and 4.
    fn engine_with_many_candidates() -> JapaneseEngine {
        let words: Vec<String> = (1..=20).map(|n| format!("案{n}")).collect();
        let (dict, _) = MemoryDictionary::parse(&format!("かな\t{}\n", words.join(",")));
        JapaneseEngine::with_dictionary(Box::new(dict))
    }

    fn selected(out: &EngineOutput) -> usize {
        out.candidates.as_ref().expect("candidates").selected
    }

    #[test]
    fn page_keys_jump_a_page_and_show_that_candidate() {
        let mut e = engine_with_many_candidates();
        type_keys(&mut e, "kana");
        let out = key(&mut e, Key::Space);
        assert_eq!(out.candidates.as_ref().unwrap().items.len(), 22);
        assert_eq!(selected(&out), 0);

        let out = key(&mut e, Key::PageDown);
        assert!(out.handled && out.commit.is_empty());
        assert_eq!(selected(&out), 9);
        assert_eq!(out.preedit.text, "案10");

        assert_eq!(selected(&key(&mut e, Key::PageDown)), 18);
        // No further page: stay on the last page, at its end.
        assert_eq!(selected(&key(&mut e, Key::PageDown)), 21);
        assert_eq!(selected(&key(&mut e, Key::PageDown)), 21);

        assert_eq!(selected(&key(&mut e, Key::PageUp)), 9);
        assert_eq!(selected(&key(&mut e, Key::PageUp)), 0);
        assert_eq!(selected(&key(&mut e, Key::PageUp)), 0);
    }

    #[test]
    fn page_keys_work_from_the_middle_of_a_page() {
        let mut e = engine_with_many_candidates();
        type_keys(&mut e, "kana");
        key(&mut e, Key::Space);
        for _ in 0..12 {
            key(&mut e, Key::Down);
        }
        // Candidate 12 is on the second page (9..18).
        assert_eq!(selected(&key(&mut e, Key::PageUp)), 0);
        for _ in 0..12 {
            key(&mut e, Key::Down);
        }
        assert_eq!(selected(&key(&mut e, Key::PageDown)), 18);
    }

    #[test]
    fn a_digit_counts_from_the_first_candidate_of_the_shown_page() {
        let mut e = engine_with_many_candidates();
        type_keys(&mut e, "kana");
        key(&mut e, Key::Space);
        key(&mut e, Key::PageDown);
        // The window shows candidates 10..18 as 1..9: "2" is the 11th.
        let out = e.process_key(KeyEvent::ch('2'));
        assert_eq!(out.commit, "案11");
        assert!(out.handled && out.candidates.is_none());
    }

    #[test]
    fn a_digit_on_the_short_last_page_stops_at_its_last_candidate() {
        let mut e = engine_with_many_candidates();
        type_keys(&mut e, "kana");
        key(&mut e, Key::Space);
        key(&mut e, Key::PageDown);
        key(&mut e, Key::PageDown);
        // The last page shows 4 candidates, so "4" is the last one...
        let out = e.process_key(KeyEvent::ch('4'));
        assert_eq!(out.commit, "カナ");
        assert!(out.handled);
        // ...and "5" is not on the screen at all: keep the candidate window open.
        let mut e = engine_with_many_candidates();
        type_keys(&mut e, "kana");
        key(&mut e, Key::Space);
        key(&mut e, Key::PageDown);
        key(&mut e, Key::PageDown);
        let out = e.process_key(KeyEvent::ch('5'));
        assert!(out.commit.is_empty());
        assert!(out.handled);
        assert_eq!(out.preedit.text, "案19");
        assert!(out.candidates.is_some());
    }

    #[test]
    fn page_keys_outside_a_conversion_go_to_the_application() {
        let mut e = engine_with_many_candidates();
        type_keys(&mut e, "kana");
        // Composing but not converting: the keys are not ours.
        let out = key(&mut e, Key::PageDown);
        assert!(!out.handled);
        assert_eq!(out.commit, "かな");
        // Nothing composed: untouched.
        let out = key(&mut e, Key::PageUp);
        assert!(!out.handled && out.commit.is_empty());
    }

    #[test]
    fn a_short_candidate_list_stays_on_its_only_page() {
        let mut e = engine_with_dictionary();
        type_keys(&mut e, "nihon");
        key(&mut e, Key::Space);
        assert_eq!(selected(&key(&mut e, Key::PageDown)), 3);
        assert_eq!(selected(&key(&mut e, Key::PageUp)), 0);
    }

    #[test]
    fn other_keys_commit_the_choice_and_pass_through() {
        let mut e = engine_with_dictionary();
        type_keys(&mut e, "nihon");
        key(&mut e, Key::Space);
        let out = key(&mut e, Key::Tab);
        assert_eq!(out.commit, "日本");
        assert!(!out.handled);
        assert!(out.preedit.is_empty());
    }

    #[test]
    fn shortcuts_commit_the_choice_and_pass_through() {
        let mut e = engine_with_dictionary();
        type_keys(&mut e, "nihon");
        key(&mut e, Key::Space);
        let ctrl = KeyEvent {
            key: Key::Char('c'),
            modifiers: Modifiers {
                ctrl: true,
                ..Modifiers::NONE
            },
        };
        let out = e.process_key(ctrl);
        assert_eq!(out.commit, "日本");
        assert!(!out.handled);
    }

    #[test]
    fn flush_commits_the_chosen_candidate() {
        let mut e = engine_with_dictionary();
        type_keys(&mut e, "nihon");
        key(&mut e, Key::Space);
        key(&mut e, Key::Space);
        assert_eq!(e.flush(), "二本");
        assert_eq!(e.flush(), "");
    }

    #[test]
    fn wants_key_keeps_its_promise_in_every_state() {
        let keys = |text: &str| -> Vec<KeyEvent> { text.chars().map(KeyEvent::ch).collect() };
        let mut converting = keys("nihon");
        converting.push(KeyEvent::new(Key::Space));
        let mut second = converting.clone();
        second.push(KeyEvent::new(Key::Space));
        let mut quick_kata = keys("nihon");
        quick_kata.push(KeyEvent::new(Key::ConvertKatakana));
        let mut quick_ascii = keys("Nihon");
        quick_ascii.push(KeyEvent::new(Key::ConvertHalfwidthAscii));
        ime_core::contract::check_wants_key(
            &|| {
                Box::new(JapaneseEngine::with_dictionary(Box::new(
                    MemoryDictionary::parse("にほん\t日本,二本\n").0,
                )))
            },
            &[
                vec![],
                keys("n"),
                keys("ni"),
                keys("kan"),
                keys("kan'"),
                keys("nihon"),
                keys("nihongo"),
                quick_kata,
                quick_ascii,
                converting,
                second,
                keys("-"),
            ],
        );
    }

    #[test]
    fn idle_only_the_letters_of_a_reading_are_wanted() {
        let e = JapaneseEngine::new();
        assert!(e.wants_key(KeyEvent::ch('n')));
        assert!(e.wants_key(KeyEvent::ch(',')));
        assert!(!e.wants_key(KeyEvent::ch('\'')));
        assert!(!e.wants_key(KeyEvent::ch('1')));
        assert!(!e.wants_key(KeyEvent::new(Key::Space)));
        assert!(!e.wants_key(KeyEvent::new(Key::Enter)));
        let mut composing = JapaneseEngine::new();
        composing.process_key(KeyEvent::ch('n'));
        assert!(composing.wants_key(KeyEvent::new(Key::Space)));
        assert!(composing.wants_key(KeyEvent::new(Key::Enter)));
    }

    #[test]
    fn apostrophe_disambiguates_pending_n_only() {
        let mut e = JapaneseEngine::new();
        assert_eq!(type_keys(&mut e, "kan'i"), ("".into(), "かんい".into()));
        assert_eq!(e.flush(), "かんい");

        assert_eq!(type_keys(&mut e, "ken'ya"), ("".into(), "けんや".into()));
        assert_eq!(e.flush(), "けんや");

        assert_eq!(type_keys(&mut e, "on'na"), ("".into(), "おんな".into()));
        assert_eq!(e.flush(), "おんな");

        assert_eq!(
            type_keys(&mut e, "kon'nichiha"),
            ("".into(), "こんにちは".into())
        );
        assert_eq!(e.flush(), "こんにちは");

        // Lone apostrophe is passed straight to the app.
        let out = e.process_key(KeyEvent::ch('\''));
        assert!(!out.handled);
        assert_eq!(out.commit, "");
        assert!(out.preedit.is_empty());

        // Apostrophe when not waiting on 'n' finishes the syllable and passes through.
        type_keys(&mut e, "ka");
        let out = e.process_key(KeyEvent::ch('\''));
        assert_eq!(out.commit, "か");
        assert!(!out.handled);
        assert!(out.preedit.is_empty());

        // A second apostrophe after n' passes through after flushing ん.
        type_keys(&mut e, "kan'");
        let out = e.process_key(KeyEvent::ch('\''));
        assert_eq!(out.commit, "かん");
        assert!(!out.handled);
        assert!(out.preedit.is_empty());

        // Apostrophe while converting commits the selected candidate and passes through.
        let mut e = engine_with_dictionary();
        type_keys(&mut e, "nihon");
        key(&mut e, Key::Space);
        let out = e.process_key(KeyEvent::ch('\''));
        assert_eq!(out.commit, "日本");
        assert!(!out.handled);
        assert!(out.preedit.is_empty());
    }

    #[test]
    fn reset_cancels_a_conversion() {
        let mut e = engine_with_dictionary();
        type_keys(&mut e, "nihon");
        key(&mut e, Key::Space);
        e.reset();
        assert_eq!(e.flush(), "");
        let out = key(&mut e, Key::Enter);
        assert!(!out.handled, "nothing left to commit");
    }

    #[test]
    fn missing_dictionary_notifies_once_without_breaking_kana_conversion() {
        let mut e = JapaneseEngine::new();
        type_keys(&mut e, "nihon");
        let first = key(&mut e, Key::Space);
        assert_eq!(first.notice, Some(CandidateNotice::DictionaryMissing));
        assert!(first.candidates.is_some(), "kana candidates stay available");
        let moved = key(&mut e, Key::Down);
        assert_eq!(moved.notice, None);
        key(&mut e, Key::Enter);
        e.reset();

        type_keys(&mut e, "nihon");
        let second = key(&mut e, Key::Space);
        assert_eq!(second.notice, None, "notice fires only once");
        assert!(second.candidates.is_some());

        let mut with_dict = engine_with_dictionary();
        type_keys(&mut with_dict, "nihon");
        let loaded = key(&mut with_dict, Key::Space);
        assert_eq!(loaded.notice, None);
    }

    #[test]
    fn learning_promotes_last_choice_persists_and_respects_clear_or_off() {
        let dir =
            std::env::temp_dir().join(format!("easime-engine-learning-{}", std::process::id()));
        let path = dir.join("japanese-learning.tsv");
        let _ = std::fs::remove_dir_all(&dir);

        let mut e = JapaneseEngine::with_dictionary(Box::new(
            MemoryDictionary::parse("はし\t橋,端,箸\n").0,
        ))
        .with_learning(true, Some(path.clone()));
        type_keys(&mut e, "hashi");
        let first = key(&mut e, Key::Space).candidates.unwrap();
        assert_eq!(&first.items[..3], ["橋", "端", "箸"]);
        // Pick "箸" (index 2).
        key(&mut e, Key::Down);
        key(&mut e, Key::Down);
        assert_eq!(key(&mut e, Key::Enter).commit, "箸");

        // Next conversion promotes "箸" to slot 0 (even in a fresh engine).
        let mut second_engine = JapaneseEngine::with_dictionary(Box::new(
            MemoryDictionary::parse("はし\t橋,端,箸\n").0,
        ))
        .with_learning(true, Some(path.clone()));
        type_keys(&mut second_engine, "hashi");
        let promoted = key(&mut second_engine, Key::Space).candidates.unwrap();
        assert_eq!(&promoted.items[..3], ["箸", "橋", "端"]);
        // Escape cancels without changing the learned order.
        key(&mut second_engine, Key::Escape);
        second_engine.reset();

        // Deleting the file ("Clear history" in Settings) takes effect at once.
        std::fs::remove_file(&path).unwrap();
        type_keys(&mut second_engine, "hashi");
        let cleared = key(&mut second_engine, Key::Space).candidates.unwrap();
        assert_eq!(&cleared.items[..3], ["橋", "端", "箸"]);

        // Disabled learning neither records nor promotes.
        second_engine.set_learning(false);
        key(&mut second_engine, Key::Down);
        assert_eq!(key(&mut second_engine, Key::Enter).commit, "端");
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn quick_conversion_keys_f6_f7_f10_preserve_raw_and_passthrough_when_idle() {
        let mut e =
            JapaneseEngine::with_dictionary(Box::new(MemoryDictionary::parse("にほん\t日本\n").0));
        for k in [
            Key::ConvertHiragana,
            Key::ConvertKatakana,
            Key::ConvertHalfwidthAscii,
        ] {
            assert!(!e.takes_key(KeyEvent::new(k)));
            assert!(!e.wants_key(KeyEvent::new(k)));
            assert!(!key(&mut e, k).handled);
        }

        // Mixed-case raw ASCII stays intact across F6 -> F7 -> F10 -> F6.
        type_keys(&mut e, "Nihon");
        let hira = key(&mut e, Key::ConvertHiragana);
        assert!(hira.handled);
        assert_eq!(hira.preedit.text, "にほん");
        let kata = key(&mut e, Key::ConvertKatakana);
        assert_eq!(kata.preedit.text, "ニホン");
        let ascii = key(&mut e, Key::ConvertHalfwidthAscii);
        assert_eq!(ascii.preedit.text, "Nihon");
        assert_eq!(key(&mut e, Key::Enter).commit, "Nihon");

        // Works while candidate conversion is open too, closing candidates cleanly.
        type_keys(&mut e, "nihon");
        assert!(key(&mut e, Key::Space).candidates.is_some());
        let kata = key(&mut e, Key::ConvertKatakana);
        assert!(kata.candidates.is_none());
        assert_eq!(kata.preedit.text, "ニホン");
        assert_eq!(
            key(&mut e, Key::ConvertHalfwidthAscii).preedit.text,
            "nihon"
        );
        // Escape returns to composing, next Escape drops composing.
        let back = key(&mut e, Key::Escape);
        assert_eq!(back.preedit.text, "にほん");
        assert_eq!(key(&mut e, Key::Escape).preedit.text, "");

        // Typing on commits the quick-converted text first.
        type_keys(&mut e, "nihon");
        assert_eq!(key(&mut e, Key::ConvertKatakana).preedit.text, "ニホン");
        let next = key(&mut e, Key::Char('g'));
        assert_eq!(next.commit, "ニホン");
        assert_eq!(next.preedit.text, "g");
        e.reset();

        // Apostrophe during quick preview commits the preview and passes through
        // even when the underlying romaji ended in a pending 'n'.
        type_keys(&mut e, "nihon");
        assert_eq!(key(&mut e, Key::ConvertKatakana).preedit.text, "ニホン");
        let apos = e.process_key(KeyEvent::ch('\''));
        assert!(!apos.handled);
        assert_eq!(apos.commit, "ニホン");
        assert!(apos.preedit.is_empty());
    }

    #[test]
    fn f10_halfwidth_ascii_survives_backspace_inside_multi_kana_syllables() {
        let mut e = JapaneseEngine::new();
        // "Kya" -> "きゃ"; Backspace removes 'ゃ' leaving 'き'.
        type_keys(&mut e, "Kya");
        assert_eq!(key(&mut e, Key::Backspace).preedit.text, "き");
        let ascii = key(&mut e, Key::ConvertHalfwidthAscii);
        assert_eq!(ascii.preedit.text, "Ki");
        assert_eq!(key(&mut e, Key::Enter).commit, "Ki");

        // "Tokyo" -> "ときょ"; Backspace removes 'ょ' leaving "とき".
        type_keys(&mut e, "Tokyo");
        assert_eq!(key(&mut e, Key::Backspace).preedit.text, "とき");
        assert_eq!(key(&mut e, Key::ConvertHalfwidthAscii).preedit.text, "Toki");
        assert_eq!(key(&mut e, Key::Enter).commit, "Toki");

        // "kitte" -> "きって"; Backspace removes 'て' leaving "きっ".
        type_keys(&mut e, "kitte");
        assert_eq!(key(&mut e, Key::Backspace).preedit.text, "きっ");
        let sokuon_ascii = key(&mut e, Key::ConvertHalfwidthAscii);
        assert!(!sokuon_ascii.preedit.text.is_empty());
        assert!(sokuon_ascii.preedit.text.is_ascii());
        assert_eq!(key(&mut e, Key::Enter).commit, sokuon_ascii.preedit.text);
    }

    #[test]
    fn ascii_punctuation_and_delayed_punctuation_commit_and_quick_key_toggle() {
        // ASCII punctuation with immediate commit.
        let mut ascii = JapaneseEngine::new().with_punctuation_style(PunctuationStyle::Ascii);
        let (committed, preedit) = type_keys(&mut ascii, "nihon.");
        assert_eq!(committed, "にほん.");
        assert!(preedit.is_empty());

        // Delayed punctuation commit keeps punctuation in preedit until Enter.
        let mut delayed = JapaneseEngine::new().with_commit_punctuation(false);
        let (committed, preedit) = type_keys(&mut delayed, "nihon.");
        assert!(committed.is_empty());
        assert_eq!(preedit, "にほん。");
        assert_eq!(key(&mut delayed, Key::Enter).commit, "にほん。");

        // Disabling quick conversion keys commits composition and forwards F6/F7/F10.
        let mut no_quick = JapaneseEngine::new().with_quick_conversion_keys(false);
        type_keys(&mut no_quick, "nihon");
        assert!(!no_quick.takes_key(KeyEvent::new(Key::ConvertKatakana)));
        let f7 = key(&mut no_quick, Key::ConvertKatakana);
        assert!(!f7.handled);
        assert_eq!(f7.commit, "にほん");

        // Custom page_size=5 bounds PageDown and ignores digit '6'.
        let mut dict_text = String::new();
        for i in 1..=8 {
            dict_text.push_str(&format!("こうほ\t候補{i}\n"));
        }
        let mut paged =
            JapaneseEngine::with_dictionary(Box::new(MemoryDictionary::parse(&dict_text).0))
                .with_page_size(5);
        type_keys(&mut paged, "kouho");
        let opened = key(&mut paged, Key::Space).candidates.unwrap();
        assert_eq!(opened.page_size(), 5);
        let ignored = paged.process_key(KeyEvent::ch('6'));
        assert!(ignored.handled && ignored.commit.is_empty() && ignored.candidates.is_some());
        let p2 = key(&mut paged, Key::PageDown).candidates.unwrap();
        assert_eq!(p2.selected, 5);
        assert_eq!(paged.process_key(KeyEvent::ch('1')).commit, opened.items[5]);

        // Contract check with all non-default options active.
        ime_core::contract::check_wants_key(
            &|| {
                Box::new(
                    JapaneseEngine::with_dictionary(Box::new(
                        MemoryDictionary::parse("にほん\t日本\n").0,
                    ))
                    .with_kana_mode(KanaMode::Katakana)
                    .with_punctuation_style(PunctuationStyle::Ascii)
                    .with_commit_punctuation(false)
                    .with_quick_conversion_keys(false)
                    .with_page_size(5),
                )
            },
            &[
                vec![],
                vec![KeyEvent::ch('n'), KeyEvent::ch('i')],
                vec![
                    KeyEvent::ch('n'),
                    KeyEvent::ch('i'),
                    KeyEvent::ch('h'),
                    KeyEvent::ch('o'),
                    KeyEvent::ch('n'),
                    KeyEvent::new(Key::Space),
                ],
            ],
        );
    }
}
