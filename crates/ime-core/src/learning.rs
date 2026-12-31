//! Local, single-entry-per-reading candidate learning, shared by the engines
//! that convert (Japanese, Chinese).
//!
//! Stores only the most recently chosen candidate for each reading in a plain
//! UTF-8 TSV file (`reading<TAB>candidate`). On the next conversion for that
//! reading, the remembered candidate comes first. Nothing is ever uploaded or
//! shared outside the user's machine.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::ops::Bound;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Remembers the last chosen candidate for each reading.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LearningHistory {
    entries: BTreeMap<String, String>,
}

impl LearningHistory {
    pub fn new() -> Self {
        Self::default()
    }

    /// Parse TSV lines (`reading<TAB>candidate`). Malformed lines are ignored.
    pub fn parse(text: &str) -> Self {
        let mut entries = BTreeMap::new();
        for line in text.lines() {
            let line = line.trim_end_matches('\r');
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((reading, candidate)) = line.split_once('\t') else {
                continue;
            };
            if is_valid_field(reading) && is_valid_field(candidate) {
                entries.insert(reading.to_owned(), candidate.to_owned());
            }
        }
        Self { entries }
    }

    /// Serialize entries sorted by reading for deterministic output.
    pub fn format(&self) -> String {
        let mut out = String::new();
        for (reading, candidate) in &self.entries {
            out.push_str(reading);
            out.push('\t');
            out.push_str(candidate);
            out.push('\n');
        }
        out
    }

    /// Load history from `path`. Missing or unreadable files yield empty history.
    pub fn load_from(path: &Path) -> Self {
        fs::read_to_string(path)
            .map(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    /// Write history atomically to `path` (via a sibling `.tmp` file).
    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        fs::write(&tmp, self.format())?;
        fs::rename(&tmp, path)
    }

    /// The last chosen candidate for `reading`, if any.
    pub fn preferred(&self, reading: &str) -> Option<&str> {
        self.entries.get(reading).map(String::as_str)
    }

    /// Record `candidate` as the most recently chosen form for `reading`.
    /// Returns `true` if the stored choice changed.
    pub fn record(&mut self, reading: &str, candidate: &str) -> bool {
        if !is_valid_field(reading) || !is_valid_field(candidate) {
            return false;
        }
        if self.entries.get(reading).map(String::as_str) == Some(candidate) {
            return false;
        }
        self.entries
            .insert(reading.to_owned(), candidate.to_owned());
        true
    }

    /// Forget every learned choice.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The readings that start with `beginning`, each with its remembered
    /// candidate.
    pub fn starting_with<'a>(
        &'a self,
        beginning: &'a str,
    ) -> impl Iterator<Item = (&'a str, &'a str)> {
        self.entries
            .range::<str, _>((Bound::Included(beginning), Bound::Unbounded))
            .take_while(move |(reading, _)| reading.starts_with(beginning))
            .map(|(reading, candidate)| (reading.as_str(), candidate.as_str()))
    }

    /// Move the remembered candidate for `reading` to index 0 when present.
    /// Does not invent candidates that are absent from `candidates`.
    pub fn promote(&self, reading: &str, candidates: &mut Vec<String>) {
        let Some(preferred) = self.preferred(reading) else {
            return;
        };
        if let Some(index) = candidates.iter().position(|item| item == preferred)
            && index > 0
        {
            let chosen = candidates.remove(index);
            candidates.insert(0, chosen);
        }
    }
}

/// A [`LearningHistory`] and the file it lives in. Several processes can use
/// the same file (the Windows text service runs inside every application, and
/// the settings app deletes it), so it is read again when it has changed.
#[derive(Debug)]
pub struct LearningStore {
    enabled: bool,
    /// `None` keeps what is learned in memory (tests).
    path: Option<PathBuf>,
    history: LearningHistory,
    /// The file as last read or written.
    stamp: Option<(SystemTime, u64)>,
}

impl Default for LearningStore {
    fn default() -> Self {
        Self::new(true, None)
    }
}

