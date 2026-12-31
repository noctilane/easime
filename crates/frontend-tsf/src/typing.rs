//! What the text service does with a key, without any Windows API (so it is
//! tested on every OS): which keys it takes, what text and composition result,
//! and when the language switches.
//!
//! TSF asks about every key twice: `OnTestKeyDown` ("would you take it?", no
//! side effects) and then `OnKeyDown` (take it). [`Typist::test_key_down`] and
//! [`Typist::key_down`] are those two, and they agree exactly: the second eats
//! a key if and only if the first accepted it (checked for every key in the
//! tests). A key that is the application's but finishes the composition first
//! ([`Typist::finishes_composition`]) is refused by the test, and the frontend
//! finishes the composition while it is being asked. The result of a key is an
//! [`Outcome`]: whether the application is to have the key, and the [`Edit`] to
//! make in the document first. [`plan`] turns an edit into the few operations
//! the Windows code performs on the document ([`Step`]).
//!
//! Where Windows differs from the Wayland frontend (`docs/platforms.md`):
//!
//! * The right Alt press is **not** held back and replayed later; it goes to
//!   the application at once, and only a *tap* (released with no other key in
//!   between) is taken, at the release. TSF cannot send a held-back key again,
//!   and an application must see Alt when it is the modifier of a shortcut.
//! * Holding the Hangul key does not switch again and again.
//! * A conversion (Hanja, kanji) needs the frontend's candidate window. Until
//!   the frontend says it has one ([`Typist::set_candidate_window`]) the Hanja
//!   key goes to the application and a conversion is taken back at once, and
//!   when the window cannot be shown the frontend takes it back
//!   ([`Typist::candidates_not_shown`]): a selection nobody can see is never
//!   made.

use crate::keys::{self, KeyInfo, KeyboardState};
use crate::marks::{Mark, marks};
use easime_config::{Shortcuts, ToggleKey};
use ime_core::{CandidateList, EngineOutput, Key, Language};
use ime_session::{Decision, KeyRole, Session, ToggleTracker};
use std::collections::HashSet;
use std::ops::Range;

/// What to change in the document for one key.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Edit {
    /// Finished text to put into the document (before anything else).
    pub commit: String,
    /// The composition that follows the commit; empty ends the composition.
    pub preedit: String,
    /// How the parts of the composition are drawn, in UTF-16 units of
    /// `preedit` ([`crate::marks`]).
    pub marks: Vec<(Range<usize>, Mark)>,
}

impl Edit {
    pub fn is_empty(&self) -> bool {
        self.commit.is_empty() && self.preedit.is_empty()
    }
}

/// The result of a key.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Outcome {
    /// The key is easime's: the application must not get it. (When false, the
    /// application gets the key *after* the edit.)
    pub eaten: bool,
    /// What to change in the document before that; `None` leaves it alone.
    pub edit: Option<Edit>,
    /// Set when the key switched the language.
    pub switched_to: Option<Language>,
}

impl Outcome {
    fn passed() -> Self {
        Self::default()
    }

    fn eaten() -> Self {
        Self {
            eaten: true,
            ..Self::default()
        }
    }
}

/// One operation on the document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Make this the text of the composition (starting one at the cursor if
    /// there is none) and put the cursor after it.
    Text(String),
    /// The composition is over; its text stays in the document as it is.
    End,
}

/// The operations that make `edit` happen when a composition is (`composing`)
/// or is not going on. Finished text is written into the composition and the
/// composition ended, so it is inserted exactly where the composition was.
pub fn plan(composing: bool, edit: &Edit) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut composing = composing;
    if !edit.commit.is_empty() {
        steps.push(Step::Text(edit.commit.clone()));
        steps.push(Step::End);
        composing = false;
    }
    if !edit.preedit.is_empty() {
        steps.push(Step::Text(edit.preedit.clone()));
    } else if composing {
        steps.push(Step::Text(String::new()));
        steps.push(Step::End);
    }
    steps
}

/// The operations for `edit` when the composition is kept out of the document
/// ([`crate::mode::composes_outside`]): only finished text is written, in a
/// composition that ends at once. A composition that is still in the document
/// (`composing`, from before the reading moved out) is taken away.
pub fn plan_outside(composing: bool, edit: &Edit) -> Vec<Step> {
    if !edit.commit.is_empty() {
        vec![Step::Text(edit.commit.clone()), Step::End]
    } else if composing {
        vec![Step::Text(String::new()), Step::End]
    } else {
        Vec::new()
    }
}

/// The input method of one thread of one application.
pub struct Typist {
    session: Session,
    shortcuts: Shortcuts,
    toggle: ToggleTracker<u16, ()>,
    /// Right Ctrl virtual key while held alone; released like that, it triggers Hanja.
    hanja_tap: Option<u16>,
    /// Keys whose press was taken, so their release is taken too.
    taken_presses: HashSet<u16>,
    /// The key that ended a choice of candidates, until it is let go: held
    /// down, it must not go on into the text (Enter sends the message, a digit
    /// is typed; `ime_session::candidate::ends_choice`).
    ended_choice: Option<u16>,
    /// The composition last asked for (what the document shows as composing).
    shown: String,
    /// Whether the frontend can show candidates.
    candidate_window: bool,
    /// The candidates after the last key, while a conversion is going on.
    candidates: Option<CandidateList>,
}

impl Typist {
    pub fn new(session: Session, toggle_key: ToggleKey) -> Self {
        let shortcuts = Shortcuts {
            toggle_key,
            ..Shortcuts::default()
        };
        Self {
            session,
            shortcuts,
            toggle: ToggleTracker::with_setting(toggle_key),
            hanja_tap: None,
            taken_presses: HashSet::new(),
            ended_choice: None,
            shown: String::new(),
            candidate_window: false,
            candidates: None,
        }
    }

    /// Apply shortcut settings (`toggle_key`, `right_ctrl_hanja`, extra switch keys, `f9_hanja`).
    pub fn set_shortcuts(&mut self, shortcuts: Shortcuts) {
        self.toggle.set_setting(shortcuts.toggle_key);
        if !shortcuts.right_ctrl_hanja {
            self.hanja_tap = None;
        }
        self.shortcuts = shortcuts;
    }

    /// Enable or disable treating a lone Right Ctrl tap as Hanja/symbol conversion.
    pub fn set_right_ctrl_hanja(&mut self, enabled: bool) {
        self.shortcuts.right_ctrl_hanja = enabled;
        if !enabled {
            self.hanja_tap = None;
        }
    }

    /// Whether the frontend can show a candidate window (see the module docs).
    pub fn set_candidate_window(&mut self, available: bool) {
        self.candidate_window = available;
    }

    /// The candidates to show after the last key, while a conversion is going on.
    pub fn candidates(&self) -> Option<&CandidateList> {
        self.candidates.as_ref()
    }

    /// Active one-time notice for the current conversion or failed lookup.
    pub fn notice(&self) -> Option<ime_core::CandidateNotice> {
        self.session.notice()
    }

    /// The frontend could not show the candidates: take the conversion back
    /// (what was being converted stays, as it was typed), so no candidate is
    /// chosen that the user could not see. The edit to make, if any.
    pub fn candidates_not_shown(&mut self) -> Option<Edit> {
        self.candidates.take()?;
        let output = self.session.cancel_conversion()?;
        self.shown = output.preedit.text.clone();
        Some(Edit {
            marks: marks(self.language(), &output.preedit),
            commit: output.commit,
            preedit: output.preedit.text,
        })
    }

    /// The active language.
    pub fn language(&self) -> Language {
        self.session.language()
    }

    /// The composition the document is showing.
    pub fn shown(&self) -> &str {
        &self.shown
    }

    /// Optional extra switch shortcut (`Some(false)` = toggle, `Some(true)` = next in cycle).
    fn extra_switch_action(&self, key: KeyInfo, state: &KeyboardState) -> Option<bool> {
        if self.shortcuts.caps_lock_toggle
            && keys::is_caps_lock(key)
            && !keys::modifiers(state).any()
        {
            return Some(keys::shift_held(state));
        }
        if self.shortcuts.shift_space_toggle && keys::is_shift_space(key, state) {
            return Some(false);
        }
        if self.shortcuts.ctrl_space_toggle && keys::is_ctrl_space(key, state) {
            return Some(keys::shift_held(state));
        }
        None
    }

    /// Whether the key is only being held down after it ended a choice.
    fn held_after_choice(&self, key: KeyInfo) -> bool {
        key.repeat && self.ended_choice == Some(key.vk)
    }

    /// `OnTestKeyDown`: would the key be taken? Changes nothing, and is exact:
    /// [`Typist::key_down`] eats the key if and only if this says so.
    pub fn test_key_down(&self, key: KeyInfo, state: &KeyboardState) -> bool {
        if self.held_after_choice(key) {
            return true;
        }
        match keys::toggle_role(key) {
            KeyRole::HangulKey if self.shortcuts.toggle_key.uses_hangul_key() => return true,
            // The press goes to the application; the tap is taken on release.
            KeyRole::RightAlt if self.shortcuts.toggle_key.uses_right_alt() => return false,
            _ => {}
        }
        if self.extra_switch_action(key, state).is_some() {
            return true;
        }
        self.engine_event(key, state)
            .is_some_and(|event| self.session.takes_key(event))
    }

