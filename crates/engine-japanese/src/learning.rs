//! Local, single-entry-per-reading candidate learning for Japanese conversion.
//!
//! Stores only the most recently chosen candidate for each reading in a plain
//! UTF-8 TSV file (`reading<TAB>candidate`). On the next conversion for that
//! reading, the remembered candidate is promoted to the first slot. Nothing is
//! ever uploaded or shared outside the user's machine.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Remembers the last chosen candidate for each hiragana reading.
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
}
