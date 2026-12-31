//! Which Windows keyboard a program on the old input method interface needs for
//! the language easime types, and when to change to it.
//!
//! easime is one input method that Windows may list under several languages
//! ([`crate::profiles`]). Programs that speak TSF do not care which of these
//! entries is active. A program that reaches easime through the bridge for the
//! old interface (Excel's cells, [`Document::LegacyBridge`]) does: under a
//! Korean keyboard the bridge keeps only one Hangul syllable as a composition,
//! so Japanese has to be composed in easime's own window
//! ([`crate::mode::composes_outside`]). Under the keyboard of the language that
//! is typed, the program composes it in its cell. So there easime moves to its
//! own entry under that language: Japanese goes to the easime under Japanese,
//! Korean back to the easime under Korean (decision of 2026-12-04).
//!
//! **Only what the user has switched on.** The move is a choice between entries
//! the user already has in their language list, never an addition to it. Where
//! the entry is missing, everything stays as it was, the window included.
//!
//! **Never against the user.** Someone who picks another entry by hand
//! (Win+Space) keeps it until they choose another language in easime or come
//! back to the program. A move Windows does not make is tried twice, then left.
//!
//! Everything here is plain numbers and rules, tested on every OS; the service
//! makes the calls (`service.rs`, `switcher.rs`).

use crate::mode::Document;
use ime_core::Language;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Japanese (ja-JP).
pub const JAPANESE: u16 = 0x0411;
/// Chinese, simplified (zh-CN).
pub const CHINESE_SIMPLIFIED: u16 = 0x0804;
/// Chinese, traditional (zh-TW).
pub const CHINESE_TRADITIONAL: u16 = 0x0404;

/// The languages besides Korean whose keyboards easime moves to. The installer
/// lists easime under them (without switching it on), and the settings app
/// offers to switch it on there.
pub const EXTRA: [u16; 3] = [JAPANESE, CHINESE_SIMPLIFIED, CHINESE_TRADITIONAL];

/// How long a language handed over to the next activation counts. The
/// activation follows the move at once, or when Windows gets round to
/// changing the input language.
const HANDOFF_LASTS: Duration = Duration::from_secs(3);
/// An activation this soon after the program came to the front is Windows
/// bringing its current keyboard along, not a choice made in this program.
const ARRIVAL_LASTS: Duration = Duration::from_secs(1);
/// How often a move is tried without Windows making it.
const TRIES: u8 = 2;

/// The keyboards `language` is composed under in place, best first. English is
/// typed under any. The Chinese keyboards stand in for each other: the bridge
/// tells languages apart, not regions.
fn homes(language: Language) -> &'static [u16] {
    match language {
        Language::English => &[],
        Language::Korean => &[crate::profiles::KOREAN],
        Language::Japanese => &[JAPANESE],
        Language::ChineseSimplified => &[CHINESE_SIMPLIFIED, CHINESE_TRADITIONAL],
        Language::ChineseTraditional => &[CHINESE_TRADITIONAL, CHINESE_SIMPLIFIED],
    }
}

/// The keyboard to move to for typing `language` in `document` while `keyboard`
/// (a Windows language id) is active: the first one the user has easime
/// switched on under. `None` when there is nothing to do or nowhere to go.
pub fn wanted(
    language: Language,
    keyboard: u16,
    document: Document,
    switched_on: impl Fn(u16) -> bool,
) -> Option<u16> {
    if document != Document::LegacyBridge {
        return None;
    }
    let homes = homes(language);
    let at_home = homes
        .iter()
        .any(|&home| crate::mode::primary(home) == crate::mode::primary(keyboard));
    if at_home {
        // It composes in place here. Only from the other Chinese keyboard to
        // the one of the script itself, whose region the program goes by for
        // what it does with the language (its fonts).
        let best = *homes.first()?;
        return (homes.contains(&keyboard) && keyboard != best && switched_on(best))
            .then_some(best);
    }
    homes.iter().copied().find(|&home| switched_on(home))
}

/// The language typed and the last one that was not English, handed over to the
/// service Windows starts under the other keyboard.
pub type Languages = (Language, Option<Language>);

/// What an activation of the service is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activation {
    /// The first one in this thread: nothing has been decided here yet.
    First,
    /// Our own move: go on with these languages. With `true` the user has just
    /// chosen the language, and the mode box is still to be shown: the one of
    /// the service that was stopped went away with it, before Windows drew it.
    Moved(Languages, bool),
    /// Windows brought its current keyboard to the program that came to the front.
    Arrived,
    /// The user picked this keyboard.
    Chosen,
}

