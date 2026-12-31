//! The Chinese engine: pinyin (Mandarin in Latin letters) to simplified or
//! traditional characters. No OS or UI code.
//!
//! - [`syllable`]: cutting the typed letters into syllables,
//! - [`dictionary`]: the words with their pinyin and how common they are,
//! - [`loader`]: finding the installed dictionary,
//! - [`convert`]: the sentence and the words the letters can stand for,
//! - [`punctuation`]: the full-width marks,
//! - [`engine`]: the keys.

pub mod convert;
pub mod dictionary;
pub mod engine;
pub mod loader;
pub mod punctuation;
pub mod syllable;

pub use dictionary::{Dictionary, FileDictionary, MemoryDictionary};
pub use engine::{ChineseEngine, PunctuationStyle};

/// Which characters the engine writes. The words come from the dictionary of
/// that script; the engine itself only differs in some punctuation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Script {
    Simplified,
    Traditional,
}

impl Script {
    /// The name of the dictionary file, next to the Japanese ones. Its
    /// extension keeps the Japanese loader away from it.
    pub fn dictionary_file(self) -> &'static str {
        match self {
            Script::Simplified => "chinese-simplified.pinyin",
            Script::Traditional => "chinese-traditional.pinyin",
        }
    }
}