impl LearningStore {
    pub fn new(enabled: bool, path: Option<PathBuf>) -> Self {
        let mut store = Self {
            enabled,
            path,
            history: LearningHistory::new(),
            stamp: None,
        };
        store.sync();
        store
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// What has been learned, or `None` while learning is off. Reads the file
    /// again if another process changed or deleted it.
    pub fn history(&mut self) -> Option<&LearningHistory> {
        if !self.enabled {
            return None;
        }
        self.sync();
        Some(&self.history)
    }

    /// Remember `candidate` as the choice for `reading`, unless learning is off.
    pub fn record(&mut self, reading: &str, candidate: &str) {
        if !self.enabled {
            return;
        }
        self.sync();
        if self.history.record(reading, candidate)
            && let Some(path) = &self.path
            && self.history.save_to(path).is_ok()
        {
            self.stamp = stamp_of(path).flatten();
        }
    }

    fn sync(&mut self) {
        let Some(path) = &self.path else {
            return;
        };
        let Some(stamp) = stamp_of(path) else {
            // Deleted (for example via "Clear history" in Settings) or absent.
            self.history.clear();
            self.stamp = None;
            return;
        };
        if stamp.is_none() || stamp != self.stamp {
            self.history = LearningHistory::load_from(path);
            self.stamp = stamp;
        }
    }
}

/// When the file was changed and its size; `None` if there is no file,
/// `Some(None)` if the system does not say when.
fn stamp_of(path: &Path) -> Option<Option<(SystemTime, u64)>> {
    let meta = fs::metadata(path).ok()?;
    Some(meta.modified().ok().map(|modified| (modified, meta.len())))
}

fn is_valid_field(value: &str) -> bool {
    !value.is_empty() && !value.chars().any(|c| matches!(c, '\t' | '\n' | '\r'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_format_and_promote_round_trip() {
        let mut history =
            LearningHistory::parse("# comment\nbad line\nにほん\t二本\n\t空\nはし\t橋\r\n");
        assert_eq!(history.len(), 2);
        assert_eq!(history.preferred("にほん"), Some("二本"));
        assert_eq!(history.preferred("はし"), Some("橋"));
        let found: Vec<_> = history.starting_with("は").collect();
        assert_eq!(found, [("はし", "橋")]);

        let mut candidates = vec!["日本".into(), "二本".into(), "にほん".into()];
        history.promote("にほん", &mut candidates);
        assert_eq!(candidates, ["二本", "日本", "にほん"]);

        // An unknown remembered candidate does not get injected.
        history.record("にほん", "無い");
        let mut unchanged = vec!["日本".into(), "二本".into()];
        history.promote("にほん", &mut unchanged);
        assert_eq!(unchanged, ["日本", "二本"]);

        let reparsed = LearningHistory::parse(&history.format());
        assert_eq!(reparsed, history);
        assert!(!history.record("bad\tkey", "x"));
        history.clear();
        assert!(history.is_empty());
    }

    #[test]
    fn save_and_load_atomically_in_temp_dir() {
        let dir = std::env::temp_dir().join(format!("easime-learning-test-{}", std::process::id()));
        let path = dir.join("japanese-learning.tsv");
        let mut history = LearningHistory::new();
        assert!(history.record("はし", "箸"));
        assert!(!history.record("はし", "箸"));
        history.save_to(&path).unwrap();
        assert_eq!(LearningHistory::load_from(&path), history);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_store_follows_its_file_and_learns_nothing_while_off() {
        let dir =
            std::env::temp_dir().join(format!("easime-learning-store-{}", std::process::id()));
        let path = dir.join("learning.tsv");
        let mut one = LearningStore::new(true, Some(path.clone()));
        let mut other = LearningStore::new(true, Some(path.clone()));
        one.record("ni'hao", "你好");
        assert_eq!(other.history().unwrap().preferred("ni'hao"), Some("你好"));
        fs::remove_file(&path).unwrap();
        assert!(one.history().unwrap().is_empty(), "deleted in the settings");
        one.set_enabled(false);
        one.record("ni'hao", "你好");
        assert!(one.history().is_none());
        assert!(!path.exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
