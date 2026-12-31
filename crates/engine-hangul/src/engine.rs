//! The Dubeolsik Hangul engine.

use crate::composer::Composer;
use crate::keymap::dubeolsik;
use ime_core::{CandidateNotice, EngineOutput, InputEngine, Key, KeyEvent, Preedit};

/// How much Backspace removes while a syllable is being composed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackspaceMode {
    /// One jamo at a time: 한 → 하 → ㅎ → (nothing).
    #[default]
    Jamo,
    /// The whole syllable: 한 → (nothing).
    Syllable,
}

/// Hangul input engine using the Dubeolsik layout.
///
/// For keys it does not consume (`handled == false`), the returned `commit`
/// holds any finished text; the frontend must insert it **before** forwarding
/// the key to the application.
#[derive(Debug)]
pub struct HangulEngine {
    composer: Composer,
    backspace_mode: BackspaceMode,
    consonant_symbols: bool,
    page_size: usize,
    conversion: Option<ime_core::CandidateList>,
    warned_no_candidates: bool,
}

impl Default for HangulEngine {
    fn default() -> Self {
        Self {
            composer: Composer::default(),
            backspace_mode: BackspaceMode::default(),
            consonant_symbols: true,
            page_size: ime_core::CandidateList::PAGE_SIZE,
            conversion: None,
            warned_no_candidates: false,
        }
    }
}

impl HangulEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_backspace_mode(mode: BackspaceMode) -> Self {
        Self {
            backspace_mode: mode,
            ..Self::default()
        }
    }

    pub fn with_consonant_symbols(mut self, enabled: bool) -> Self {
        self.consonant_symbols = enabled;
        self
    }

    pub fn with_page_size(mut self, page_size: usize) -> Self {
        self.page_size = page_size.clamp(
            ime_core::CandidateList::MIN_PAGE_SIZE,
            ime_core::CandidateList::PAGE_SIZE,
        );
        self
    }

    pub fn set_backspace_mode(&mut self, mode: BackspaceMode) {
        self.backspace_mode = mode;
    }

    pub fn set_consonant_symbols(&mut self, enabled: bool) {
        self.consonant_symbols = enabled;
    }

    pub fn set_page_size(&mut self, page_size: usize) {
        self.page_size = page_size.clamp(
            ime_core::CandidateList::MIN_PAGE_SIZE,
            ime_core::CandidateList::PAGE_SIZE,
        );
    }

    fn output(&self, commit: String, handled: bool) -> EngineOutput {
        let mut preedit = Preedit::new(self.composer.preedit());
        if self.conversion.is_some() {
            preedit.highlight = Some(0..preedit.cursor);
        }
        EngineOutput {
            commit,
            preedit,
            candidates: self.conversion.clone(),
            notice: None,
            handled,
        }
    }

    fn commit_candidate(&mut self) -> EngineOutput {
        let list = self.conversion.take().expect("active conversion");
        self.composer.reset();
        self.output(list.items[list.selected].clone(), true)
    }

    fn convert_key(&mut self, key: Key) -> Option<EngineOutput> {
        let list = self.conversion.as_mut()?;
        let count = list.items.len();
        let page_size = list.page_size();
        match key {
            Key::Down | Key::Space => list.selected = (list.selected + 1) % count,
            Key::Up => list.selected = (list.selected + count - 1) % count,
            Key::PageDown | Key::Right => {
                list.selected = ((list.selected / page_size + 1) * page_size).min(count - 1);
            }
            Key::PageUp | Key::Left => {
                list.selected = (list.selected / page_size).saturating_sub(1) * page_size;
            }
            Key::Enter => return Some(self.commit_candidate()),
            Key::Char(c @ '1'..='9') => {
                let offset = c as usize - '1' as usize;
                if offset < page_size {
                    let index = list.selected / page_size * page_size + offset;
                    if index < count {
                        list.selected = index;
                        return Some(self.commit_candidate());
                    }
                }
            }
            Key::Escape | Key::Backspace => self.conversion = None,
            Key::Hanja => {}
            _ => {
                // Only explicit selection commits Hanja. Continue ordinary
                // typing with the original Hangul composition intact.
                self.conversion = None;
                return None;
            }
        }
        Some(self.output(String::new(), true))
    }
}

