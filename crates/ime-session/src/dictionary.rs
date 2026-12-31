//! The dictionaries, each opened once and shared by every engine that needs it.
//!
//! Settings changes rebuild the engines, but a dictionary (the Japanese one is
//! tens of megabytes, about 0.1 s to open) is only loaded once, when the first
//! engine of its language is needed. Where the files are looked for differs per
//! OS (`engine_japanese::loader::default_dictionary_dirs`); the Chinese ones
//! are in the same folders.

use engine_chinese::Script;
use engine_japanese::Dictionary;
use engine_japanese::loader::Access;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

type Pinyin = Arc<dyn engine_chinese::Dictionary>;

/// Loads the installed dictionaries on first use.
pub struct Dictionaries {
    japanese: Option<Arc<dyn Dictionary>>,
    simplified: Option<Pinyin>,
    traditional: Option<Pinyin>,
}

impl Dictionaries {
    /// Load the installed dictionaries when first needed.
    pub fn installed() -> Self {
        Self {
            japanese: None,
            simplified: None,
            traditional: None,
        }
    }

    /// Use this Japanese dictionary, no Chinese ones, and never look at the
    /// disk (tests).
    pub fn fixed(japanese: Arc<dyn Dictionary>) -> Self {
        let none: Pinyin = Arc::new(engine_chinese::dictionary::EmptyDictionary);
        Self {
            japanese: Some(japanese),
            simplified: Some(none.clone()),
            traditional: Some(none),
        }
    }

    /// The same with this dictionary for `script` (tests).
    pub fn with_chinese(mut self, script: Script, dictionary: Pinyin) -> Self {
        *self.of(script) = Some(dictionary);
        self
    }

    fn of(&mut self, script: Script) -> &mut Option<Pinyin> {
        match script {
            Script::Simplified => &mut self.simplified,
            Script::Traditional => &mut self.traditional,
        }
    }

    /// Open the dictionaries in `dirs` (the user's folder first) only when a
    /// word is first looked up, `access` saying how binary files are opened.
    /// For a frontend whose engines live in processes that may never convert
    /// a word: the Windows text service is loaded into every application, and
    /// most of them never see a conversion. What was found goes to `log` then.
    pub fn on_first_lookup(dirs: Vec<PathBuf>, access: Access, log: fn(&str)) -> Self {
        let pinyin = |script| -> Pinyin {
            Arc::new(PinyinOnFirstLookup {
                script,
                dirs: dirs.clone(),
                access,
                log,
                opened: OnceLock::new(),
            })
        };
        Self {
            simplified: Some(pinyin(Script::Simplified)),
            traditional: Some(pinyin(Script::Traditional)),
            japanese: Some(Arc::new(OnFirstLookup {
                dirs,
                access,
                log,
                opened: OnceLock::new(),
            })),
        }
    }

    /// The Japanese dictionary, loading it now if that has not happened yet. What was
    /// found (or not) goes to `log`.
    pub fn japanese(&mut self, log: &dyn Fn(&str)) -> Arc<dyn Dictionary> {
        self.japanese
            .get_or_insert_with(|| load_installed(log))
            .clone()
    }

    /// The dictionary of a Chinese script, likewise.
    pub fn chinese(&mut self, script: Script, log: &dyn Fn(&str)) -> Pinyin {
        self.of(script)
            .get_or_insert_with(|| {
                let dirs = engine_japanese::loader::default_dictionary_dirs();
                load_chinese(script, &dirs, Access::Read, log)
            })
            .clone()
    }
}

/// See [`Dictionaries::on_first_lookup`].
struct PinyinOnFirstLookup {
    script: Script,
    dirs: Vec<PathBuf>,
    access: Access,
    log: fn(&str),
    opened: OnceLock<Pinyin>,
}

impl PinyinOnFirstLookup {
    fn opened(&self) -> &Pinyin {
        self.opened
            .get_or_init(|| load_chinese(self.script, &self.dirs, self.access, &self.log))
    }
}

