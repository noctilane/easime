//! Chinese typed over the real Wayland client connection: candidates from the
//! first letter on, what each key takes, and what reaches the application.

mod common;

use common::{Fake, Globals, PanelEv, Req};
use easime_config::Config;
use engine_chinese::Script;
use ime_core::Language;

const ESCAPE: u32 = 1;
const KEY_2: u32 = 3;
const BACKSPACE: u32 = 14;
const ENTER: u32 = 28;
const SPACE: u32 = 57;
const COMMA: u32 = 51;
const DOWN: u32 = 108;
const TOGGLE: u32 = 122;

const N: u32 = 49;
const I: u32 = 23;
const H: u32 = 35;
const A: u32 = 30;
const O: u32 = 24;
const M: u32 = 50;
const NIHAO: [u32; 5] = [N, I, H, A, O];

const WORDS: &str = "ni'hao\t你好\t100\nni\t你\t200\nni\t尼\t900\nhao\t好\t200\nhao\t号\t900\n";

/// Simplified Chinese is the only language, so typing starts in it.
fn chinese() -> Config {
    let mut config = Config::default();
    config.languages.enabled = Some(vec![Language::ChineseSimplified]);
    config
}

/// Focus a text field and type "nihao".
fn typed(config: Config) -> Fake {
    let mut fake = Fake::start_chinese(config, Script::Simplified, WORDS);
    fake.activate();
    fake.tap_all(&NIHAO);
    let shot = fake.wait_for_indicator_shown();
    assert!(shot.width > 48 && shot.height > 48, "a candidate window");
    let requests = fake.settle();
    assert_eq!(last_preedit(&requests), Some("ni'hao"));
    assert!(commits(&requests).is_empty());
    let _ = fake.settle_panel();
    fake
}