/// What a thread remembers about its keyboard. It outlives the service, which
/// Windows stops and starts again when the keyboard changes.
#[derive(Debug, Default)]
pub struct Keyboards {
    started: bool,
    handoff: Option<(Languages, bool, Instant)>,
    /// The user has just chosen a language in easime.
    announce: bool,
    /// When the program last came to the front.
    arrived: Option<Instant>,
    /// The keyboard the user picked by hand, which is left alone.
    chosen: Option<u16>,
    /// The user picked a keyboard, and Windows has not said which yet (while
    /// it starts the service it may still name the one before).
    choosing: bool,
    tries: HashMap<u16, u8>,
}

impl Keyboards {
    /// The service was started. Which keyboard it is under is what [`Self::seen`]
    /// says next.
    pub fn activated(&mut self, now: Instant) -> Activation {
        let first = !std::mem::replace(&mut self.started, true);
        if let Some((languages, announce, since)) = self.handoff.take()
            && now.duration_since(since) < HANDOFF_LASTS
        {
            return Activation::Moved(languages, announce);
        }
        if first {
            return Activation::First;
        }
        if self
            .arrived
            .is_some_and(|since| now.duration_since(since) < ARRIVAL_LASTS)
        {
            return Activation::Arrived;
        }
        self.choosing = true;
        Activation::Chosen
    }

    /// The user chose a language in easime: what they want is that language, so
    /// an earlier choice of a keyboard no longer counts, and a move that failed
    /// is worth trying again.
    pub fn language_chosen(&mut self) {
        self.chosen = None;
        self.choosing = false;
        self.tries.clear();
        self.announce = true;
    }

    /// Whether the user has chosen a language since this was last asked: a
    /// move made now is part of that choice.
    pub fn take_announce(&mut self) -> bool {
        std::mem::take(&mut self.announce)
    }

    /// The program came to the front.
    pub fn arrived(&mut self, now: Instant) {
        self.arrived = Some(now);
        self.chosen = None;
        self.choosing = false;
    }

    /// Windows says `keyboard` is active: a move to it has worked, or it is the
    /// one the user just picked.
    pub fn seen(&mut self, keyboard: u16) {
        self.tries.remove(&keyboard);
        if std::mem::take(&mut self.choosing) {
            self.chosen = Some(keyboard);
        }
    }

    /// Whether moving away from `keyboard` to `target` is to be tried.
    pub fn may_move(&self, keyboard: u16, target: u16) -> bool {
        self.chosen != Some(keyboard) && self.tries.get(&target).copied().unwrap_or(0) < TRIES
    }

    /// The move to `target` is about to be made, with `languages` for the
    /// service that Windows starts there, which shows the mode box if the user
    /// has just chosen the language (`announce`).
    pub fn moving(&mut self, target: u16, languages: Languages, announce: bool, now: Instant) {
        *self.tries.entry(target).or_default() += 1;
        self.handoff = Some((languages, announce, now));
    }