impl engine_chinese::Dictionary for PinyinOnFirstLookup {
    fn words(
        &self,
        initials: &str,
        wanted: &dyn Fn(&str) -> bool,
        found: &mut dyn FnMut(&str, &str, u16),
    ) {
        self.opened().words(initials, wanted, found);
    }

    fn is_available(&self) -> bool {
        self.opened().is_available()
    }
}

/// The dictionary of `script` in `dirs`, and a line in the log about it: with
/// none, pinyin stays letters.
fn load_chinese(script: Script, dirs: &[PathBuf], access: Access, log: &dyn Fn(&str)) -> Pinyin {
    let started = Instant::now();
    let found = engine_chinese::loader::find(script, dirs, access == Access::Map);
    for (path, why) in &found.failed {
        log(&format!(
            "chinese dictionary: could not load {}: {why}",
            path.display()
        ));
    }
    match found.dictionary {
        Some((path, dictionary)) => {
            log(&format!(
                "chinese dictionary: loaded {} in {} ms",
                path.display(),
                started.elapsed().as_millis()
            ));
            Arc::new(dictionary)
        }
        None => {
            let searched: Vec<_> = dirs.iter().map(|d| d.display().to_string()).collect();
            log(&format!(
                "chinese dictionary: no usable {} (looked in {}); pinyin stays letters",
                script.dictionary_file(),
                searched.join(", ")
            ));
            Arc::new(engine_chinese::dictionary::EmptyDictionary)
        }
    }
}

/// See [`Dictionaries::on_first_lookup`].
struct OnFirstLookup {
    dirs: Vec<PathBuf>,
    access: Access,
    log: fn(&str),
    opened: OnceLock<Arc<dyn Dictionary>>,
}

impl Dictionary for OnFirstLookup {
    fn lookup(&self, reading: &str) -> Vec<String> {
        self.opened
            .get_or_init(|| load(&self.dirs, self.access, &self.log))
            .lookup(reading)
    }

    fn is_available(&self) -> bool {
        self.opened
            .get_or_init(|| load(&self.dirs, self.access, &self.log))
            .is_available()
    }
}

/// The dictionaries in the user and system directories of this OS, read.
fn load_installed(log: &dyn Fn(&str)) -> Arc<dyn Dictionary> {
    load(
        &engine_japanese::loader::default_dictionary_dirs(),
        Access::Read,
        log,
    )
}

