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
//! **Kana lock.** A Japanese keyboard layout types half-width katakana for the
//! letter keys while the toggle of the virtual key 0x15 (`VK_KANA`) is on. The
//! same number is `VK_HANGUL`, and under a Korean keyboard Windows turns that
//! toggle on while the conversion mode is native (it is how programs ask
//! "Hangul mode?"). The toggle belongs to the thread, not to the keyboard: a
//! user who typed Korean under the Korean keyboard and then chose easime under
//! Japanese kept it, and every key easime passed on in English came out as
//! half-width katakana (Excel, 2026-12-04). easime never types kana through
//! the layout, so under a Japanese keyboard it turns the toggle off before a
//! key ([`kana_locked`]), as Mozc does on every key.
//!
//! **A reading kept out of the document.** Under a Korean keyboard, a program
//! on the old input method interface keeps only the Korean kind of
//! composition, one interim character: any other composition is ended after
//! every key, and what it held stays as finished text (Japanese `nihon` came
//! out as `nいhおn` in Excel, 2026-11-12 and 2026-12-04). There a language
//! whose composition is longer than one syllable is composed outside the
//! document ([`composes_outside`]): the reading is shown in easime's window
//! next to the cursor and only finished text is written.
//!
//! Modern TSF programs (browsers, Electron apps, Windows Terminal) and
//! Windows' Edit/RichEdit controls also mark their contexts `TF_SS_TRANSITORY`,
//! so that flag alone does not mean a program uses the old IMM32 bridge:
//! [`Document`] and [`classify_document`] separate true legacy bridge
//! documents ([`Document::LegacyBridge`]) from TSF-capable documents.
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
pub(crate) fn primary(lang_id: u16) -> u16 {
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

/// What kind of document a TSF context belongs to, for deciding whether a
/// multi-character composition stays in the document or is kept outside in
/// easime's window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Document {
    /// A full TSF document (`TF_SS_TRANSITORY` is clear: Word, WPF, Firefox).
    Native,
    /// A transitory context backed by a full TSF parent document via
    /// `GUID_COMPARTMENT_TRANSITORYEXTENSION_PARENT` (Edit, RichEdit).
    TransitoryExtension,
    /// A legacy IMM32 document emulated through Windows' CUAS bridge
    /// (`TF_SS_TRANSITORY` with no full parent and CUAS's emulated flag set:
    /// Excel cells).
    LegacyBridge,
    /// A TSF-native application that sets `TF_SS_TRANSITORY` on its own text
    /// store (Chromium/Chrome/Edge, Electron/VS Code, Windows Terminal).
    TransitoryNative,
}

/// Classify a TSF context from its `TF_SS_TRANSITORY` status flag, whether its
/// `GUID_COMPARTMENT_TRANSITORYEXTENSION_PARENT` points to a non-transitory
/// parent document, and whether its `ITfDocumentMgr` carries CUAS's emulated
/// flag.
pub fn classify_document(transitory: bool, has_full_parent: bool, cuas_emulated: bool) -> Document {
    if !transitory {
        Document::Native
    } else if has_full_parent {
        Document::TransitoryExtension
    } else if cuas_emulated {
        Document::LegacyBridge
    } else {
        Document::TransitoryNative
    }
}

/// Whether `language` is composed outside the document: in a legacy IMM32
/// bridge `document` under a keyboard listed under Korean, for every language
/// but Korean, whose syllable is the interim character such programs know.
/// See the module docs.
pub fn composes_outside(language: Language, keyboard: u16, document: Document) -> bool {
    document == Document::LegacyBridge
        && primary(keyboard) == LANG_KOREAN
        && !matches!(language, Language::Korean | Language::English)
}

/// The virtual key whose toggle is the kana lock (`VK_KANA`, also `VK_HANGUL`).
pub const VK_KANA: usize = 0x15;

/// Whether the kana lock is on and in the way: `toggle` is the byte of
/// [`VK_KANA`] in the thread's keyboard state (its lowest bit is the toggle),
/// under a keyboard listed under Japanese. See the module docs.
pub fn kana_locked(keyboard: u16, toggle: u8) -> bool {
    primary(keyboard) == LANG_JAPANESE && toggle & 1 != 0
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
    fn transitory_documents_are_separated_into_tsf_and_legacy_cuas_bridge() {
        for (has_full_parent, cuas_emulated) in
            [(false, false), (false, true), (true, false), (true, true)]
        {
            assert_eq!(
                classify_document(false, has_full_parent, cuas_emulated),
                Document::Native
            );
        }
        assert_eq!(
            classify_document(true, true, false),
            Document::TransitoryExtension
        );
        assert_eq!(
            classify_document(true, true, true),
            Document::TransitoryExtension,
            "a full parent takes precedence over CUAS"
        );
        assert_eq!(classify_document(true, false, true), Document::LegacyBridge);
        assert_eq!(
            classify_document(true, false, false),
            Document::TransitoryNative
        );
    }

    #[test]
    fn a_reading_stays_out_of_an_old_programs_document_under_a_korean_keyboard() {
        assert!(composes_outside(
            Language::Japanese,
            KOREAN_KEYBOARD,
            Document::LegacyBridge
        ));
        assert!(composes_outside(
            Language::ChineseSimplified,
            KOREAN_KEYBOARD,
            Document::LegacyBridge
        ));
        // Korean is the interim character; English composes nothing.
        assert!(!composes_outside(
            Language::Korean,
            KOREAN_KEYBOARD,
            Document::LegacyBridge
        ));
        assert!(!composes_outside(
            Language::English,
            KOREAN_KEYBOARD,
            Document::LegacyBridge
        ));
        // TSF-capable programs (including those with TF_SS_TRANSITORY) and
        // the Japanese keyboard keep the composition in the document.
        for document in [
            Document::Native,
            Document::TransitoryExtension,
            Document::TransitoryNative,
        ] {
            assert!(
                !composes_outside(Language::Japanese, KOREAN_KEYBOARD, document),
                "{document:?} composes inline"
            );
        }
        assert!(!composes_outside(
            Language::Japanese,
            JAPANESE_KEYBOARD,
            Document::LegacyBridge
        ));
        assert!(!composes_outside(
            Language::Japanese,
            0x0409,
            Document::LegacyBridge
        ));
    }

    #[test]
    fn the_kana_lock_is_in_the_way_under_a_japanese_keyboard_only() {
        assert!(kana_locked(JAPANESE_KEYBOARD, 0x01));
        assert!(kana_locked(JAPANESE_KEYBOARD, 0x81), "toggled and held");
        assert!(!kana_locked(JAPANESE_KEYBOARD, 0x00));
        assert!(
            !kana_locked(JAPANESE_KEYBOARD, 0x80),
            "held down is not toggled"
        );
        // Under Korean the same toggle is Windows' own Hangul mode.
        assert!(!kana_locked(KOREAN_KEYBOARD, 0x01));
        assert!(!kana_locked(0x0409, 0x01));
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
