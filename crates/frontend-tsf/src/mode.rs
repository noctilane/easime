//! The input mode easime tells Windows about: whether the keyboard is "open"
//! and whether it types the native script.
//!
//! Windows keeps these two values for every thread (the TSF compartments
//! `GUID_COMPARTMENT_KEYBOARD_OPENCLOSE` and
//! `GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION`) and shows them to programs
//! that use the old input method interface (IMM32) as the open status and the
//! conversion mode of their input context. Such programs reach a text service
//! through a bridge of Windows, and that bridge finishes a composition that is
//! going on while the keyboard is closed. A text service that composes without
//! ever opening the keyboard therefore loses every composition after one key:
//! Excel's cells showed each jamo on its own (ㅎㅏㄴㄱㅡㄹ, 2026-11-10). Microsoft's
//! Korean input method and the open-source ones keep both values in step with
//! their mode, and so does easime.
//!
//! What the numbers mean depends on the language the keyboard is listed under
//! in Windows. easime is listed under Korean, and also under the user's other
//! languages (Japanese, for example), and the user picks one of those entries.
//! Under a Japanese keyboard, a native mode without the full-shape and roman
//! flags means half-width katakana typed by kana: there easime's Korean and
//! English came out as half-width katakana in Excel (2026-12-03). So under a
//! Japanese keyboard easime says what the Japanese input methods say (Mozc:
//! hiragana is native, full shape and roman; English is roman alone).
//!
//! The values are plain numbers, so the mapping is tested on every OS; the
//! service writes them (`service.rs`).

use ime_core::Language;

/// `TF_CONVERSIONMODE_ALPHANUMERIC`: Latin letters, as the keys say.
pub const ALPHANUMERIC: u32 = 0x0000;
/// `TF_CONVERSIONMODE_NATIVE`: the script of the language (Hangul mode, for a
/// keyboard listed under Korean).
pub const NATIVE: u32 = 0x0001;
/// `TF_CONVERSIONMODE_FULLSHAPE`: full-width characters.
pub const FULLSHAPE: u32 = 0x0008;
/// `TF_CONVERSIONMODE_ROMAN`: kana typed by romaji, not by the kana keys.
pub const ROMAN: u32 = 0x0010;

/// The primary language of a Windows language id (`PRIMARYLANGID`).
fn primary(lang_id: u16) -> u16 {
    lang_id & 0x03FF
}
const LANG_JAPANESE: u16 = 0x11;
const LANG_KOREAN: u16 = 0x12;

/// What Windows is told about the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputMode {
    /// The keyboard open/close state: open while easime composes text.
    pub open: bool,
    /// The conversion mode ([`ALPHANUMERIC`] or [`NATIVE`]).
    pub conversion: u32,
}

/// The mode of `language` while easime is the keyboard listed under the
/// Windows language `keyboard` (a LANGID): closed in English (the keys go to the
/// program as they are), open in every language easime composes.
///
/// Under a Japanese keyboard the conversion mode is the Japanese one: roman
/// alone in English, hiragana (native, full shape, roman) otherwise. Under any
/// other keyboard only the native flag is used: the others (full shape,
/// katakana, roman) mean other things under a Korean keyboard.
pub fn of(language: Language, keyboard: u16) -> InputMode {
    if primary(keyboard) == LANG_JAPANESE {
        return if language == Language::English {
            InputMode {
                open: false,
                conversion: ROMAN,
            }
        } else {
            InputMode {
                open: true,
                conversion: NATIVE | FULLSHAPE | ROMAN,
            }
        };
    }
    if language == Language::English {
        InputMode {
            open: false,
            conversion: ALPHANUMERIC,
        }
    } else {
        InputMode {
            open: true,
            conversion: NATIVE,
        }
    }
}

/// Whether the text being composed is shown the Korean way: one syllable that
/// the selection covers as an "interim character" (the block the Microsoft
/// Korean input method shows), instead of a cursor after it. `units` is the
/// length of the composition in UTF-16 units; an interim character is exactly
/// one. Programs with Korean-specific handling expect it, and the bridge for
/// IMM32 programs passes it on as the Korean composition message. It is the
/// Korean keyboard's convention, so only under a keyboard listed under Korean.
pub fn interim_character(language: Language, units: usize, keyboard: u16) -> bool {
    primary(keyboard) == LANG_KOREAN && language == Language::Korean && units == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    const KOREAN_KEYBOARD: u16 = 0x0412;
    const JAPANESE_KEYBOARD: u16 = 0x0411;

    #[test]
    fn english_is_closed_and_every_composing_language_is_open() {
        assert_eq!(
            of(Language::English, KOREAN_KEYBOARD),
            InputMode {
                open: false,
                conversion: ALPHANUMERIC
            }
        );
        for language in [
            Language::Korean,
            Language::Japanese,
            Language::ChineseSimplified,
            Language::ChineseTraditional,
        ] {
            assert_eq!(
                of(language, KOREAN_KEYBOARD),
                InputMode {
                    open: true,
                    conversion: NATIVE
                },
                "{language:?}"
            );
        }
    }

    #[test]
    fn under_a_japanese_keyboard_the_modes_are_the_japanese_ones() {
        // Not half-width katakana typed by kana (native alone), which is what
        // the Korean mode means under a Japanese keyboard.
        assert_eq!(
            of(Language::English, JAPANESE_KEYBOARD),
            InputMode {
                open: false,
                conversion: ROMAN
            }
        );
        for language in [Language::Korean, Language::Japanese] {
            assert_eq!(
                of(language, JAPANESE_KEYBOARD),
                InputMode {
                    open: true,
                    conversion: NATIVE | FULLSHAPE | ROMAN
                },
                "{language:?}"
            );
        }
        // The sub-language does not matter.
        assert_eq!(of(Language::English, 0x0811).conversion, ROMAN);
    }

    #[test]
    fn only_one_korean_syllable_is_an_interim_character() {
        let k = KOREAN_KEYBOARD;
        assert!(interim_character(Language::Korean, 1, k));
        assert!(
            !interim_character(Language::Korean, 0, k),
            "nothing composed"
        );
        assert!(!interim_character(Language::Korean, 2, k));
        assert!(
            !interim_character(Language::Japanese, 1, k),
            "kana grow into a reading: a cursor after them"
        );
        assert!(!interim_character(Language::English, 1, k));
        assert!(
            !interim_character(Language::Korean, 1, JAPANESE_KEYBOARD),
            "a Korean keyboard's convention"
        );
    }
}