impl InputEngine for HangulEngine {
    fn process_key(&mut self, event: KeyEvent) -> EngineOutput {
        // Shortcuts (Ctrl+C, Alt+F, ...) are not text: finish and pass through.
        if event.modifiers.any() {
            self.conversion = None;
            let commit = self.composer.flush();
            return self.output(commit, false);
        }

        if let Some(output) = self.convert_key(event.key) {
            return output;
        }

        match event.key {
            Key::Hanja => {
                let reading = self.composer.preedit();
                self.conversion =
                    crate::hanja::lookup(&reading, self.consonant_symbols, self.page_size);
                let notice = if !reading.is_empty()
                    && self.conversion.is_none()
                    && !self.warned_no_candidates
                {
                    self.warned_no_candidates = true;
                    Some(CandidateNotice::NoCandidates)
                } else {
                    None
                };
                let mut out = self.output(String::new(), !reading.is_empty());
                out.notice = notice;
                out
            }
            Key::Char(c) => match dubeolsik(c) {
                Some(jamo) => {
                    let commit = self.composer.input(jamo);
                    self.output(commit, true)
                }
                None => {
                    let commit = self.composer.flush();
                    self.output(commit, false)
                }
            },
            Key::Backspace => {
                let handled = match self.backspace_mode {
                    BackspaceMode::Jamo => self.composer.backspace(),
                    BackspaceMode::Syllable => self.composer.backspace_syllable(),
                };
                self.output(String::new(), handled)
            }
            _ => {
                let commit = self.composer.flush();
                self.output(commit, false)
            }
        }
    }

    fn wants_key(&self, event: KeyEvent) -> bool {
        // Anything in progress is finished or edited by whatever key comes.
        if self.conversion.is_some() || !self.composer.is_empty() {
            return true;
        }
        // Otherwise only a key that starts a syllable does anything.
        !event.modifiers.any() && matches!(event.key, Key::Char(c) if dubeolsik(c).is_some())
    }

    fn takes_key(&self, event: KeyEvent) -> bool {
        if event.modifiers.any() {
            return false;
        }
        let composing = !self.composer.preedit().is_empty();
        if self.conversion.is_some()
            && matches!(
                event.key,
                Key::Down
                    | Key::Space
                    | Key::Up
                    | Key::PageDown
                    | Key::PageUp
                    | Key::Left
                    | Key::Right
                    | Key::Enter
                    | Key::Escape
                    | Key::Backspace
                    | Key::Hanja
                    | Key::Char('1'..='9')
            )
        {
            return true;
        }
        match event.key {
            Key::Hanja | Key::Backspace => composing,
            Key::Char(c) => dubeolsik(c).is_some(),
            _ => false,
        }
    }

    fn withdraw_candidates(&mut self) -> EngineOutput {
        self.conversion = None;
        self.output(String::new(), true)
    }

    fn reset(&mut self) {
        self.conversion = None;
        self.composer.reset();
    }