/// Open the dictionaries in `dirs` and say what was found: with no dictionary
/// conversion only offers kana, and the log is where that can be told apart
/// from "the word is not in it".
fn load(dirs: &[PathBuf], access: Access, log: &dyn Fn(&str)) -> Arc<dyn Dictionary> {
    let started = Instant::now();
    let report = engine_japanese::load_dictionaries_with(dirs, access);
    for (path, why) in &report.failed {
        log(&format!(
            "japanese dictionary: could not load {}: {why}",
            path.display()
        ));
    }
    if report.skipped_lines > 0 {
        log(&format!(
            "japanese dictionary: skipped {} malformed lines in text files",
            report.skipped_lines
        ));
    }
    if report.loaded.is_empty() {
        let searched: Vec<_> = dirs.iter().map(|d| d.display().to_string()).collect();
        log(&format!(
            "japanese dictionary: none loaded (looked in {}); conversion offers only kana",
            searched.join(", ")
        ));
    } else {
        let files: Vec<_> = report
            .loaded
            .iter()
            .map(|p| p.display().to_string())
            .collect();
        log(&format!(
            "japanese dictionary: loaded {} in {} ms",
            files.join(", "),
            started.elapsed().as_millis()
        ));
    }
    Arc::new(report.dictionary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_japanese::dictionary::MemoryDictionary;
    use std::cell::RefCell;

    #[test]
    fn a_fixed_dictionary_is_used_without_touching_the_disk() {
        let fixed: Arc<dyn Dictionary> = Arc::new(MemoryDictionary::parse("にほん\t日本\n").0);
        let mut dictionary = Dictionaries::fixed(fixed);
        let messages = RefCell::new(Vec::new());
        let log = |m: &str| messages.borrow_mut().push(m.to_owned());
        assert_eq!(dictionary.japanese(&log).lookup("にほん"), ["日本"]);
        assert!(
            messages.borrow().is_empty(),
            "nothing was loaded, so nothing is logged"
        );
    }

    static OPENED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

    fn remember(message: &str) {
        OPENED.lock().unwrap().push(message.to_owned());
    }

    #[test]
    fn a_dictionary_opened_on_first_lookup_reads_nothing_before() {
        let dir = std::env::temp_dir().join(format!(
            "easime-session-first-lookup-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let mut dictionary =
            Dictionaries::on_first_lookup(vec![dir.clone()], Access::Map, remember);
        let quiet = |_: &str| {};
        let shared = dictionary.japanese(&quiet);
        assert!(OPENED.lock().unwrap().is_empty(), "nothing opened yet");

        // The file appears only now, after the engine got its dictionary: it is
        // found, because nothing was read until the first word.
        std::fs::write(dir.join("words.tsv"), "にほん\t日本\n").unwrap();
        assert_eq!(shared.lookup("にほん"), ["日本"]);
        assert!(shared.lookup("ない").is_empty());
        let opened = OPENED.lock().unwrap().clone();
        assert_eq!(opened.len(), 1, "{opened:?}");
        assert!(
            opened[0].starts_with("japanese dictionary: loaded"),
            "{opened:?}"
        );
        // Once, for every engine that shares it.
        assert!(Arc::ptr_eq(&shared, &dictionary.japanese(&quiet)));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    static OPENED_CHINESE: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

    #[test]
    fn chinese_dictionaries_are_opened_on_the_first_lookup_too() {
        use engine_chinese::dictionary::{Word, encode};
        let dir =
            std::env::temp_dir().join(format!("easime-session-chinese-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut dictionaries = Dictionaries::on_first_lookup(vec![dir.clone()], Access::Map, |m| {
            OPENED_CHINESE.lock().unwrap().push(m.to_owned())
        });
        let simplified = dictionaries.chinese(Script::Simplified, &|_| {});
        let traditional = dictionaries.chinese(Script::Traditional, &|_| {});
        assert!(OPENED_CHINESE.lock().unwrap().is_empty());

        let word = Word {
            reading: "zhong".into(),
            text: "中".into(),
            cost: 1,
        };
        let file = dir.join(Script::Simplified.dictionary_file());
        std::fs::write(&file, encode("", vec![word]).unwrap()).unwrap();
        assert!(simplified.is_available());
        let mut words = Vec::new();
        simplified.words("z", &|_| true, &mut |_, text, _| {
            words.push(text.to_owned())
        });
        assert_eq!(words, ["中"]);
        assert!(!traditional.is_available(), "its own file");
        assert_eq!(OPENED_CHINESE.lock().unwrap().len(), 2, "one line each");
        drop((simplified, traditional, dictionaries));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_installed_dictionary_is_loaded_once_and_reported() {
        let mut dictionary = Dictionaries::installed();
        let messages = RefCell::new(Vec::new());
        let log = |m: &str| messages.borrow_mut().push(m.to_owned());
        let first = dictionary.japanese(&log);
        let reported = messages.borrow().len();
        assert!(
            reported >= 1,
            "what was found, or that nothing was, is logged"
        );
        assert!(
            messages
                .borrow()
                .iter()
                .all(|m| m.starts_with("japanese dictionary:")),
            "{:?}",
            messages.borrow()
        );
        let second = dictionary.japanese(&log);
        assert!(Arc::ptr_eq(&first, &second));
        assert_eq!(
            messages.borrow().len(),
            reported,
            "the second call loads nothing"
        );
    }
}