    /// Windows refused the move: the next start of the service is not its end.
    pub fn stayed(&mut self) {
        self.handoff = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::KOREAN;

    #[test]
    fn a_refused_move_leaves_nothing_for_the_next_start() {
        let now = Instant::now();
        let mut keyboards = Keyboards::default();
        assert_eq!(keyboards.activated(now), Activation::First);
        let languages = (Language::Japanese, None);
        keyboards.moving(0x0411, languages, true, now);
        keyboards.stayed();
        assert_eq!(keyboards.activated(now), Activation::Chosen);
    }

    const BRIDGE: Document = Document::LegacyBridge;

    fn all(_: u16) -> bool {
        true
    }

    #[test]
    fn each_language_goes_to_its_own_keyboard_in_an_old_program() {
        use Language::*;
        for (language, keyboard, target) in [
            (Japanese, KOREAN, Some(JAPANESE)),
            (Korean, JAPANESE, Some(KOREAN)),
            (ChineseSimplified, KOREAN, Some(CHINESE_SIMPLIFIED)),
            (ChineseTraditional, JAPANESE, Some(CHINESE_TRADITIONAL)),
            (Korean, CHINESE_SIMPLIFIED, Some(KOREAN)),
            // There already.
            (Korean, KOREAN, None),
            (Japanese, JAPANESE, None),
            (ChineseSimplified, CHINESE_SIMPLIFIED, None),
            // In place either way, but the program goes by the region too.
            (
                ChineseSimplified,
                CHINESE_TRADITIONAL,
                Some(CHINESE_SIMPLIFIED),
            ),
            (
                ChineseTraditional,
                CHINESE_SIMPLIFIED,
                Some(CHINESE_TRADITIONAL),
            ),
            // Another region of the language is the user's own choice.
            (ChineseTraditional, 0x0C04, None),
            // English is typed under any keyboard.
            (English, KOREAN, None),
            (English, JAPANESE, None),
        ] {
            assert_eq!(
                wanted(language, keyboard, BRIDGE, all),
                target,
                "{language:?} under {keyboard:04X}"
            );
        }
    }

    #[test]
    fn programs_that_speak_tsf_are_left_alone() {
        for document in [
            Document::Native,
            Document::TransitoryExtension,
            Document::TransitoryNative,
        ] {
            assert_eq!(wanted(Language::Japanese, KOREAN, document, all), None);
        }
    }

    #[test]
    fn only_a_keyboard_the_user_switched_on_is_moved_to() {
        assert_eq!(
            wanted(Language::Japanese, KOREAN, BRIDGE, |_| false),
            None,
            "the reading stays in easime's window"
        );
        assert_eq!(
            wanted(Language::ChineseSimplified, KOREAN, BRIDGE, |id| id
                == CHINESE_TRADITIONAL),
            Some(CHINESE_TRADITIONAL),
            "the other Chinese keyboard composes in place too"
        );
        assert_eq!(
            wanted(
                Language::ChineseSimplified,
                CHINESE_TRADITIONAL,
                BRIDGE,
                |id| id == CHINESE_TRADITIONAL
            ),
            None,
            "and stays"
        );
    }

    #[test]
    fn the_languages_are_handed_over_to_the_next_activation_once() {
        let now = Instant::now();
        let languages = (Language::Japanese, Some(Language::Japanese));
        let mut keyboards = Keyboards::default();
        assert_eq!(keyboards.activated(now), Activation::First);
        keyboards.moving(JAPANESE, languages, false, now);
        assert_eq!(
            keyboards.activated(now),
            Activation::Moved(languages, false)
        );
        assert_eq!(keyboards.activated(now), Activation::Chosen);
        // A move nothing came of does not decide about a later activation.
        keyboards.moving(KOREAN, languages, false, now);
        assert_eq!(keyboards.activated(now + HANDOFF_LASTS), Activation::Chosen);
    }

    #[test]
    fn the_mode_box_of_a_choice_is_handed_over_with_the_move_it_leads_to() {
        let now = Instant::now();
        let languages = (Language::Japanese, None);
        let mut keyboards = Keyboards::default();
        keyboards.activated(now);
        assert!(!keyboards.take_announce(), "nobody chose anything");
        keyboards.language_chosen();
        let announce = keyboards.take_announce();
        keyboards.moving(JAPANESE, languages, announce, now);
        assert_eq!(keyboards.activated(now), Activation::Moved(languages, true));
        assert!(!keyboards.take_announce(), "a later move shows no box");
    }

    #[test]
    fn a_keyboard_the_user_picked_stays_until_they_choose_a_language_or_come_back() {
        let now = Instant::now();
        let mut keyboards = Keyboards::default();
        keyboards.activated(now);
        assert!(keyboards.may_move(KOREAN, JAPANESE), "nothing chosen yet");
        assert_eq!(keyboards.activated(now), Activation::Chosen);
        keyboards.seen(KOREAN);
        assert!(!keyboards.may_move(KOREAN, JAPANESE));
        assert!(
            keyboards.may_move(JAPANESE, KOREAN),
            "only the one they picked is kept"
        );
        keyboards.language_chosen();
        assert!(keyboards.may_move(KOREAN, JAPANESE));
        keyboards.activated(now);
        keyboards.seen(KOREAN);
        keyboards.seen(KOREAN);
        assert!(!keyboards.may_move(KOREAN, JAPANESE));
        keyboards.arrived(now);
        assert!(keyboards.may_move(KOREAN, JAPANESE));
    }

    #[test]
    fn windows_bringing_its_keyboard_along_is_not_a_choice() {
        let now = Instant::now();
        let mut keyboards = Keyboards::default();
        keyboards.activated(now);
        keyboards.arrived(now);
        assert_eq!(keyboards.activated(now), Activation::Arrived);
        keyboards.seen(KOREAN);
        assert!(keyboards.may_move(KOREAN, JAPANESE));
        assert_eq!(keyboards.activated(now + ARRIVAL_LASTS), Activation::Chosen);
    }

    #[test]
    fn a_move_windows_does_not_make_is_tried_twice() {
        let now = Instant::now();
        let languages = (Language::Japanese, None);
        let mut keyboards = Keyboards::default();
        keyboards.moving(JAPANESE, languages, false, now);
        assert!(keyboards.may_move(KOREAN, JAPANESE));
        keyboards.moving(JAPANESE, languages, false, now);
        assert!(!keyboards.may_move(KOREAN, JAPANESE), "given up");
        assert!(keyboards.may_move(JAPANESE, KOREAN), "another is not");
        keyboards.language_chosen();
        assert!(keyboards.may_move(KOREAN, JAPANESE), "a new choice");
        keyboards.moving(JAPANESE, languages, false, now);
        keyboards.moving(JAPANESE, languages, false, now);
        keyboards.seen(JAPANESE);
        assert!(keyboards.may_move(KOREAN, JAPANESE), "it worked after all");
    }
}