fn commits(requests: &[Req]) -> Vec<&str> {
    requests
        .iter()
        .filter_map(|r| match r {
            Req::CommitString { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn last_preedit(requests: &[Req]) -> Option<&str> {
    requests.iter().rev().find_map(|r| match r {
        Req::PreeditString { text, .. } => Some(text.as_str()),
        _ => None,
    })
}

/// True if the key press itself was handed on to the application.
fn forwarded(requests: &[Req], key: u32) -> bool {
    requests
        .iter()
        .any(|r| matches!(r, Req::Key { key: k, state: 1 | 2, .. } if *k == key))
}

/// The candidate window takes the place of the language box on the same
/// surface; the surface does not go away and come back in between.
#[test]
fn the_first_letter_turns_the_box_into_the_window_without_a_gap() {
    let mut config = chinese();
    config.appearance.hide_indicator_on_type = true;
    let mut fake = Fake::start_chinese(config, Script::Simplified, WORDS);
    fake.activate();
    fake.tap_all(&[TOGGLE, TOGGLE]);
    let shot = fake.wait_for_indicator_shown();
    assert_eq!(shot.width, shot.height, "the language box");
    let _ = fake.settle_panel();
    fake.tap_all(&[N]);
    let shown = fake.wait_for_indicator_events();
    let gap = |e: &PanelEv| {
        matches!(
            e,
            PanelEv::Commit {
                attached_null: true,
                ..
            }
        )
    };
    assert!(!shown.iter().any(gap), "{shown:?}");
    assert!(!fake.settle_panel().iter().any(gap));
    assert!(fake.indicator_mapped());
}

#[test]
fn space_takes_the_marked_candidate_and_the_window_goes() {
    let mut fake = typed(chinese());
    fake.tap_all(&[SPACE]);
    let requests = fake.settle();
    assert_eq!(commits(&requests), ["你好"]);
    assert!(!forwarded(&requests, SPACE));
    fake.wait_for_indicator_hidden();

    // With nothing being typed, Space is the application's.
    fake.tap_all(&[SPACE]);
    assert!(forwarded(&fake.settle(), SPACE));
}

#[test]
fn a_number_takes_one_word_and_the_rest_is_typed_on() {
    let mut fake = typed(chinese());
    fake.tap_all(&[KEY_2]);
    let requests = fake.settle();
    assert!(commits(&requests).is_empty(), "letters are left");
    assert_eq!(last_preedit(&requests), Some("你hao"));
    fake.tap_all(&[DOWN, SPACE]);
    assert_eq!(commits(&fake.settle()), ["你号"]);
    fake.wait_for_indicator_hidden();
}

#[test]
fn enter_keeps_the_letters_and_escape_drops_them() {
    let mut fake = typed(chinese());
    fake.tap_all(&[ENTER]);
    let requests = fake.settle();
    assert_eq!(commits(&requests), ["nihao"]);
    assert!(!forwarded(&requests, ENTER));
    fake.wait_for_indicator_hidden();

    let mut fake = typed(chinese());
    fake.tap_all(&[BACKSPACE, ESCAPE]);
    let requests = fake.settle();
    assert!(commits(&requests).is_empty());
    assert_eq!(last_preedit(&requests), Some(""));
    fake.wait_for_indicator_hidden();
}

#[test]
fn a_key_held_after_it_took_a_word_types_nothing_more() {
    for key in [SPACE, ENTER] {
        let mut fake = Fake::start_chinese(chinese(), Script::Simplified, WORDS);
        // Rate 0: the compositor repeats the key.
        fake.activate_with(0, 0);
        fake.tap_all(&NIHAO);
        let _ = fake.settle();
        fake.press(key);
        fake.repeat(key);
        fake.repeat(key);
        fake.release(key);
        let requests = fake.settle();
        assert_eq!(commits(&requests).len(), 1, "key {key}: {requests:#?}");
        assert!(!forwarded(&requests, key), "key {key}: {requests:#?}");
    }
}

#[test]
fn switching_the_language_or_the_field_keeps_what_was_typed() {
    let mut fake = typed(chinese());
    fake.tap_all(&[TOGGLE]);
    assert_eq!(commits(&fake.settle()), ["nihao"]);

    let mut fake = typed(chinese());
    fake.deactivate();
    assert_eq!(commits(&fake.take_requests()), ["nihao"]);
    fake.wait_for_indicator_hidden();
}

#[test]
fn the_clipboard_search_never_takes_a_word_that_is_not_on_the_screen() {
    let mut config = chinese();
    config.clipboard.enabled = true;
    let mut fake = Fake::start_chinese(config, Script::Simplified, WORDS);
    fake.activate();
    let logo = fake.mod_mask("Mod4");
    let key_v = fake.evdev_for_keysym(0x76);
    fake.modifiers(logo, 0, 0, 0);
    fake.tap_all(&[key_v]);
    fake.modifiers(0, 0, 0, 0);
    let empty = fake.wait_for_indicator_shown();
    assert_eq!(empty.width, 520, "the popup");
    let _ = fake.settle();
    fake.tap_all(&NIHAO);
    let _ = fake.settle_panel();
    let requests = fake.settle();
    assert!(commits(&requests).is_empty() && last_preedit(&requests).is_none());
    // The letters go into the search, which the first Escape clears.
    fake.tap_all(&[SPACE]);
    let _ = fake.settle_panel();
    assert!(commits(&fake.settle()).is_empty());
    fake.tap_all(&[ESCAPE]);
    let _ = fake.settle();
    assert!(fake.indicator_mapped(), "the search was not empty");
    fake.tap_all(&[ESCAPE]);
    fake.wait_for_indicator_hidden();
}

#[test]
fn a_mark_takes_the_sentence_and_is_the_chinese_one() {
    let mut fake = typed(chinese());
    fake.tap_all(&[COMMA]);
    assert_eq!(commits(&fake.settle()).concat(), "你好，");
    fake.wait_for_indicator_hidden();
}

#[test]
fn traditional_chinese_is_its_own_language() {
    let mut config = chinese();
    config.languages.enabled = Some(vec![Language::ChineseTraditional]);
    let words = "ma\t嗎\t100\nma\t媽\t200\n";
    let mut fake = Fake::start_chinese(config, Script::Traditional, words);
    fake.activate();
    fake.tap_all(&[M, A]);
    fake.wait_for_indicator_shown();
    let _ = fake.settle();
    fake.tap_all(&[KEY_2]);
    assert_eq!(commits(&fake.settle()), ["媽"]);
    fake.wait_for_indicator_hidden();
}

/// KWin without the panel, or a panel that could not be made.
#[test]
fn without_a_window_the_letters_stay_and_no_word_is_taken() {
    let mut fake = Fake::start_chinese_with_globals(
        chinese(),
        Script::Simplified,
        WORDS,
        Globals {
            input_panel: false,
            ..Globals::default()
        },
    );
    fake.activate();
    fake.tap_all(&NIHAO);
    let requests = fake.settle();
    assert!(commits(&requests).is_empty());
    fake.tap_all(&[KEY_2]);
    let requests = fake.settle();
    let typed = commits(&requests).concat();
    assert!(typed.starts_with("nihao"), "{requests:?}");
    assert!(
        typed == "nihao2" || forwarded(&requests, KEY_2),
        "{requests:?}"
    );
}

#[test]
fn without_a_dictionary_the_letters_are_typed_and_the_window_says_why_once() {
    let mut fake = Fake::start_chinese(chinese(), Script::Traditional, WORDS);
    fake.activate();
    fake.tap_all(&[N, I]);
    let shot = fake.wait_for_indicator_shown();
    assert!(shot.width > shot.height, "the notice, not the language box");
    fake.tap_all(&[SPACE]);
    assert_eq!(commits(&fake.settle()).concat(), "ni");
    fake.wait_for_indicator_hidden();
    fake.tap_all(&[N, I]);
    let _ = fake.settle();
    let _ = fake.settle_panel();
    assert!(!fake.indicator_mapped(), "said once");
}

/// The time of the language box is over while candidates are on the screen.
#[test]
fn the_end_of_the_box_does_not_take_the_candidates_along() {
    let mut config = chinese();
    config.appearance.indicator_ms = 150;
    let mut fake = Fake::start_chinese(config, Script::Simplified, WORDS);
    fake.activate();
    fake.tap_all(&[TOGGLE, TOGGLE]);
    fake.wait_for_indicator_shown();
    fake.tap_all(&NIHAO);
    let _ = fake.settle();
    std::thread::sleep(std::time::Duration::from_millis(300));
    let _ = fake.settle_panel();
    assert!(fake.indicator_mapped());
    fake.tap_all(&[SPACE]);
    assert_eq!(commits(&fake.settle()), ["你好"]);
}
