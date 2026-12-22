//! Cross-process input mode sharing for Windows.
//!
//! Because Windows loads the TSF DLL into every application process, each
//! process owns its own [`ime_session::Session`]. This module packs the active
//! language, the last non-English language (for [`ime_core::SwitchMode::ToggleLast`]),
//! and a monotonic sequence number into a single `u64` stored in a
//! session-local named memory mapping (`Local\easime-input-mode-v1`).
//!
//! The packing logic is portable so every OS's CI tests it; the Windows file
//! mapping wrapper lives under `#[cfg(windows)]` and falls back silently to
//! process-local mode if an AppContainer denies access.

use ime_core::Language;

const VERSION: u64 = 1;
const SEQ_BITS: u32 = 40;
const SEQ_MASK: u64 = (1u64 << SEQ_BITS) - 1;

/// Snapshot of the shared input mode across applications in one session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SharedMode {
    /// Non-zero sequence number incremented on each explicit switch.
    pub seq: u64,
    /// Active input language.
    pub language: Language,
    /// Last non-English language (for returning from English on a plain toggle).
    pub last: Option<Language>,
}

fn language_to_tag(language: Language) -> u64 {
    match language {
        Language::English => 0,
        Language::Korean => 1,
        Language::Japanese => 2,
        Language::ChineseSimplified => 3,
        Language::ChineseTraditional => 4,
    }
}

fn language_from_tag(tag: u64) -> Option<Language> {
    Some(match tag {
        0 => Language::English,
        1 => Language::Korean,
        2 => Language::Japanese,
        3 => Language::ChineseSimplified,
        4 => Language::ChineseTraditional,
        _ => return None,
    })
}

/// Pack a [`SharedMode`] into a single 64-bit word for atomic exchange.
pub fn encode(mode: SharedMode) -> u64 {
    let last_tag = mode
        .last
        .filter(|&lang| lang != Language::English)
        .map_or(0, language_to_tag);
    VERSION
        | (language_to_tag(mode.language) << 8)
        | (last_tag << 16)
        | ((mode.seq & SEQ_MASK) << 24)
}

/// Unpack a 64-bit word written by [`encode`], or `None` when uninitialized or
/// malformed.
pub fn decode(raw: u64) -> Option<SharedMode> {
    if raw == 0 || (raw & 0xFF) != VERSION {
        return None;
    }
    let language = language_from_tag((raw >> 8) & 0xFF)?;
    let last_tag = (raw >> 16) & 0xFF;
    let last = if last_tag == 0 {
        None
    } else {
        Some(language_from_tag(last_tag)?)
    };
    let seq = raw >> 24;
    if seq == 0 {
        return None;
    }
    Some(SharedMode {
        seq,
        language,
        last,
    })
}

/// Compute the next non-zero sequence number following `current_raw`.
pub fn next_seq(current_raw: u64) -> u64 {
    let prev = decode(current_raw).map_or(0, |mode| mode.seq);
    let next = prev.wrapping_add(1) & SEQ_MASK;
    if next == 0 { 1 } else { next }
}

/// Whether `remote` represents a newer explicit switch than `last_seen_seq`.
pub fn should_apply(last_seen_seq: u64, remote: SharedMode) -> bool {
    remote.seq != 0 && remote.seq != last_seen_seq
}

/// Default Windows session-local mapping name.
pub const DEFAULT_MAPPING_NAME: &str = r"Local\easime-input-mode-v1";

#[cfg(windows)]
mod platform {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows::Win32::System::Memory::{
        CreateFileMappingW, FILE_MAP_READ, FILE_MAP_WRITE, MEMORY_MAPPED_VIEW_ADDRESS,
        MapViewOfFile, PAGE_READWRITE, UnmapViewOfFile,
    };
    use windows::core::{Error, PCWSTR};

    /// Handle to the session-local 8-byte pagefile-backed mapping.
    pub struct SharedMemory {
        handle: HANDLE,
        view: MEMORY_MAPPED_VIEW_ADDRESS,
    }

    impl SharedMemory {
        /// Open or create the mapping named `name` (or [`DEFAULT_MAPPING_NAME`]).
        pub fn open(name: &str) -> Result<Self, Error> {
            let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
            // SAFETY: `wide` is null-terminated and lives for the call; `None`
            // security attributes restrict access to the current user session.
            let handle = unsafe {
                CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    None,
                    PAGE_READWRITE,
                    0,
                    std::mem::size_of::<u64>() as u32,
                    PCWSTR(wide.as_ptr()),
                )
            }?;
            if handle.is_invalid() {
                return Err(Error::from_thread());
            }
            // SAFETY: `handle` is a valid mapping of at least 8 bytes.
            let view = unsafe {
                MapViewOfFile(
                    handle,
                    FILE_MAP_READ | FILE_MAP_WRITE,
                    0,
                    0,
                    std::mem::size_of::<u64>(),
                )
            };
            if view.Value.is_null() {
                let err = Error::from_thread();
                // SAFETY: `handle` is valid and owned by us.
                unsafe {
                    let _ = CloseHandle(handle);
                }
                return Err(err);
            }
            Ok(Self { handle, view })
        }

