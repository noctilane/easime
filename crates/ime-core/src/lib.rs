//! OS-independent core types for easime.

pub mod contract;
pub mod engine;
pub mod key;
pub mod language;
pub mod learning;
pub mod os;

pub use engine::{CandidateList, CandidateNotice, EngineOutput, InputEngine, Preedit};
pub use key::{Key, KeyEvent, Modifiers};
pub use language::{Language, LanguageSwitcher, SwitchMode};
pub use learning::{LearningHistory, LearningStore};
pub use os::Os;
