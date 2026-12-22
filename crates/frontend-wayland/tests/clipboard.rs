//! Clipboard history popup key handling over the real Wayland connection:
//! non-composed characters in Korean/Japanese modes must reach the search query
//! and switching languages inside the popup must never leak text to the target
//! application.

mod common;

use common::{Fake, Req, korean_only};

const HANGUL_KEY: u32 = 122;
const ESCAPE: u32 = 1;
const KEY_1: u32 = 2;
const SPACE: u32 = 57;

fn open_popup(fake: &mut Fake) {
    let logo = fake.mod_mask("Mod4");
    let key_v = fake.evdev_for_keysym(0x76);
    fake.modifiers(logo, 0, 0, 0);
    fake.tap_all(&[key_v]);
    fake.modifiers(0, 0, 0, 0);
    let shot = fake.wait_for_indicator_shown();
    assert_eq!(shot.width, 520);
    let _ = fake.settle();
}

#[test]
fn clipboard_search_keeps_language_switch_and_unhandled_chars_inside_popup() {
    let mut config = korean_only();
    config.clipboard.enabled = true;
    let mut fake = Fake::start_with(config);
    fake.activate();

    // 1. Compose "한" in the popup search box, then press Hangul/English key:
    // "한" must move into the popup search query instead of committing to the
    // target application, and typing English "a" appends to the query.
    open_popup(&mut fake);
    fake.tap_all(&[34, 37, 31, HANGUL_KEY, 30]);
    let requests = fake.settle();
    assert!(
        !requests
            .iter()
            .any(|r| matches!(r, Req::CommitString { .. } | Req::PreeditString { .. })),
        "language switch inside clipboard popup leaked text: {requests:#?}"
    );
    // First Escape clears the non-empty query ("한a"); popup stays open.
    fake.tap_all(&[ESCAPE]);
    let _ = fake.settle();
    assert!(
        fake.indicator_mapped(),
        "popup should remain open after clearing query"
    );
    // Second Escape closes the now-empty popup.
    fake.tap_all(&[ESCAPE]);
    fake.wait_for_indicator_hidden();

    // 2. Switch back to Korean and open popup: digits and Space (which
    // HangulEngine leaves unhandled) must still append to the search query.
    fake.tap_all(&[HANGUL_KEY]);
    let _ = fake.wait_for_indicator_shown();
    open_popup(&mut fake);
    fake.tap_all(&[KEY_1, SPACE]);
    let requests = fake.settle();
    assert!(
        !requests
            .iter()
            .any(|r| matches!(r, Req::CommitString { .. } | Req::PreeditString { .. })),
        "{requests:#?}"
    );
    // Because "1 " entered the search query, first Escape clears query (stays
    // open) and second Escape closes the popup.
    fake.tap_all(&[ESCAPE]);
    let _ = fake.settle();
    assert!(
        fake.indicator_mapped(),
        "digits and space in Korean mode must populate search query"
    );
    fake.tap_all(&[ESCAPE]);
    fake.wait_for_indicator_hidden();
}