    /// Whether the key is the application's but finishes what is being
    /// composed first (Space, Enter, a digit or a shortcut after a Hangul
    /// syllable). Changes nothing. The frontend finishes the composition
    /// ([`Typist::key_down`]) while it is still being *asked* about such a
    /// key and answers no: a key that is claimed first and passed on
    /// afterwards is lost in programs that use the old input method interface
    /// (the first Space after a syllable in Excel, 2026-12-04).
    ///
    /// Also a key of the application's that the engine only takes note of (a
    /// Chinese point after a digit is a decimal point): it is seen for certain
    /// only while being asked about.
    pub fn finishes_composition(&self, key: KeyInfo, state: &KeyboardState) -> bool {
        if self.held_after_choice(key) {
            return false;
        }
        match keys::toggle_role(key) {
            KeyRole::HangulKey if self.shortcuts.toggle_key.uses_hangul_key() => return false,
            KeyRole::RightAlt if self.shortcuts.toggle_key.uses_right_alt() => return false,
            _ => {}
        }
        if self.extra_switch_action(key, state).is_some() {
            return false;
        }
        self.engine_event(key, state)
            .is_some_and(|event| self.session.wants_key(event) && !self.session.takes_key(event))
    }

    /// The event the engine gets for a key, if it gets one: not for the keys
    /// that only change what others mean, nor for the Hanja key while no
    /// candidate window can be shown.
    fn engine_event(&self, key: KeyInfo, state: &KeyboardState) -> Option<ime_core::KeyEvent> {
        if self.shortcuts.f9_hanja && keys::is_plain_f9(key, state) {
            return self
                .candidate_window
                .then_some(ime_core::KeyEvent::new(Key::Hanja));
        }
        keys::key_event(key, state).filter(|event| event.key != Key::Hanja || self.candidate_window)
    }

    /// Track a lone Right Ctrl press from `OnTestKeyDown` or `OnKeyDown`.
    /// Strict TSF hosts skip `OnKeyDown` when `OnTestKeyDown` returns `false`,
    /// so the service observes presses there without changing `test_key_down`.
    ///
    /// Any new press also means that the key that ended a choice is no longer
    /// what repeats, even if its release was never heard of.
    pub fn observe_key_down(&mut self, key: KeyInfo, state: &KeyboardState) {
        if !key.repeat {
            self.ended_choice = None;
        }
        if key.repeat {
            if self.hanja_tap == Some(key.vk) {
                self.hanja_tap = None;
            }
        } else if self.shortcuts.right_ctrl_hanja
            && keys::is_right_ctrl(key)
            && !keys::modifiers(state).alt
            && !keys::modifiers(state).meta
            && !keys::shift_held(state)
            && !keys::left_ctrl_held(state)
        {
            self.hanja_tap = Some(key.vk);
        } else {
            self.hanja_tap = None;
        }
    }

    /// A key that is not for easime (in a password field, for example): no
    /// earlier press goes on.
    pub fn key_elsewhere(&mut self) {
        self.hanja_tap = None;
        self.ended_choice = None;
    }

    /// Clear `hanja_tap` if `key` is the armed Right Ctrl key being released.
    pub fn clear_hanja_tap_for(&mut self, key: KeyInfo) {
        if self.hanja_tap == Some(key.vk) {
            self.hanja_tap = None;
        }
    }

    /// Whether releasing `key` will open Hanja/symbol candidates (or show the
    /// one-time no-candidates notice) from an armed lone Right Ctrl tap.
    pub fn hanja_tap_ready(&self, key: KeyInfo) -> bool {
        self.hanja_tap == Some(key.vk)
            && self.shortcuts.right_ctrl_hanja
            && self.candidate_window
            && self.session.takes_key(ime_core::KeyEvent::new(Key::Hanja))
    }

    /// `OnKeyDown`: take the key (or not) and say what to do with the document.
    pub fn key_down(&mut self, key: KeyInfo, state: &KeyboardState) -> Outcome {
        self.observe_key_down(key, state);
        if self.held_after_choice(key) {
            return Outcome::eaten();
        }
        self.ended_choice = None;
        let role = match keys::toggle_role(key) {
            // Shift is allowed: a right Alt tap with Shift is the other gesture
            // (the next language). Ctrl with it is AltGr, Win a shortcut.
            KeyRole::RightAlt if keys::modifiers(state).ctrl || keys::modifiers(state).meta => {
                KeyRole::Other
            }
            role => role,
        };
        if key.repeat && role == KeyRole::HangulKey && self.shortcuts.toggle_key.uses_hangul_key() {
            // Held down: one press switched, the repeats are not more presses.
            return Outcome::eaten();
        }
        match self
            .toggle
            .on_press(key.vk, role, keys::shift_held(state), ())
            .1
        {
            decision @ (Decision::Toggle | Decision::Next) => {
                self.taken_presses.insert(key.vk);
                return self.switch(decision == Decision::Next);
            }
            // The right Alt press is not held back: see the module docs.
            Decision::Swallow => return Outcome::passed(),
            Decision::Pass => {}
        }
        if let Some(next) = self.extra_switch_action(key, state) {
            if key.repeat {
                return Outcome::eaten();
            }
            self.taken_presses.insert(key.vk);
            return self.switch(next);
        }
        let Some(event) = self.engine_event(key, state) else {
            return Outcome::passed();
        };
        let ends_choice = self
            .candidates
            .as_ref()
            .is_some_and(|list| ime_session::candidate::ends_choice(event.key, list.while_typing));
        let Some(mut output) = self.session.process_key(event) else {
            // English: the application gets the key untouched.
            return Outcome::passed();
        };
        if output.candidates.is_some() && !self.candidate_window {
            // Never allow a selection that the user could not see.
            output = self.session.without_candidates(output);
        }
        if ends_choice && output.handled {
            self.ended_choice = Some(key.vk);
        }
        self.apply_output(output)
    }

    fn apply_output(&mut self, output: EngineOutput) -> Outcome {
        let handled = output.handled;
        self.candidates = output.candidates.clone();
        let was_showing = !self.shown.is_empty();
        self.shown = output.preedit.text.clone();
        let edit = Edit {
            marks: marks(self.language(), &output.preedit),
            commit: output.commit,
            preedit: output.preedit.text,
        };
        Outcome {
            eaten: handled,
            // Nothing to say and nothing on screen to take away: leave the document alone.
            edit: (was_showing || !edit.is_empty()).then_some(edit),
            switched_to: None,
        }
    }

    /// Move candidate selection to zero-based `index` without committing
    /// (such as `ITfCandidateListUIElementBehavior::SetSelection`).
    pub fn select_candidate(&mut self, index: usize) -> Outcome {
        self.session
            .move_candidate_to(index)
            .map_or_else(Outcome::passed, |output| self.apply_output(output))
    }

    /// Commit the candidate at zero-based `index` (mouse click in the
    /// candidate window).
    pub fn choose_candidate(&mut self, index: usize) -> Outcome {
        self.session
            .choose_candidate(index)
            .map_or_else(Outcome::passed, |output| self.apply_output(output))
    }

    /// Commit the currently selected candidate (`Finalize`).
    pub fn finalize_candidates(&mut self) -> Outcome {
        self.session
            .commit_candidate()
            .map_or_else(Outcome::passed, |output| self.apply_output(output))
    }

    /// Jump one candidate page forward (`PageDown`) or backward (`PageUp`).
    pub fn turn_candidate_page(&mut self, forward: bool) -> Outcome {
        self.session
            .turn_candidate_page(forward)
            .map_or_else(Outcome::passed, |output| self.apply_output(output))
    }

    /// Cancel the open conversion back to its reading (`Abort`).
    pub fn abort_candidates(&mut self) -> Outcome {
        if self.candidates.is_none() {
            return Outcome::passed();
        }
        self.session
            .cancel_conversion()
            .map_or_else(Outcome::passed, |output| self.apply_output(output))
    }

    /// `OnTestKeyUp`: would the release be taken? Changes nothing.
    pub fn test_key_up(&self, key: KeyInfo) -> bool {
        self.taken_presses.contains(&key.vk)
            || self.ended_choice == Some(key.vk)
            || self.toggle.holds(key.vk)
    }

    /// `OnKeyUp`.
    pub fn key_up(&mut self, key: KeyInfo) -> Outcome {
        // Taken as its press was. A program passes on no other releases.
        let ended_choice = self.ended_choice.take_if(|vk| *vk == key.vk).is_some();
        if self.taken_presses.remove(&key.vk) || ended_choice {
            return Outcome::eaten();
        }
        if self.hanja_tap == Some(key.vk) {
            let ready = self.hanja_tap_ready(key);
            self.hanja_tap = None;
            if ready
                && let Some(output) = self
                    .session
                    .process_key(ime_core::KeyEvent::new(Key::Hanja))
                && output.handled
            {
                let mut outcome = self.apply_output(output);
                // Never swallow Ctrl's release: let the app see Ctrl go up cleanly.
                outcome.eaten = false;
                return outcome;
            }
        }
        match self.toggle.on_release(key.vk) {
            Decision::Toggle => self.switch(false),
            Decision::Next => self.switch(true),
            _ => Outcome::passed(),
        }
    }

