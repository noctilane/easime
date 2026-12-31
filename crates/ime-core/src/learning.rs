//! Local, single-entry-per-reading candidate learning, shared by the engines
//! that convert (Japanese, Chinese).
//!
//! Stores only the most recently chosen candidate for each reading in a plain
//! UTF-8 TSV file (`reading<TAB>candidate`), the oldest choice first. On the
//! next conversion for that reading, the remembered candidate comes first.
//! Nothing is ever uploaded or shared outside the user's machine.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::ops::Bound;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::SystemTime;

/// How many choices are remembered; the oldest ones make room.
const MOST: usize = 10_000;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    candidate: String,
    when: u64,
}

/// A remembered choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Learned<'a> {
    pub reading: &'a str,
    pub candidate: &'a str,
    /// Counts up with every choice: the larger one is the later one.
    pub when: u64,
}

/// Remembers the last chosen candidate for each reading.
#[derive(Debug, Default, Clone)]
pub struct LearningHistory {
    entries: BTreeMap<String, Entry>,
    /// The `when` of the last choice.
    now: u64,
}

impl LearningHistory {
    pub fn new() -> Self {
        Self::default()
    }

    /// Parse TSV lines (`reading<TAB>candidate`). Malformed lines are ignored.
    pub fn parse(text: &str) -> Self {
        let mut history = Self::new();
        for line in text.lines() {
            let line = line.trim_end_matches('\r');
            if line.starts_with('#') {
                continue;
            }
            if let Some((reading, candidate)) = line.split_once('\t') {
                history.record(reading, candidate);
            }
        }
        history
    }