    fn flush(&mut self) -> String {
        self.conversion = None;
        self.composer.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ime_core::Modifiers;

    /// Type a string of QWERTY keys, collecting commits; returns (committed, preedit).
    fn type_keys(engine: &mut HangulEngine, keys: &str) -> (String, String) {
        let mut committed = String::new();
        let mut preedit = String::new();
        for c in keys.chars() {
            let out = engine.process_key(KeyEvent::ch(c));
            committed.push_str(&out.commit);
            preedit = out.preedit.text;
        }
        (committed, preedit)
    }

    #[test]
    fn types_hangul() {
        let mut e = HangulEngine::new();
        // 한글 → "gksrmf"
        assert_eq!(type_keys(&mut e, "gksrmf"), ("한".into(), "글".into()));
        assert_eq!(e.flush(), "글");
    }

    #[test]
    fn types_doubled_consonant_with_shift() {
        let mut e = HangulEngine::new();
        // 까치: ㄲ=R ㅏ=k ㅊ=c ㅣ=l
        assert_eq!(type_keys(&mut e, "Rkcl"), ("까".into(), "치".into()));
    }

    #[test]
    fn space_commits_and_is_forwarded() {
        let mut e = HangulEngine::new();
        type_keys(&mut e, "gk");
        let out = e.process_key(KeyEvent::new(Key::Space));
        assert_eq!(out.commit, "하");
        assert!(!out.handled);
        assert!(out.preedit.is_empty());
    }

    #[test]
    fn digits_and_punctuation_pass_through() {
        let mut e = HangulEngine::new();
        type_keys(&mut e, "gk");
        let out = e.process_key(KeyEvent::ch('1'));
        assert_eq!(out.commit, "하");
        assert!(!out.handled);
    }

    #[test]
    fn modifier_shortcuts_pass_through() {
        let mut e = HangulEngine::new();
        type_keys(&mut e, "gk");
        let ctrl_c = KeyEvent {
            key: Key::Char('c'),
            modifiers: Modifiers {
                ctrl: true,
                ..Modifiers::NONE
            },
        };
        let out = e.process_key(ctrl_c);
        assert_eq!(out.commit, "하");
        assert!(!out.handled);
    }

    #[test]
    fn backspace_edits_preedit_then_passes_through() {
        let mut e = HangulEngine::new();
        type_keys(&mut e, "gks");
        let out = e.process_key(KeyEvent::new(Key::Backspace));
        assert!(out.handled);
        assert_eq!(out.preedit.text, "하");
        e.process_key(KeyEvent::new(Key::Backspace));
        e.process_key(KeyEvent::new(Key::Backspace));
        // Nothing left to edit: the application should handle Backspace.
        let out = e.process_key(KeyEvent::new(Key::Backspace));
        assert!(!out.handled);
    }

    #[test]
    fn syllable_backspace_mode_removes_whole_syllable() {
        let mut e = HangulEngine::with_backspace_mode(BackspaceMode::Syllable);
        type_keys(&mut e, "gks");
        let out = e.process_key(KeyEvent::new(Key::Backspace));
        assert!(out.handled);
        assert!(out.preedit.is_empty());
        assert!(!e.process_key(KeyEvent::new(Key::Backspace)).handled);
    }

    #[test]
    fn wants_key_keeps_its_promise_in_every_state() {
        let keys = |text: &str| -> Vec<KeyEvent> { text.chars().map(KeyEvent::ch).collect() };
        let mut converting = keys("gk");
        converting.push(KeyEvent::new(Key::Hanja));
        ime_core::contract::check_wants_key(
            &|| Box::new(HangulEngine::new()),
            &[
                vec![],
                keys("g"),
                keys("gk"),
                keys("gks"),
                keys("gksr"),
                keys("gksrmf"),
                converting,
                vec![KeyEvent::ch('1')],
            ],
        );
    }

    #[test]
    fn idle_only_the_letters_of_the_layout_are_wanted() {
        let e = HangulEngine::new();
        assert!(e.wants_key(KeyEvent::ch('g')));
        assert!(!e.wants_key(KeyEvent::ch('1')));
        assert!(!e.wants_key(KeyEvent::new(Key::Space)));
        assert!(!e.wants_key(KeyEvent::new(Key::Backspace)));
        let mut composing = HangulEngine::new();
        composing.process_key(KeyEvent::ch('g'));
        assert!(
            composing.wants_key(KeyEvent::new(Key::Space)),
            "to finish the syllable first"
        );
        assert!(composing.wants_key(KeyEvent::new(Key::Backspace)));
    }

    #[test]
    fn reset_drops_composition() {
        let mut e = HangulEngine::new();
        type_keys(&mut e, "gk");
        e.reset();
        assert_eq!(e.flush(), "");
    }

    #[test]
    fn consonant_symbols_can_be_disabled_without_affecting_syllable_hanja() {
        let mut e = HangulEngine::new().with_consonant_symbols(false);
        type_keys(&mut e, "r"); // ㄱ
        let out = e.process_key(KeyEvent::new(Key::Hanja));
        assert!(out.handled);
        assert!(out.candidates.is_none());
        assert_eq!(out.notice, Some(CandidateNotice::NoCandidates));
        assert_eq!(out.preedit.text, "ㄱ");

        // Regular syllable Hanja still works.
        e.reset();
        type_keys(&mut e, "gks"); // 한
        let han = e.process_key(KeyEvent::new(Key::Hanja));
        assert!(han.candidates.is_some());
    }

    #[test]
    fn custom_page_size_bounds_paging_and_digit_shortcuts() {
        let mut e = HangulEngine::new().with_page_size(5);
        type_keys(&mut e, "gks"); // 한 (has > 10 candidates)
        let opened = e.process_key(KeyEvent::new(Key::Hanja));
        let list = opened.candidates.unwrap();
        assert_eq!(list.page_size(), 5);
        assert!(list.items.len() > 5);

        // Digit '6' is outside the 5-item page and must be ignored without committing.
        let ignored = e.process_key(KeyEvent::ch('6'));
        assert!(ignored.handled);
        assert!(ignored.commit.is_empty());
        assert!(ignored.candidates.is_some());

        // PageDown jumps by 5 instead of 9.
        let next = e.process_key(KeyEvent::new(Key::PageDown));
        assert_eq!(next.candidates.unwrap().selected, 5);

        // Digit '1' on page 2 commits item index 5.
        let picked = e.process_key(KeyEvent::ch('1'));
        assert_eq!(picked.commit, list.items[5]);
        assert!(picked.candidates.is_none());

        ime_core::contract::check_wants_key(
            &|| {
                Box::new(
                    HangulEngine::new()
                        .with_consonant_symbols(false)
                        .with_page_size(5),
                )
            },
            &[
                vec![],
                vec![KeyEvent::ch('r')],
                vec![
                    KeyEvent::ch('g'),
                    KeyEvent::ch('k'),
                    KeyEvent::new(Key::Hanja),
                ],
            ],
        );
    }
}