    /// The switch key was used: finish what is being composed, then change
    /// language: the plain key does what the settings say (English and the last
    /// language, or the next one), Shift with it (`next`) the next one.
    fn switch(&mut self, next: bool) -> Outcome {
        let (leftover, language) = if next {
            self.session.next_language()
        } else {
            self.session.switch_language()
        };
        Outcome {
            eaten: true,
            edit: self.finished(leftover),
            switched_to: Some(language),
        }
    }

    /// The edit that finishes the composition on screen with `leftover` as its
    /// final text, if there is anything to finish.
    fn finished(&mut self, leftover: String) -> Option<Edit> {
        let was_showing = !self.shown.is_empty();
        self.shown.clear();
        self.candidates = None;
        (was_showing || !leftover.is_empty()).then(|| Edit {
            commit: leftover,
            ..Edit::default()
        })
    }

    /// The languages the switch key cycles through, English first.
    pub fn cycle(&self) -> &[Language] {
        self.session.cycle()
    }

    /// Do what the plain switch key does (a click on the language bar button):
    /// English and the last language, or the next one, as the settings say.
    /// What was being composed is finished first.
    pub fn toggle_language(&mut self) -> Outcome {
        self.switch(false)
    }

    /// Go to the next language of the cycle, whatever the settings say.
    pub fn next_language(&mut self) -> Outcome {
        self.switch(true)
    }

    /// Choose the language directly (a choice in the language bar's menu).
    pub fn select_language(&mut self, language: Language) -> Outcome {
        match self.session.select_language(language) {
            Some((leftover, language)) => Outcome {
                eaten: true,
                edit: self.finished(leftover),
                switched_to: Some(language),
            },
            None => Outcome::passed(),
        }
    }

    /// The non-English language that toggling from English returns to, if any.
    pub fn last_language(&self) -> Option<Language> {
        self.session.last_language()
    }

    /// Whether a composition or candidate list is currently active.
    pub fn has_composition(&self) -> bool {
        !self.shown.is_empty() || self.candidates.is_some()
    }

    /// Apply a language mode published by another application in the session.
    /// Does nothing while composing or offering candidates so text is never lost.
    /// Returns `Some(language)` only when the active language changed.
    pub fn sync_shared_mode(&mut self, remote: crate::shared_mode::SharedMode) -> Option<Language> {
        if self.has_composition() {
            return None;
        }
        if let Some(last) = remote.last {
            self.session.remember_last(last);
        }
        if remote.language != self.session.language()
            && self.session.cycle().contains(&remote.language)
        {
            return self
                .session
                .select_language(remote.language)
                .map(|(_, language)| language);
        }
        None
    }

    /// The document did not take what the last key was to put in it, so the
    /// application gets the key, and its repeats: start afresh.
    pub fn give_back(&mut self) {
        self.ended_choice = None;
        self.forget();
    }

    /// The composition is over, whether we ended it (the text field lost the
    /// focus) or the application did: drop the engine's copy. The document
    /// keeps whatever text it shows, which is what the composition was. A key
    /// that is still held after it ended a choice stays taken.
    pub fn forget(&mut self) {
        self.toggle.clear();
        self.hanja_tap = None;
        self.taken_presses.clear();
        self.session.reset();
        self.shown.clear();
        self.candidates = None;
    }