    fn oldest_first(&self) -> Vec<Learned<'_>> {
        let mut all: Vec<Learned> = self.entries.iter().map(learned).collect();
        all.sort_unstable_by_key(|entry| entry.when);
        all
    }

    /// The lines of the file, the oldest choice first.
    pub fn format(&self) -> String {
        let mut out = String::new();
        for entry in self.oldest_first() {
            out.push_str(entry.reading);
            out.push('\t');
            out.push_str(entry.candidate);
            out.push('\n');
        }
        out
    }

    /// Load history from `path`. A damaged line is left out, a file that
    /// cannot be read is an error: it may well be there with everything in it.
    pub fn load_from(path: &Path) -> io::Result<Self> {
        let bytes = fs::read(path)?;
        let lines = bytes.split(|&byte| byte == b'\n');
        let readable: Vec<&str> = lines.filter_map(|l| std::str::from_utf8(l).ok()).collect();
        Ok(Self::parse(&readable.join("\n")))
    }

    /// Write history to `path` in one step: the file is the old one or the
    /// new one, never a part. Each writer has a temporary file of its own.
    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        static WRITES: AtomicU32 = AtomicU32::new(0);
        if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
            fs::create_dir_all(dir)?;
        }
        let mut tmp = path.as_os_str().to_owned();
        let write = WRITES.fetch_add(1, Ordering::Relaxed);
        tmp.push(format!(".{}.{write}.tmp", std::process::id()));
        let tmp = PathBuf::from(tmp);
        let written = fs::write(&tmp, self.format()).and_then(|()| fs::rename(&tmp, path));
        if written.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        written
    }

    /// The last chosen candidate for `reading`, if any.
    pub fn preferred(&self, reading: &str) -> Option<&str> {
        self.entries
            .get(reading)
            .map(|entry| entry.candidate.as_str())
    }

    /// Record `candidate` as the most recently chosen form for `reading`.
    /// Returns `true` if that changed anything.
    pub fn record(&mut self, reading: &str, candidate: &str) -> bool {
        if !is_valid_field(reading) || !is_valid_field(candidate) {
            return false;
        }
        if let Some(entry) = self.entries.get_mut(reading) {
            if entry.candidate == candidate && entry.when == self.now {
                return false;
            }
            self.now += 1;
            entry.when = self.now;
            candidate.clone_into(&mut entry.candidate);
            return true;
        }
        self.now += 1;
        let entry = Entry {
            candidate: candidate.to_owned(),
            when: self.now,
        };
        self.entries.insert(reading.to_owned(), entry);
        // Some at once, so that not every further choice has to look for the
        // oldest one.
        if self.entries.len() > MOST {
            let all = self.oldest_first();
            let first_kept = all[all.len() - MOST * 9 / 10].when;
            self.entries.retain(|_, entry| entry.when >= first_kept);
        }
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

    /// The choices whose readings start with `beginning`.
    pub fn starting_with<'a>(&'a self, beginning: &'a str) -> impl Iterator<Item = Learned<'a>> {
        self.entries
            .range::<str, _>((Bound::Included(beginning), Bound::Unbounded))
            .take_while(move |(reading, _)| reading.starts_with(beginning))
            .map(learned)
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

fn learned<'a>((reading, entry): (&'a String, &'a Entry)) -> Learned<'a> {
    Learned {
        reading,
        candidate: &entry.candidate,
        when: entry.when,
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
    stamp: Option<Stamp>,
}

/// When the file was changed (where the system says so) and its size.
type Stamp = (Option<SystemTime>, u64);

impl Default for LearningStore {
    fn default() -> Self {
        Self::new(true, None)
    }
}

impl LearningStore {
    pub fn new(enabled: bool, path: Option<PathBuf>) -> Self {
        // The file is read when it is first needed.
        Self {
            enabled,
            path,
            history: LearningHistory::new(),
            stamp: None,
        }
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
        let _ = self.sync();
        Some(&self.history)
    }

    /// What [`LearningStore::history`] last said, without looking at the file.
    pub fn remembered(&self) -> Option<&LearningHistory> {
        self.enabled.then_some(&self.history)
    }

    /// Remember `candidate` as the choice for `reading`, unless learning is
    /// off. While the file cannot be read (another program has it open for
    /// itself) it is left alone: what it holds is worth more than one choice.
    pub fn record(&mut self, reading: &str, candidate: &str) {
        if !self.enabled {
            return;
        }
        let readable = self.sync().is_ok();
        if self.history.record(reading, candidate)
            && readable
            && let Some(path) = &self.path
            && self.history.save_to(path).is_ok()
        {
            self.stamp = stamp_of(path).ok();
        }
    }

    fn sync(&mut self) -> io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let stamp = match stamp_of(path) {
            Ok(stamp) => stamp,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                // Deleted (for example via "Clear history" in Settings) or absent.
                self.history.clear();
                self.stamp = None;
                return Ok(());
            }
            Err(error) => return Err(error),
        };
        if self.stamp != Some(stamp) {
            self.history = LearningHistory::load_from(path)?;
            self.stamp = Some(stamp);
        }
        Ok(())
    }
}

fn stamp_of(path: &Path) -> io::Result<Stamp> {
    let meta = fs::metadata(path)?;
    Ok((meta.modified().ok(), meta.len()))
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
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].reading, found[0].candidate), ("はし", "橋"));

        let mut candidates = vec!["日本".into(), "二本".into(), "にほん".into()];
        history.promote("にほん", &mut candidates);
        assert_eq!(candidates, ["二本", "日本", "にほん"]);

        // An unknown remembered candidate does not get injected.
        history.record("にほん", "無い");
        let mut unchanged = vec!["日本".into(), "二本".into()];
        history.promote("にほん", &mut unchanged);
        assert_eq!(unchanged, ["日本", "二本"]);

        let reparsed = LearningHistory::parse(&history.format());
        assert_eq!(reparsed.format(), history.format());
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
        let loaded = LearningHistory::load_from(&path).unwrap();
        assert_eq!(loaded.format(), history.format());
        assert_eq!(
            fs::read_dir(&dir).unwrap().count(),
            1,
            "nothing is left over"
        );
        // A line that is no text does not take the others with it.
        fs::write(&path, b"a\t1\nb\t\xff\nc\t3\n").unwrap();
        let loaded = LearningHistory::load_from(&path).unwrap();
        assert_eq!(loaded.format(), "a\t1\nc\t3\n");
        assert!(LearningHistory::load_from(&dir.join("none.tsv")).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_file_keeps_the_order_of_the_choices() {
        let mut history = LearningHistory::parse("b\t1\na\t2\n");
        assert!(history.record("b", "1"), "chosen again");
        assert!(!history.record("b", "1"), "it is the latest already");
        assert_eq!(history.format(), "a\t2\nb\t1\n");
    }

    #[test]
    fn the_oldest_choices_make_room() {
        let mut history = LearningHistory::new();
        for n in 0..=MOST {
            history.record(&format!("r{n}"), "x");
        }
        assert_eq!(history.len(), MOST * 9 / 10);
        assert_eq!(history.preferred("r0"), None);
        assert_eq!(history.preferred(&format!("r{MOST}")), Some("x"));
    }

    #[test]
    fn a_file_that_cannot_be_read_is_not_overwritten() {
        let dir = std::env::temp_dir().join(format!("easime-learning-io-{}", std::process::id()));
        // A folder in its place: there, but no file to read.
        let path = dir.join("learning.tsv");
        fs::create_dir_all(&path).unwrap();
        let mut store = LearningStore::new(true, Some(path.clone()));
        store.record("ni", "你");
        assert_eq!(store.history().unwrap().preferred("ni"), Some("你"));
        assert!(path.is_dir());
        assert_eq!(
            fs::read_dir(&dir).unwrap().count(),
            1,
            "nothing was written"
        );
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