        /// Open the configured mapping (`EASIME_SHARED_MODE_NAME` override for
        /// tests, otherwise [`DEFAULT_MAPPING_NAME`]).
        pub fn open_default() -> Result<Self, Error> {
            let name = std::env::var("EASIME_SHARED_MODE_NAME")
                .ok()
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| DEFAULT_MAPPING_NAME.to_owned());
            Self::open(&name)
        }

        fn slot(&self) -> &AtomicU64 {
            // SAFETY: `MapViewOfFile` returns a page-aligned (thus >= 8-byte
            // aligned) mapping of at least 8 bytes that stays valid until Drop.
            unsafe { &*(self.view.Value as *const AtomicU64) }
        }

        /// Read the currently published mode, if any.
        pub fn read(&self) -> Option<SharedMode> {
            decode(self.slot().load(Ordering::Acquire))
        }

        /// Atomically publish an explicit language switch and return its seq.
        pub fn publish(&self, language: Language, last: Option<Language>) -> u64 {
            let slot = self.slot();
            let mut current = slot.load(Ordering::Acquire);
            for _ in 0..64 {
                let seq = next_seq(current);
                let next = encode(SharedMode {
                    seq,
                    language,
                    last,
                });
                match slot.compare_exchange_weak(current, next, Ordering::AcqRel, Ordering::Acquire)
                {
                    Ok(_) => return seq,
                    Err(observed) => current = observed,
                }
            }
            let seq = next_seq(current);
            slot.store(
                encode(SharedMode {
                    seq,
                    language,
                    last,
                }),
                Ordering::Release,
            );
            seq
        }
    }

    impl Drop for SharedMemory {
        fn drop(&mut self) {
            // SAFETY: both view and handle were obtained in `open` and are
            // released exactly once here.
            unsafe {
                let _ = UnmapViewOfFile(self.view);
                let _ = CloseHandle(self.handle);
            }
        }
    }
}

#[cfg(windows)]
pub use platform::SharedMemory;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_and_decodes_all_languages_and_last_mode() {
        for language in [
            Language::English,
            Language::Korean,
            Language::Japanese,
            Language::ChineseSimplified,
            Language::ChineseTraditional,
        ] {
            for last in [
                None,
                Some(Language::Korean),
                Some(Language::Japanese),
                Some(Language::ChineseSimplified),
                Some(Language::ChineseTraditional),
            ] {
                let mode = SharedMode {
                    seq: 42,
                    language,
                    last,
                };
                assert_eq!(decode(encode(mode)), Some(mode));
            }
        }
    }

    #[test]
    fn rejects_empty_wrong_version_zero_seq_and_unknown_tags() {
        assert_eq!(decode(0), None);
        assert_eq!(decode(2 | (1 << 8) | (1 << 24)), None);
        assert_eq!(decode(VERSION | (1 << 8)), None); // seq == 0
        assert_eq!(decode(VERSION | (99 << 8) | (1 << 24)), None);
        assert_eq!(decode(VERSION | (1 << 8) | (99 << 16) | (1 << 24)), None);
        // English as `last` normalizes to None.
        let normalized = encode(SharedMode {
            seq: 1,
            language: Language::English,
            last: Some(Language::English),
        });
        assert_eq!(decode(normalized).unwrap().last, None);
    }

    #[test]
    fn seq_advances_without_hitting_zero_and_should_apply_tracks_updates() {
        assert_eq!(next_seq(0), 1);
        let max_raw = encode(SharedMode {
            seq: SEQ_MASK,
            language: Language::Korean,
            last: Some(Language::Korean),
        });
        assert_eq!(next_seq(max_raw), 1);

        let remote = SharedMode {
            seq: 3,
            language: Language::Japanese,
            last: Some(Language::Japanese),
        };
        assert!(should_apply(0, remote));
        assert!(should_apply(2, remote));
        assert!(!should_apply(3, remote));
        assert!(!should_apply(
            0,
            SharedMode {
                seq: 0,
                language: Language::Japanese,
                last: None
            }
        ));
    }
}