    /// New settings while running: what is being composed is finished first
    /// (the edit to make in the document, if any) only when engine-relevant
    /// settings changed.
    pub fn apply_config(&mut self, config: &easime_config::Config) -> Option<Edit> {
        self.set_shortcuts(config.shortcuts.clone());
        let leftover = self.session.apply_config(config)?;
        self.finished(leftover)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::{VK_BACK, VK_CONTROL, VK_ESCAPE, VK_HANGUL, VK_HANJA, VK_MENU, VK_RETURN};
    use crate::keys::{VK_RMENU, VK_SHIFT, VK_SPACE};
    use crate::profiles::effective_config;
    use easime_config::{Config, Languages};
    use ime_session::Dictionaries;
    use std::sync::Arc;

    const NO_KEYS: KeyboardState = [0; 256];

    fn config(language: Language) -> Config {
        Config {
            languages: Languages {
                enabled: Some(vec![language]),
                ..Languages::default()
            },
            ..Config::default()
        }
    }

    fn korean() -> Typist {
        let session = Session::with_system_languages(
            &config(Language::Korean),
            Dictionaries::installed(),
            Box::new(|_| {}),
            &[],
        );
        Typist::new(session, ToggleKey::Both)
    }

    /// The physical key of a letter on a US keyboard.
    fn letter(c: char) -> KeyInfo {
        let scan = [
            ("qwertyuiop", 0x10u8),
            ("asdfghjkl", 0x1E),
            ("zxcvbnm", 0x2C),
        ]
        .into_iter()
        .find_map(|(row, first)| {
            row.find(c.to_ascii_lowercase())
                .map(|i| first + u8::try_from(i).unwrap())
        })
        .expect("a letter");
        KeyInfo {
            vk: u16::from(c.to_ascii_uppercase() as u8),
            scan,
            extended: false,
            repeat: false,
        }
    }

    fn named(vk: u16, scan: u8) -> KeyInfo {
        KeyInfo {
            vk,
            scan,
            extended: false,
            repeat: false,
        }
    }

    fn right_alt() -> KeyInfo {
        KeyInfo {
            extended: true,
            ..named(VK_MENU, 0x38)
        }
    }

    fn held(vks: &[u16]) -> KeyboardState {
        let mut state = NO_KEYS;
        for &vk in vks {
            state[usize::from(vk)] = 0x80;
        }
        state
    }

    /// An application's text field with the composition on it, and the user
    /// typing: what TSF does with the answers of the typist.
    struct Field {
        typist: Typist,
        /// Everything in the field.
        text: String,
        /// How many chars at the end are the composition.
        composing: usize,
    }

    impl Field {
        fn new(typist: Typist) -> Self {
            Self {
                typist,
                text: String::new(),
                composing: 0,
            }
        }

        fn apply(&mut self, edit: &Option<Edit>) {
            let Some(edit) = edit else {
                return;
            };
            for step in plan(self.composing > 0, edit) {
                match step {
                    Step::Text(text) => {
                        let keep = self.text.chars().count() - self.composing;
                        self.text = self.text.chars().take(keep).collect::<String>() + &text;
                        self.composing = text.chars().count();
                    }
                    Step::End => self.composing = 0,
                }
            }
        }

        /// Press and release a key like TSF does: ask, then act. `typed` is
        /// what the application inserts when it gets the key.
        fn press(&mut self, key: KeyInfo, state: &KeyboardState, typed: Option<char>) -> bool {
            let asked = self.typist.test_key_down(key, state);
            if !asked {
                // Not taken. What it finishes is finished while asking (the
                // service does that); then the application has the key.
                if self.typist.finishes_composition(key, state) {
                    let composing = self.typist.has_composition();
                    let outcome = self.typist.key_down(key, state);
                    assert!(!outcome.eaten, "a key that only finishes is passed on");
                    self.apply(&outcome.edit);
                    assert!(!self.typist.has_composition(), "nothing is left to finish");
                    assert!(composing || outcome.edit.is_none(), "only taken note of");
                }
                self.insert(typed);
                return false;
            }
            let outcome = self.typist.key_down(key, state);
            self.apply(&outcome.edit);
            assert!(outcome.eaten, "a key the test accepted is eaten");
            let released = self.typist.test_key_up(key);
            let up = self.typist.key_up(key);
            assert_eq!(
                released, up.eaten,
                "asking about the release agrees with the release"
            );
            self.apply(&up.edit);
            outcome.eaten
        }

        fn insert(&mut self, typed: Option<char>) {
            if let Some(c) = typed {
                self.text.push(c);
                self.composing = 0;
            }
        }

        fn type_letters(&mut self, text: &str) {
            for c in text.chars() {
                let shift = c.is_ascii_uppercase();
                let state = if shift { held(&[VK_SHIFT]) } else { NO_KEYS };
                self.press(letter(c), &state, Some(c));
            }
        }
    }

    #[test]
    fn dubeolsik_letters_become_hangul_with_the_last_syllable_composing() {
        let mut field = Field::new(korean());
        field.type_letters("gksrmf");
        assert_eq!(field.text, "한글");
        assert_eq!(
            field.composing, 1,
            "only the last syllable is still composing"
        );
        assert_eq!(field.typist.shown(), "글");
    }

    #[test]
    fn the_composition_says_how_it_is_drawn_and_finished_text_does_not() {
        let mut typist = korean();
        let edit = typist.key_down(letter('g'), &NO_KEYS).edit.unwrap();
        assert_eq!(edit.preedit, "ㅎ");
        assert_eq!(edit.marks, [(0..1, Mark::Composing)]);
        let edit = typist.key_down(letter('k'), &NO_KEYS).edit.unwrap();
        assert_eq!(edit.marks, [(0..1, Mark::Composing)]);
        // Space finishes the syllable: finished text carries no mark.
        let edit = typist
            .key_down(named(VK_SPACE, 0x39), &NO_KEYS)
            .edit
            .unwrap();
        assert_eq!((edit.commit.as_str(), edit.preedit.as_str()), ("하", ""));
        assert!(edit.marks.is_empty());
    }

    #[test]
    fn space_finishes_the_syllable_and_the_application_gets_the_space() {
        let mut field = Field::new(korean());
        field.type_letters("gk");
        let eaten = field.press(named(VK_SPACE, 0x39), &NO_KEYS, Some(' '));
        assert!(!eaten, "the application inserts the space itself");
        assert_eq!(field.text, "하 ");
        assert_eq!(field.composing, 0);
    }

    #[test]
    fn backspace_edits_the_composition_then_belongs_to_the_application() {
        let mut field = Field::new(korean());
        field.type_letters("gks");
        assert!(field.press(named(VK_BACK, 0x0E), &NO_KEYS, None));
        assert_eq!(field.text, "하");
        assert!(field.press(named(VK_BACK, 0x0E), &NO_KEYS, None));
        assert!(field.press(named(VK_BACK, 0x0E), &NO_KEYS, None));
        assert_eq!(field.text, "", "the composition is gone with its last jamo");
        assert!(
            !field.press(named(VK_BACK, 0x0E), &NO_KEYS, None),
            "nothing composing: the application deletes"
        );
    }

    #[test]
    fn a_shortcut_finishes_the_syllable_first() {
        let mut field = Field::new(korean());
        field.type_letters("gk");
        let ctrl = held(&[VK_CONTROL]);
        let eaten = field.press(letter('c'), &ctrl, None);
        assert!(!eaten, "Ctrl+C is the application's");
        assert_eq!(field.text, "하");
        assert_eq!(field.composing, 0);
    }

    #[test]
    fn digits_and_enter_finish_the_syllable_and_go_on() {
        let mut field = Field::new(korean());
        field.type_letters("gk");
        let one = named(0x31, 0x02);
        assert!(!field.press(one, &NO_KEYS, Some('1')));
        assert_eq!(field.text, "하1");
        field.type_letters("gk");
        assert!(!field.press(named(VK_RETURN, 0x1C), &NO_KEYS, Some('\n')));
        assert_eq!(field.text, "하1하\n");
    }

    #[test]
    fn the_hangul_key_switches_to_english_and_back_and_is_never_seen_by_the_application() {
        let mut field = Field::new(korean());
        field.type_letters("gk");
        let hangul = named(VK_HANGUL, 0x72);
        assert!(field.press(hangul, &NO_KEYS, None));
        assert_eq!(field.typist.language(), Language::English);
        assert_eq!(field.text, "하", "what was composing is finished first");
        assert_eq!(field.composing, 0);
        field.type_letters("gk");
        assert_eq!(field.text, "하gk", "English passes the keys on");
        assert!(field.press(hangul, &NO_KEYS, None));
        assert_eq!(field.typist.language(), Language::Korean);
        field.type_letters("gk");
        assert_eq!(field.text, "하gk하");
    }

    #[test]
    fn the_language_bar_goes_round_the_cycle_and_picks_a_language() {
        let mut chosen = Config::default();
        chosen.languages.enabled = Some(vec![Language::Korean, Language::Japanese]);
        let config = effective_config(
            &chosen,
            &[],
            &[Language::Korean, Language::Japanese],
            Language::Korean,
        );
        let session = Session::with_system_languages(
            &config,
            Dictionaries::fixed(std::sync::Arc::new(
                engine_japanese::dictionary::MemoryDictionary::parse("").0,
            )),
            Box::new(|_| {}),
            &[],
        );
        let mut typist = Typist::new(session, ToggleKey::Both);
        assert_eq!(
            typist.cycle(),
            [Language::English, Language::Korean, Language::Japanese]
        );
        assert_eq!(typist.language(), Language::Korean);

        let next = typist.next_language();
        assert_eq!(next.switched_to, Some(Language::Japanese));
        assert!(next.eaten);
        assert_eq!(next.edit, None, "nothing was being composed");
        assert_eq!(typist.next_language().switched_to, Some(Language::English));
        assert_eq!(typist.next_language().switched_to, Some(Language::Korean));

        assert_eq!(
            typist.select_language(Language::Japanese).switched_to,
            Some(Language::Japanese)
        );
        assert_eq!(
            typist.select_language(Language::Japanese).switched_to,
            None,
            "already there: nothing changes"
        );
        assert_eq!(typist.language(), Language::Japanese);
    }

    #[test]
    fn one_key_goes_english_korean_japanese_english_in_one_profile() {
        use engine_japanese::dictionary::MemoryDictionary;
        let words = std::sync::Arc::new(MemoryDictionary::parse("にほん\t日本\n").0);
        let mut chosen = Config::default();
        chosen.languages.enabled = Some(vec![Language::Korean, Language::Japanese]);
        // The cycle (the other mode is `the_plain_key_goes_between_english...`).
        chosen.languages.switch = ime_core::SwitchMode::Cycle;
        // What the Windows service builds from the settings once Japanese can be typed.
        let config = effective_config(
            &chosen,
            &[],
            &[Language::Korean, Language::Japanese],
            Language::Korean,
        );
        let session = Session::with_system_languages(
            &config,
            Dictionaries::fixed(words),
            Box::new(|_| {}),
            &[],
        );
        let mut field = Field::new(Typist::new(session, ToggleKey::Both));
        let hangul = named(VK_HANGUL, 0x72);
        assert_eq!(
            field.typist.language(),
            Language::Korean,
            "starts typing Korean"
        );
        field.type_letters("gk");
        assert_eq!(field.text, "하");

        // Korean -> Japanese: what was being composed is finished first.
        assert!(field.press(hangul, &NO_KEYS, None));
        assert_eq!(field.typist.language(), Language::Japanese);
        assert_eq!(field.text, "하");
        field.type_letters("nihon");
        assert_eq!(field.text, "하にほn");

        // Japanese -> English: the kana are finished, the next keys are the application's.
        assert!(field.press(hangul, &NO_KEYS, None));
        assert_eq!(field.typist.language(), Language::English);
        assert_eq!(field.text, "하にほん");
        field.type_letters("gk");
        assert_eq!(field.text, "하にほんgk");

        // English -> Korean again.
        assert!(field.press(hangul, &NO_KEYS, None));
        assert_eq!(field.typist.language(), Language::Korean);
        field.type_letters("gk");
        assert_eq!(field.text, "하にほんgk하");
    }

    #[test]
    fn holding_the_hangul_key_switches_once() {
        let mut typist = korean();
        let hangul = named(VK_HANGUL, 0x72);
        assert!(typist.key_down(hangul, &NO_KEYS).eaten);
        assert_eq!(typist.language(), Language::English);
        let repeat = KeyInfo {
            repeat: true,
            ..hangul
        };
        for _ in 0..5 {
            let outcome = typist.key_down(repeat, &NO_KEYS);
            assert!(outcome.eaten && outcome.switched_to.is_none());
        }
        assert_eq!(typist.language(), Language::English);
        assert!(typist.test_key_up(hangul));
        assert!(typist.key_up(hangul).eaten);
        assert!(!typist.test_key_up(hangul), "only one release to take");
    }

    #[test]
    fn tapping_right_alt_switches_on_release_and_the_press_goes_to_the_application() {
        let mut typist = korean();
        let alt = right_alt();
        assert!(!typist.test_key_down(alt, &NO_KEYS));
        let press = typist.key_down(alt, &NO_KEYS);
        assert!(
            !press.eaten,
            "the application sees the press: it may be a modifier"
        );
        assert_eq!(typist.language(), Language::Korean);
        assert!(typist.test_key_up(alt));
        let release = typist.key_up(alt);
        assert!(release.eaten);
        assert_eq!(release.switched_to, Some(Language::English));
    }

    #[test]
    fn right_alt_used_as_a_modifier_does_not_switch() {
        let mut typist = korean();
        let alt = right_alt();
        typist.key_down(alt, &NO_KEYS);
        typist.key_down(letter('f'), &held(&[VK_MENU]));
        assert!(!typist.test_key_up(alt));
        let release = typist.key_up(alt);
        assert!(!release.eaten && release.switched_to.is_none());
        assert_eq!(typist.language(), Language::Korean);

        // AltGr (Ctrl already down when right Alt is pressed) must not arm the
        // switch either. (Shift does: that is the other gesture, below.)
        typist.key_down(alt, &held(&[VK_CONTROL]));
        assert!(!typist.test_key_up(alt));
        let release = typist.key_up(alt);
        assert!(!release.eaten && release.switched_to.is_none());
        assert_eq!(typist.language(), Language::Korean);
    }

    /// Korean and Japanese on, the plain key doing `mode`.
    fn korean_and_japanese(mode: ime_core::SwitchMode) -> Typist {
        let mut chosen = Config::default();
        chosen.languages.enabled = Some(vec![Language::Korean, Language::Japanese]);
        chosen.languages.switch = mode;
        let config = effective_config(
            &chosen,
            &[],
            &[Language::Korean, Language::Japanese],
            Language::Korean,
        );
        let session = Session::with_system_languages(
            &config,
            Dictionaries::installed(),
            Box::new(|_| {}),
            &[],
        );
        Typist::new(session, ToggleKey::Both)
    }

    #[test]
    fn the_plain_key_goes_between_english_and_the_last_language_and_shift_goes_on() {
        let mut typist = korean_and_japanese(ime_core::SwitchMode::ToggleLast);
        let hangul = named(VK_HANGUL, 0x72);
        assert_eq!(typist.language(), Language::Korean);
        let out = typist.key_down(hangul, &NO_KEYS);
        assert_eq!(
            out.switched_to,
            Some(Language::English),
            "plain: to English"
        );
        typist.key_up(hangul);
        let out = typist.key_down(hangul, &NO_KEYS);
        assert_eq!(
            out.switched_to,
            Some(Language::Korean),
            "plain: back to Korean"
        );
        typist.key_up(hangul);

        // Shift with the key: the next language of the cycle, Japanese.
        let out = typist.key_down(hangul, &held(&[VK_SHIFT]));
        assert!(out.eaten);
        assert_eq!(out.switched_to, Some(Language::Japanese));
        typist.key_up(hangul);
        // Japanese is now the last language: English and back reach it.
        assert_eq!(
            typist.key_down(hangul, &NO_KEYS).switched_to,
            Some(Language::English)
        );
        typist.key_up(hangul);
        assert_eq!(
            typist.key_down(hangul, &NO_KEYS).switched_to,
            Some(Language::Japanese)
        );
        typist.key_up(hangul);
        // Shift again goes round: English, then Korean.
        assert_eq!(
            typist.key_down(hangul, &held(&[VK_SHIFT])).switched_to,
            Some(Language::English)
        );
    }

    #[test]
    fn shift_with_a_right_alt_tap_goes_to_the_next_language() {
        let mut typist = korean_and_japanese(ime_core::SwitchMode::ToggleLast);
        let alt = right_alt();
        // The press goes to the application; the tap is taken on release.
        let press = typist.key_down(alt, &held(&[VK_SHIFT]));
        assert!(!press.eaten);
        assert!(typist.test_key_up(alt));
        let release = typist.key_up(alt);
        assert!(release.eaten);
        assert_eq!(release.switched_to, Some(Language::Japanese));
        // Without Shift it is the plain key again.
        typist.key_down(alt, &NO_KEYS);
        assert_eq!(typist.key_up(alt).switched_to, Some(Language::English));
    }

    #[test]
    fn in_cycle_mode_the_plain_key_goes_round() {
        let mut typist = korean_and_japanese(ime_core::SwitchMode::Cycle);
        let hangul = named(VK_HANGUL, 0x72);
        assert_eq!(
            typist.key_down(hangul, &NO_KEYS).switched_to,
            Some(Language::Japanese)
        );
        typist.key_up(hangul);
        assert_eq!(
            typist.key_down(hangul, &NO_KEYS).switched_to,
            Some(Language::English)
        );
    }

    #[test]
    fn the_language_bar_click_does_what_the_plain_key_does() {
        let mut typist = korean_and_japanese(ime_core::SwitchMode::ToggleLast);
        assert_eq!(
            typist.toggle_language().switched_to,
            Some(Language::English)
        );
        assert_eq!(typist.toggle_language().switched_to, Some(Language::Korean));
        assert_eq!(typist.next_language().switched_to, Some(Language::Japanese));
    }

    #[test]
    fn the_setting_chooses_the_switch_keys() {
        let session = |language| {
            Session::with_system_languages(
                &config(language),
                Dictionaries::installed(),
                Box::new(|_| {}),
                &[],
            )
        };
        let mut hangul_only = Typist::new(session(Language::Korean), ToggleKey::Hangul);
        hangul_only.key_down(right_alt(), &NO_KEYS);
        assert!(
            !hangul_only.test_key_up(right_alt()),
            "right Alt is not a switch key"
        );
        assert!(!hangul_only.key_up(right_alt()).eaten);

        let mut alt_only = Typist::new(session(Language::Korean), ToggleKey::RightAlt);
        let hangul = named(VK_HANGUL, 0x72);
        assert!(!alt_only.test_key_down(hangul, &NO_KEYS));
        assert!(!alt_only.key_down(hangul, &NO_KEYS).eaten);
        assert_eq!(alt_only.language(), Language::Korean);
    }

    #[test]
    fn the_hanja_key_is_left_alone_while_there_is_no_candidate_window() {
        let mut field = Field::new(korean());
        field.type_letters("gk");
        let hanja = named(VK_HANJA, 0x73);
        assert!(!field.typist.test_key_down(hanja, &NO_KEYS));
        assert!(!field.press(hanja, &NO_KEYS, None));
        assert_eq!(field.text, "하");
        assert_eq!(field.composing, 1, "the composition is intact");
    }

    #[test]
    fn with_a_candidate_window_the_hanja_key_converts_and_a_digit_chooses() {
        let mut typist = korean();
        typist.set_candidate_window(true);
        for c in "gks".chars() {
            typist.key_down(letter(c), &NO_KEYS);
        }
        let hanja = named(VK_HANJA, 0x73);
        assert!(typist.test_key_down(hanja, &NO_KEYS));
        let converting = typist.key_down(hanja, &NO_KEYS);
        assert!(converting.eaten);
        let list = typist.candidates().expect("the candidates to show").clone();
        assert!(!list.items.is_empty());
        let edit = converting
            .edit
            .expect("the syllable is marked as converted");
        assert_eq!(edit.preedit, "한");
        assert_eq!(edit.marks, [(0..1, Mark::Converting)]);
        // 1 chooses the first candidate on the page.
        let one = named(0x31, 0x02);
        assert!(typist.test_key_down(one, &NO_KEYS));
        let chosen = typist.key_down(one, &NO_KEYS);
        assert!(chosen.eaten);
        assert_eq!(chosen.edit.unwrap().commit, list.items[0]);
        assert!(typist.candidates().is_none(), "the window goes away");
    }

    #[test]
    fn consonant_hanja_opens_symbol_candidates_and_commits_symbol() {
        let mut typist = korean();
        typist.set_candidate_window(true);
        typist.key_down(letter('a'), &NO_KEYS);
        let hanja = named(VK_HANJA, 0x73);
        assert!(typist.test_key_down(hanja, &NO_KEYS));
        let converting = typist.key_down(hanja, &NO_KEYS);
        assert!(converting.eaten);
        let list = typist
            .candidates()
            .expect("symbol candidates to show")
            .clone();
        assert_eq!(list.items.first().map(String::as_str), Some("＃"));
        let edit = converting
            .edit
            .expect("the consonant is marked as converted");
        assert_eq!(edit.preedit, "ㅁ");
        assert_eq!(edit.marks, [(0..1, Mark::Converting)]);
        let one = named(0x31, 0x02);
        let chosen = typist.key_down(one, &NO_KEYS);
        assert!(chosen.eaten);
        assert_eq!(chosen.edit.unwrap().commit, "＃");
        assert!(typist.candidates().is_none(), "the window goes away");

        // Escape restores the consonant for normal composition.
        typist.key_down(letter('a'), &NO_KEYS);
        typist.key_down(hanja, &NO_KEYS);
        let escaped = typist.key_down(named(VK_ESCAPE, 0x01), &NO_KEYS);
        assert!(escaped.eaten);
        let edit = escaped.edit.expect("the consonant returns");
        assert_eq!(edit.preedit, "ㅁ");
        assert_eq!(edit.marks, [(0..1, Mark::Composing)]);
        assert!(typist.candidates().is_none());
        let next = typist.key_down(letter('k'), &NO_KEYS).edit.unwrap();
        assert_eq!((next.commit.as_str(), next.preedit.as_str()), ("", "마"));
    }

    #[test]
    fn candidates_that_could_not_be_shown_are_taken_back() {
        let mut typist = korean();
        typist.set_candidate_window(true);
        for c in "gks".chars() {
            typist.key_down(letter(c), &NO_KEYS);
        }
        typist.key_down(named(VK_HANJA, 0x73), &NO_KEYS);
        assert!(typist.candidates().is_some());
        let edit = typist.candidates_not_shown().expect("the syllable is back");
        assert_eq!(edit.preedit, "한");
        assert_eq!(edit.marks, [(0..1, Mark::Composing)]);
        assert!(typist.candidates().is_none());
        assert!(typist.candidates_not_shown().is_none(), "only once");
        // Typing goes on from the syllable.
        let edit = typist.key_down(letter('r'), &NO_KEYS).edit.unwrap();
        assert_eq!((edit.commit.as_str(), edit.preedit.as_str()), ("한", "ㄱ"));
    }

    #[test]
    fn a_conversion_that_cannot_be_shown_is_taken_back() {
        use engine_japanese::dictionary::MemoryDictionary;
        let words = std::sync::Arc::new(MemoryDictionary::parse("にほん\t日本,二本\n").0);
        let session = Session::with_system_languages(
            &config(Language::Japanese),
            Dictionaries::fixed(words),
            Box::new(|_| {}),
            &[],
        );
        let mut field = Field::new(Typist::new(session, ToggleKey::Both));
        field.type_letters("nihon");
        let eaten = field.press(named(VK_SPACE, 0x39), &NO_KEYS, Some(' '));
        assert!(eaten, "Space was for the conversion");
        assert_eq!(field.text, "にほん", "back to the reading, not a candidate");
        assert_eq!(field.composing, 3);
        // Escape was the key the conversion was taken back with: the next one is the user's.
        assert!(field.press(named(VK_ESCAPE, 0x01), &NO_KEYS, None));
        assert_eq!(field.text, "");
    }

    #[test]
    fn english_takes_no_key() {
        let mut typist = korean();
        typist.key_down(named(VK_HANGUL, 0x72), &NO_KEYS);
        assert_eq!(typist.language(), Language::English);
        for c in "gksrmf".chars() {
            assert!(!typist.test_key_down(letter(c), &NO_KEYS));
            let outcome = typist.key_down(letter(c), &NO_KEYS);
            assert!(!outcome.eaten && outcome.edit.is_none());
        }
    }

    /// Keys of every kind: letters, digits, the named keys, the switch keys and
    /// the modifiers; with Shift, Ctrl, Alt and nothing held.
    fn many_keys() -> Vec<(KeyInfo, KeyboardState)> {
        let mut vks: Vec<u16> = (0x41..=0x5A).chain(0x30..=0x39).collect();
        vks.extend([
            VK_BACK,
            0x09,
            VK_RETURN,
            VK_SHIFT,
            VK_CONTROL,
            crate::keys::VK_RCONTROL,
            VK_MENU,
            VK_RMENU,
            VK_HANGUL,
            VK_HANJA,
            VK_ESCAPE,
            VK_SPACE,
            0x21,
            0x22,
            0x25,
            0x26,
            0x27,
            0x28,
            0x14,
            0x5B,
            0x70,
            0x75,
            0x76,
            0x79,
            0x60,
            0x6A,
            0xBA,
            0xBC,
        ]);
        let states = [
            NO_KEYS,
            held(&[VK_SHIFT]),
            held(&[VK_CONTROL]),
            held(&[VK_MENU]),
        ];
        let mut keys = Vec::new();
        for &vk in &vks {
            for scan in [0x02u8, 0x10, 0x1E, 0x22, 0x25, 0x2C, 0x35, 0x38, 0x39, 0x48] {
                for extended in [false, true] {
                    keys.push((
                        KeyInfo {
                            vk,
                            scan,
                            extended,
                            repeat: false,
                        },
                        NO_KEYS,
                    ));
                }
            }
        }
        let mut with_state = Vec::new();
        for (key, _) in keys.iter().step_by(3) {
            for state in states {
                with_state.push((*key, state));
            }
        }
        with_state
    }

    #[test]
    fn asking_and_acting_agree_for_every_key_in_every_state() {
        let check_all = |make: fn() -> Typist, prepare: &[fn(&mut Typist)]| {
            for (&prepare, window) in prepare.iter().flat_map(|p| [(p, false), (p, true)]) {
                for (key, state) in many_keys() {
                    let mut asked = make();
                    asked.set_candidate_window(window);
                    prepare(&mut asked);
                    let mut plain = make();
                    plain.set_candidate_window(window);
                    prepare(&mut plain);
                    let wanted = asked.test_key_down(key, &state);
                    let finishes = asked.finishes_composition(key, &state);
                    // Asking must not change anything.
                    let _ = asked.test_key_up(key);
                    let acted = asked.key_down(key, &state);
                    let direct = plain.key_down(key, &state);
                    assert_eq!(acted, direct, "asking changed the result for {key:?}");
                    assert_eq!(
                        wanted, acted.eaten,
                        "the test and the key disagree about {key:?}: {acted:?}"
                    );
                    assert!(!(wanted && finishes), "{key:?} is taken or passed on");
                    if !wanted && !finishes {
                        assert!(
                            acted.edit.is_none() && acted.switched_to.is_none(),
                            "{key:?} is said to be left alone but did {acted:?}"
                        );
                    }
                    if finishes {
                        assert!(
                            acted.switched_to.is_none(),
                            "{key:?} only finishes the composition: {acted:?}"
                        );
                    }
                }
            }
        };

        // Korean states: idle, jamo, syllable, English.
        let korean_states: [fn(&mut Typist); 4] = [
            |_| {},
            |t| {
                t.key_down(letter('g'), &NO_KEYS);
            },
            |t| {
                for c in "gks".chars() {
                    t.key_down(letter(c), &NO_KEYS);
                }
            },
            |t| {
                t.key_down(named(VK_HANGUL, 0x72), &NO_KEYS);
            },
        ];
        check_all(korean, &korean_states);

        // Japanese states: idle, composing, F7 quick preview, converting.
        let japanese_states: [fn(&mut Typist); 4] = [
            |_| {},
            |t| {
                for c in "nihon".chars() {
                    t.key_down(letter(c), &NO_KEYS);
                }
            },
            |t| {
                for c in "nihon".chars() {
                    t.key_down(letter(c), &NO_KEYS);
                }
                t.key_down(named(0x76, 0x41), &NO_KEYS);
            },
            |t| {
                for c in "koushou".chars() {
                    t.key_down(letter(c), &NO_KEYS);
                }
                t.key_down(named(VK_SPACE, 0x39), &NO_KEYS);
            },
        ];
        check_all(japanese, &japanese_states);

        // Chinese states: idle, typing with candidates, one chosen and letters
        // left, a digit just typed.
        let chinese_states: [fn(&mut Typist); 4] = [
            |_| {},
            |t| {
                for c in "nihao".chars() {
                    t.key_down(letter(c), &NO_KEYS);
                }
            },
            |t| {
                for c in "nihao".chars() {
                    t.key_down(letter(c), &NO_KEYS);
                }
                t.key_down(named(0x28, 0x50), &NO_KEYS);
                t.key_down(named(VK_SPACE, 0x39), &NO_KEYS);
            },
            |t| {
                t.key_down(named(0x33, 0x04), &NO_KEYS);
            },
        ];
        check_all(chinese, &chinese_states);
    }

    fn chinese() -> Typist {
        use engine_chinese::{MemoryDictionary, Script};
        let words = MemoryDictionary::parse("ni'hao\t你好\t100\nni\t你\t200\nhao\t好\t200\n");
        let session = Session::with_system_languages(
            &config(Language::ChineseSimplified),
            Dictionaries::fixed(std::sync::Arc::new(
                engine_japanese::dictionary::EmptyDictionary,
            ))
            .with_chinese(Script::Simplified, std::sync::Arc::new(words)),
            Box::new(|_| {}),
            &[],
        );
        let mut typist = Typist::new(session, ToggleKey::Both);
        typist.set_candidate_window(true);
        typist
    }

    #[test]
    fn chinese_offers_candidates_while_typing_and_loses_nothing() {
        let mut field = Field::new(chinese());
        field.type_letters("nihao");
        assert_eq!(field.text, "ni'hao");
        let list = field.typist.candidates().expect("offered while typing");
        assert!(list.while_typing);
        assert_eq!(list.items[..2], ["你好", "你"]);
        // The second one leaves letters to choose for.
        assert!(field.press(named(0x32, 0x03), &NO_KEYS, Some('2')));
        assert_eq!(field.text, "你hao");
        assert!(field.press(named(VK_SPACE, 0x39), &NO_KEYS, Some(' ')));
        assert_eq!((field.text.as_str(), field.composing), ("你好", 0));
        assert!(field.typist.candidates().is_none());
        // Enter keeps the letters, and switching the language does too.
        field.type_letters("ni");
        assert!(field.press(named(VK_RETURN, 0x1C), &NO_KEYS, Some('\n')));
        assert_eq!(field.text, "你好ni");
        field.type_letters("hao");
        field.press(named(VK_HANGUL, 0x72), &NO_KEYS, None);
        assert_eq!((field.text.as_str(), field.composing), ("你好nihao", 0));
    }

    #[test]
    fn a_key_held_after_it_ended_a_choice_types_nothing_more() {
        let number = named(u16::from(b'1'), 0x02);
        for (key, typed) in [
            (named(VK_SPACE, 0x39), "你"),
            (number, "你"),
            (named(VK_RETURN, 0x1C), "ni"),
            (named(VK_ESCAPE, 0x01), ""),
        ] {
            let mut field = Field::new(chinese());
            field.type_letters("ni");
            let outcome = field.typist.key_down(key, &NO_KEYS);
            field.apply(&outcome.edit);
            assert_eq!(field.text, typed);
            let held = KeyInfo {
                repeat: true,
                ..key
            };
            for _ in 0..3 {
                assert!(field.typist.test_key_down(held, &NO_KEYS));
                assert!(!field.typist.finishes_composition(held, &NO_KEYS));
                assert_eq!(field.typist.key_down(held, &NO_KEYS), Outcome::eaten());
                // The application ends what it shows; the key is still held.
                field.typist.forget();
            }
            // Programs only pass on a release that was asked for.
            assert!(field.typist.test_key_up(key));
            assert!(field.typist.key_up(key).eaten);
            assert!(!field.typist.test_key_down(key, &NO_KEYS), "a new press");
            assert!(!field.typist.key_down(key, &NO_KEYS).eaten);
        }
    }

    #[test]
    fn a_key_that_took_a_candidate_repeats_when_it_is_pressed_again() {
        let space = named(VK_SPACE, 0x39);
        let held = KeyInfo {
            repeat: true,
            ..space
        };
        for released in [true, false] {
            let mut field = Field::new(chinese());
            field.type_letters("ni");
            let outcome = field.typist.key_down(space, &NO_KEYS);
            field.apply(&outcome.edit);
            // The release can get lost when the focus moves.
            if released && field.typist.test_key_up(space) {
                field.typist.key_up(space);
            }
            // The program has the new press, so `key_down` is not called.
            field.typist.observe_key_down(space, &NO_KEYS);
            assert!(!field.typist.test_key_down(space, &NO_KEYS));
            field.typist.observe_key_down(held, &NO_KEYS);
            assert!(!field.typist.test_key_down(held, &NO_KEYS), "{released}");
        }
    }

    #[test]
    fn a_key_that_ended_no_choice_repeats() {
        // Space after a Hangul syllable is the application's, held down too.
        let mut field = Field::new(korean());
        field.type_letters("gks");
        let space = named(VK_SPACE, 0x39);
        assert!(!field.press(space, &NO_KEYS, Some(' ')));
        let held = KeyInfo {
            repeat: true,
            ..space
        };
        assert!(!field.press(held, &NO_KEYS, Some(' ')));
        assert_eq!(field.text, "한  ");
    }

    #[test]
    fn a_chinese_point_after_a_digit_is_a_decimal_point() {
        let mut field = Field::new(chinese());
        let (three, point) = (named(u16::from(b'3'), 0x04), named(0xBE, 0x34));
        assert!(!field.press(three, &NO_KEYS, Some('3')));
        assert!(!field.press(point, &NO_KEYS, Some('.')));
        assert!(!field.press(three, &NO_KEYS, Some('3')));
        field.type_letters("ni");
        field.press(named(VK_SPACE, 0x39), &NO_KEYS, None);
        assert!(field.press(point, &NO_KEYS, Some('.')));
        assert_eq!(field.text, "3.3你。");
    }

    #[test]
    fn chinese_candidates_that_cannot_be_shown_cannot_be_chosen() {
        let mut typist = chinese();
        typist.set_candidate_window(false);
        let mut field = Field::new(typist);
        field.type_letters("nihao");
        assert_eq!(field.text, "ni'hao");
        assert!(field.typist.candidates().is_none());
        field.press(named(VK_SPACE, 0x39), &NO_KEYS, Some(' '));
        assert_eq!(field.text, "nihao", "the letters, not a word unseen");
    }

    #[test]
    fn forgetting_drops_the_engines_copy() {
        let mut field = Field::new(korean());
        field.type_letters("gk");
        // The application ended the composition itself: its text stays.
        field.typist.forget();
        field.composing = 0;
        assert_eq!(field.text, "하");
        assert_eq!(field.typist.shown(), "");
        field.type_letters("g");
        assert_eq!(
            field.text, "하ㅎ",
            "a new syllable starts, nothing of the old one is left"
        );
    }

    #[test]
    fn new_settings_with_same_engines_keep_the_composition() {
        let mut field = Field::new(korean());
        field.type_letters("gk");
        let mut updated = config(Language::Korean);
        updated.shortcuts.toggle_key = ToggleKey::RightAlt;
        updated.languages.switch = ime_core::SwitchMode::Cycle;
        updated.appearance.indicator_ms = 250;
        let edit = field.typist.apply_config(&updated);
        assert_eq!(edit, None);
        field.type_letters("s");
        assert_eq!(field.text, "한");
    }

    #[test]
    fn new_settings_that_change_engines_finish_the_composition() {
        let mut field = Field::new(korean());
        field.type_letters("gk");
        let edit = field.typist.apply_config(&config(Language::Japanese));
        assert!(edit.is_some());
        field.apply(&edit);
        assert_eq!(field.text, "하");
        assert_eq!(field.composing, 0);
        field.type_letters("gk");
        assert_eq!(field.text, "하gk");
    }

    #[test]
    fn the_language_can_be_chosen_directly() {
        let mut field = Field::new(korean());
        field.type_letters("gk");
        let outcome = field.typist.select_language(Language::English);
        field.apply(&outcome.edit);
        assert_eq!(outcome.switched_to, Some(Language::English));
        assert_eq!(field.text, "하");
        assert_eq!(field.composing, 0);
        assert_eq!(
            field.typist.select_language(Language::English),
            Outcome::default(),
            "already there"
        );
    }

    #[test]
    fn outside_the_document_only_finished_text_is_written() {
        let edit = |commit: &str, preedit: &str| Edit {
            commit: commit.into(),
            preedit: preedit.into(),
            ..Edit::default()
        };
        let text = |t: &str| Step::Text(t.into());
        assert_eq!(plan_outside(false, &edit("", "にほ")), []);
        assert_eq!(plan_outside(false, &edit("", "")), []);
        assert_eq!(
            plan_outside(false, &edit("日本", "")),
            [text("日本"), Step::End]
        );
        assert_eq!(
            plan_outside(false, &edit("日本", "g")),
            [text("日本"), Step::End],
            "the next reading is not written"
        );
        assert_eq!(plan_outside(true, &edit("", "に")), [text(""), Step::End]);
        assert_eq!(
            plan_outside(true, &edit("日本", "")),
            [text("日本"), Step::End]
        );
    }

    #[test]
    fn the_plan_for_every_case() {
        let edit = |commit: &str, preedit: &str| Edit {
            commit: commit.into(),
            preedit: preedit.into(),
            ..Edit::default()
        };
        let text = |t: &str| Step::Text(t.into());
        assert_eq!(plan(false, &edit("", "")), []);
        assert_eq!(plan(false, &edit("", "하")), [text("하")]);
        assert_eq!(plan(false, &edit("한", "")), [text("한"), Step::End]);
        assert_eq!(
            plan(false, &edit("한", "글")),
            [text("한"), Step::End, text("글")]
        );
        assert_eq!(plan(true, &edit("", "하")), [text("하")]);
        assert_eq!(plan(true, &edit("", "")), [text(""), Step::End]);
        assert_eq!(plan(true, &edit("한", "")), [text("한"), Step::End]);
        assert_eq!(
            plan(true, &edit("한", "글")),
            [text("한"), Step::End, text("글")]
        );
    }

    fn japanese() -> Typist {
        let mut dict_text = String::new();
        for i in 1..=12 {
            dict_text.push_str(&format!("こうしょう\t候補{i}\n"));
        }
        let words: Arc<dyn engine_japanese::Dictionary> =
            Arc::new(engine_japanese::dictionary::MemoryDictionary::parse(&dict_text).0);
        let session = Session::with_system_languages(
            &config(Language::Japanese),
            Dictionaries::fixed(words),
            Box::new(|_| {}),
            &[],
        );
        let mut typist = Typist::new(session, ToggleKey::Both);
        typist.set_candidate_window(true);
        typist
    }

    #[test]
    fn typist_candidate_helpers_handle_korean_hanja() {
        let mut field = Field::new(korean());
        field.typist.set_candidate_window(true);
        // Idle / plain composition: candidate helpers do nothing.
        assert_eq!(field.typist.select_candidate(0), Outcome::passed());
        assert_eq!(field.typist.choose_candidate(0), Outcome::passed());
        assert_eq!(field.typist.finalize_candidates(), Outcome::passed());
        assert_eq!(field.typist.abort_candidates(), Outcome::passed());

        field.type_letters("gks");
        assert_eq!(field.typist.abort_candidates(), Outcome::passed());
        assert!(field.press(named(VK_HANJA, 0x71), &NO_KEYS, None));
        let list = field.typist.candidates().unwrap().clone();
        assert!(list.items.len() > CandidateList::PAGE_SIZE);

        // Out-of-bounds does nothing.
        assert_eq!(
            field.typist.select_candidate(list.items.len()),
            Outcome::passed()
        );
        assert_eq!(
            field.typist.choose_candidate(list.items.len()),
            Outcome::passed()
        );

        // Move selection without committing, then finalize.
        let outcome = field.typist.select_candidate(10);
        assert!(outcome.eaten);
        field.apply(&outcome.edit);
        assert_eq!(field.typist.candidates().unwrap().selected, 10);
        assert_eq!(field.composing, 1);

        let committed = field.typist.finalize_candidates();
        assert!(committed.eaten);
        field.apply(&committed.edit);
        assert_eq!(field.text, list.items[10]);
        assert_eq!(field.composing, 0);
        assert!(field.typist.candidates().is_none());

        // Choose directly commits the clicked row on page 1.
        field.type_letters("gks");
        assert!(field.press(named(VK_HANJA, 0x71), &NO_KEYS, None));
        let chosen = field.typist.choose_candidate(2);
        assert!(chosen.eaten);
        field.apply(&chosen.edit);
        assert_eq!(field.text, format!("{}{}", list.items[10], list.items[2]));
        assert_eq!(field.composing, 0);

        // Abort returns to Hangul composition without losing the syllable.
        field.type_letters("gks");
        assert!(field.press(named(VK_HANJA, 0x71), &NO_KEYS, None));
        let aborted = field.typist.abort_candidates();
        assert!(aborted.eaten);
        field.apply(&aborted.edit);
        assert!(field.typist.candidates().is_none());
        assert_eq!(field.composing, 1);
        assert!(field.text.ends_with('한'));

        // Turn candidate page forward and back (mouse wheel path).
        assert!(field.press(named(VK_HANJA, 0x71), &NO_KEYS, None));
        let paged = field.typist.turn_candidate_page(true);
        assert!(paged.eaten);
        assert_eq!(field.typist.candidates().unwrap().selected, 9);
        let back = field.typist.turn_candidate_page(false);
        assert!(back.eaten);
        assert_eq!(field.typist.candidates().unwrap().selected, 0);
        let _ = field.typist.abort_candidates();
    }

    #[test]
    fn typist_candidate_helpers_handle_japanese() {
        let mut field = Field::new(japanese());
        field.type_letters("koushou");
        assert!(field.press(named(VK_SPACE, 0x39), &NO_KEYS, Some(' ')));
        let list = field.typist.candidates().unwrap().clone();
        assert!(list.items.len() >= 12);

        // Select across page boundary updates preedit in the document.
        let sel = field.typist.select_candidate(10);
        assert!(sel.eaten);
        field.apply(&sel.edit);
        assert_eq!(field.text, list.items[10]);
        assert_eq!(field.composing, list.items[10].chars().count());

        // Abort reverts conversion to hiragana reading without committing.
        let abort = field.typist.abort_candidates();
        assert!(abort.eaten);
        field.apply(&abort.edit);
        assert_eq!(field.text, "こうしょう");
        assert!(field.composing > 0);
        assert!(field.typist.candidates().is_none());

        // Space again and choose index 1 directly commits it.
        assert!(field.press(named(VK_SPACE, 0x39), &NO_KEYS, Some(' ')));
        let chosen = field.typist.choose_candidate(1);
        assert!(chosen.eaten);
        field.apply(&chosen.edit);
        assert_eq!(field.text, list.items[1]);
        assert_eq!(field.composing, 0);
        assert!(field.typist.candidates().is_none());
    }

    #[test]
    fn typist_surfaces_one_time_notices_without_losing_composition() {
        let mut field = Field::new(korean());
        field.typist.set_candidate_window(true);
        // ㅉ has no Hanja/symbol candidates.
        field.press(letter('w'), &held(&[VK_SHIFT]), None);
        field.press(named(VK_HANJA, 0x73), &NO_KEYS, None);
        assert_eq!(
            field.typist.notice(),
            Some(ime_core::CandidateNotice::NoCandidates)
        );
        assert!(field.typist.candidates().is_none());
        assert_eq!(field.text, "ㅉ");
        field.press(named(VK_HANJA, 0x73), &NO_KEYS, None);
        assert_eq!(field.typist.notice(), None, "fires only once");
    }

    #[test]
    fn right_ctrl_tap_opens_hanja_without_eating_release_and_respects_setting() {
        let rctrl = KeyInfo {
            vk: VK_CONTROL,
            scan: 0x1D,
            extended: true,
            repeat: false,
        };
        let mut field = Field::new(korean());
        field.typist.set_candidate_window(true);
        field.type_letters("a");

        // Strict TSF path: OnTestKeyDown observes press without eating it.
        field.typist.observe_key_down(rctrl, &held(&[VK_CONTROL]));
        assert!(!field.typist.test_key_down(rctrl, &held(&[VK_CONTROL])));
        assert!(field.typist.hanja_tap_ready(rctrl));
        let out = field.typist.key_up(rctrl);
        assert!(!out.eaten, "Ctrl release must reach the application");
        assert!(field.typist.candidates().is_some(), "opens symbol list");
        let _ = field.typist.abort_candidates();

        // Pressing another key cancels the tap (e.g. Right Ctrl+C shortcut).
        field.typist.observe_key_down(rctrl, &held(&[VK_CONTROL]));
        field
            .typist
            .observe_key_down(letter('c'), &held(&[VK_CONTROL]));
        assert!(!field.typist.hanja_tap_ready(rctrl));
        assert!(field.typist.key_up(rctrl).edit.is_none());

        // Holding Left Ctrl cancels the tap.
        field
            .typist
            .observe_key_down(rctrl, &held(&[VK_CONTROL, crate::keys::VK_LCONTROL]));
        assert!(!field.typist.hanja_tap_ready(rctrl));

        // Repeat cancels the tap.
        field.typist.observe_key_down(rctrl, &held(&[VK_CONTROL]));
        field.typist.observe_key_down(
            KeyInfo {
                repeat: true,
                ..rctrl
            },
            &held(&[VK_CONTROL]),
        );
        assert!(!field.typist.hanja_tap_ready(rctrl));

        // Releasing Right Ctrl when not ready clears the armed tap immediately.
        field.typist.set_candidate_window(false);
        field.typist.observe_key_down(rctrl, &held(&[VK_CONTROL]));
        assert!(!field.typist.hanja_tap_ready(rctrl));
        field.typist.clear_hanja_tap_for(rctrl);
        field.typist.set_candidate_window(true);
        assert!(!field.typist.hanja_tap_ready(rctrl));

        // Direct key_down path also works and setting=false disables it.
        field.typist.key_down(rctrl, &NO_KEYS);
        field.typist.set_right_ctrl_hanja(false);
        assert!(!field.typist.hanja_tap_ready(rctrl));
        assert!(field.typist.key_up(rctrl).edit.is_none());
        field.typist.key_down(rctrl, &NO_KEYS);
        assert!(!field.typist.hanja_tap_ready(rctrl));
    }

    #[test]
    fn typist_sync_shared_mode_tracks_last_and_skips_active_composition() {
        use crate::shared_mode::SharedMode;
        let mut field = Field::new(korean_and_japanese(ime_core::SwitchMode::ToggleLast));
        assert_eq!(field.typist.language(), Language::Korean);

        // Switching to English with last=Japanese updates both active and last.
        let changed = field.typist.sync_shared_mode(SharedMode {
            seq: 1,
            language: Language::English,
            last: Some(Language::Japanese),
        });
        assert_eq!(changed, Some(Language::English));
        assert_eq!(field.typist.language(), Language::English);
        assert_eq!(field.typist.last_language(), Some(Language::Japanese));
        // Plain toggle from English now lands on Japanese.
        assert_eq!(
            field.typist.toggle_language().switched_to,
            Some(Language::Japanese)
        );

        // Active composition must never be interrupted by a remote switch.
        field.type_letters("ni");
        assert!(field.typist.has_composition());
        assert_eq!(
            field.typist.sync_shared_mode(SharedMode {
                seq: 2,
                language: Language::Korean,
                last: Some(Language::Korean),
            }),
            None
        );
        assert_eq!(field.typist.language(), Language::Japanese);
    }

    #[test]
    fn extra_switch_shortcuts_and_f9_hanja_agree_between_test_and_key_down() {
        use crate::keys::{VK_CAPITAL, VK_F9};
        let mut field = Field::new(korean_and_japanese(ime_core::SwitchMode::ToggleLast));
        field.typist.set_candidate_window(true);
        let shortcuts = Shortcuts {
            shift_space_toggle: true,
            ctrl_space_toggle: true,
            caps_lock_toggle: true,
            f9_hanja: true,
            ..Shortcuts::default()
        };
        field.typist.set_shortcuts(shortcuts);

        let space = KeyInfo {
            vk: VK_SPACE,
            scan: 0x39,
            extended: false,
            repeat: false,
        };
        let caps = KeyInfo {
            vk: VK_CAPITAL,
            scan: 0x3A,
            extended: false,
            repeat: false,
        };
        let f9 = KeyInfo {
            vk: VK_F9,
            scan: 0x43,
            extended: false,
            repeat: false,
        };

        // Shift+Space toggles Korean -> English -> Korean.
        let shift = held(&[VK_SHIFT]);
        assert!(field.typist.test_key_down(space, &shift));
        assert!(!field.typist.finishes_composition(space, &shift));
        let out = field.typist.key_down(space, &shift);
        assert!(out.eaten);
        assert_eq!(out.switched_to, Some(Language::English));

        // Ctrl+Space toggles English -> Korean; Ctrl+Shift+Space advances to Japanese.
        let ctrl = held(&[VK_CONTROL]);
        assert!(field.typist.test_key_down(space, &ctrl));
        assert_eq!(
            field.typist.key_down(space, &ctrl).switched_to,
            Some(Language::Korean)
        );
        let ctrl_shift = held(&[VK_CONTROL, VK_SHIFT]);
        assert!(field.typist.test_key_down(space, &ctrl_shift));
        assert_eq!(
            field.typist.key_down(space, &ctrl_shift).switched_to,
            Some(Language::Japanese)
        );

        // Caps Lock toggles Japanese -> English -> Japanese, and repeat is swallowed without re-toggling.
        assert!(field.typist.test_key_down(caps, &NO_KEYS));
        assert_eq!(
            field.typist.key_down(caps, &NO_KEYS).switched_to,
            Some(Language::English)
        );
        let caps_repeat = KeyInfo {
            repeat: true,
            ..caps
        };
        let rep = field.typist.key_down(caps_repeat, &NO_KEYS);
        assert!(rep.eaten && rep.switched_to.is_none());

        // Switch back to Korean and verify F9 triggers Hanja while composing, passes through when idle.
        field.typist.select_language(Language::Korean);
        assert!(!field.typist.test_key_down(f9, &NO_KEYS));
        assert!(!field.typist.key_down(f9, &NO_KEYS).eaten);

        field.type_letters("gks"); // 한
        assert!(field.typist.test_key_down(f9, &NO_KEYS));
        let hanja = field.typist.key_down(f9, &NO_KEYS);
        assert!(hanja.eaten);
        assert!(field.typist.candidates().is_some());
    }
}
