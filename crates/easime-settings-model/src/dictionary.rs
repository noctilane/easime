//! Whether the Japanese and the Chinese dictionaries are there, for the General
//! page of the settings apps.
//!
//! Without a dictionary Japanese conversion offers only kana and Chinese pinyin
//! stays letters, and otherwise only the log says so. The page needs the state
//! (found, missing, unreadable) and where to look, not the file layout, so that
//! is all this returns.

pub use engine_chinese::Script;
use ime_core::Language;
use std::path::PathBuf;

/// What was found in the dictionary folders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DictionaryState {
    /// This many dictionary files are usable.
    Found(usize),
    /// Nothing there: the folders that were looked in.
    Missing(Vec<PathBuf>),
    /// Files exist but some could not be read (how many), with how many could.
    Unreadable { broken: usize, usable: usize },
    /// Files exist and none could be read (how many): only kana, like missing.
    Broken(usize),
}

impl DictionaryState {
    /// The word the page switches on.
    pub fn code(&self) -> &'static str {
        match self {
            DictionaryState::Found(_) => "found",
            DictionaryState::Missing(_) => "missing",
            DictionaryState::Unreadable { .. } => "unreadable",
            DictionaryState::Broken(_) => "broken",
        }
    }

    /// The number or the folders the page puts into its sentence.
    pub fn detail(&self) -> String {
        match self {
            DictionaryState::Found(count) => count.to_string(),
            DictionaryState::Missing(dirs) => dirs
                .iter()
                .map(|dir| dir.display().to_string())
                .collect::<Vec<_>>()
                .join("\n"),
            DictionaryState::Unreadable { broken, .. } => broken.to_string(),
            DictionaryState::Broken(count) => count.to_string(),
        }
    }
}

/// Look for the Japanese dictionary in `dirs` the way the input method does.
pub fn inspect(dirs: &[PathBuf]) -> DictionaryState {
    let report = engine_japanese::load_dictionaries(dirs);
    state(report.loaded.len(), report.failed.len(), dirs)
}

/// The Chinese scripts whose dictionaries matter to someone with these
/// languages switched on; both while there is none.
pub fn scripts_of(languages: &[Language]) -> Vec<Script> {
    let all = [
        (Language::ChineseSimplified, Script::Simplified),
        (Language::ChineseTraditional, Script::Traditional),
    ];
    let on: Vec<Script> = all
        .iter()
        .filter(|(language, _)| languages.contains(language))
        .map(|&(_, script)| script)
        .collect();
    if on.is_empty() {
        all.map(|(_, script)| script).to_vec()
    } else {
        on
    }
}

/// Look for the Chinese dictionaries (one for each script in `scripts`) in
/// `dirs`. One of them missing counts as missing.
pub fn inspect_chinese(scripts: &[Script], dirs: &[PathBuf]) -> DictionaryState {
    let found: Vec<_> = scripts
        .iter()
        .map(|&script| engine_chinese::loader::find(script, dirs, false))
        .collect();
    let usable = found.iter().filter(|f| f.dictionary.is_some()).count();
    let broken = found.iter().map(|f| f.failed.len()).sum();
    if broken == 0 && usable < scripts.len() {
        return DictionaryState::Missing(dirs.to_vec());
    }
    state(usable, broken, dirs)
}

fn state(usable: usize, broken: usize, dirs: &[PathBuf]) -> DictionaryState {
    if broken > 0 && usable == 0 {
        DictionaryState::Broken(broken)
    } else if broken > 0 {
        DictionaryState::Unreadable { broken, usable }
    } else if usable == 0 {
        DictionaryState::Missing(dirs.to_vec())
    } else {
        DictionaryState::Found(usable)
    }
}

/// The state in the folders easime's Linux input method uses (and the default
/// folders of other OSes). The Windows text service looks in its own folders,
/// next to its DLL (`frontend_tsf::install`): the Windows settings app passes
/// those to [`inspect`].
pub fn inspect_installed() -> DictionaryState {
    inspect(&engine_japanese::loader::default_dictionary_dirs())
}

/// [`inspect_chinese`] in the same folders.
pub fn inspect_installed_chinese(scripts: &[Script]) -> DictionaryState {
    inspect_chinese(scripts, &engine_japanese::loader::default_dictionary_dirs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn folder(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "easime-dictionary-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn no_folder_or_an_empty_one_is_missing() {
        let empty = folder("empty");
        let absent = empty.join("absent");
        let state = inspect(&[absent.clone(), empty.clone()]);
        assert_eq!(state, DictionaryState::Missing(vec![absent, empty.clone()]));
        assert_eq!(state.code(), "missing");
        assert_eq!(state.detail().lines().count(), 2, "one line per folder");
        let _ = fs::remove_dir_all(empty);
    }

    #[test]
    fn both_chinese_dictionaries_have_to_be_there() {
        use engine_chinese::dictionary::{Word, encode};
        let dir = folder("chinese");
        let dirs = std::slice::from_ref(&dir);
        let both = [Script::Simplified, Script::Traditional];
        let word = Word {
            reading: "zhong".into(),
            text: "中".into(),
            cost: 1,
        };
        let bytes = encode("", vec![word]).unwrap();
        assert_eq!(inspect_chinese(&both, dirs).code(), "missing");
        fs::write(dir.join(both[0].dictionary_file()), &bytes).unwrap();
        assert_eq!(inspect_chinese(&both, dirs).code(), "missing");
        assert_eq!(inspect_chinese(&both[..1], dirs).code(), "found");
        fs::write(dir.join(both[1].dictionary_file()), b"broken").unwrap();
        assert_eq!(inspect_chinese(&both, dirs).code(), "unreadable");
        assert_eq!(inspect_chinese(&both[1..], dirs).code(), "broken");
        fs::write(dir.join(both[1].dictionary_file()), &bytes).unwrap();
        assert_eq!(inspect_chinese(&both, dirs), DictionaryState::Found(2));
        assert_eq!(inspect(dirs).code(), "missing", "no Japanese one");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn only_the_scripts_in_use_are_looked_for() {
        use Language::{ChineseSimplified, ChineseTraditional, Korean};
        let (simplified, traditional) = (Script::Simplified, Script::Traditional);
        assert_eq!(scripts_of(&[Korean, ChineseTraditional]), [traditional]);
        assert_eq!(scripts_of(&[ChineseSimplified]), [simplified]);
        let both = [simplified, traditional];
        assert_eq!(scripts_of(&[ChineseTraditional, ChineseSimplified]), both);
        assert_eq!(scripts_of(&[Korean]), both);
    }

    #[test]
    fn a_text_dictionary_is_found() {
        let dir = folder("found");
        fs::write(dir.join("words.tsv"), "にほん\t日本\n").unwrap();
        let state = inspect(std::slice::from_ref(&dir));
        assert_eq!(state, DictionaryState::Found(1));
        assert_eq!((state.code(), state.detail().as_str()), ("found", "1"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn only_broken_files_mean_no_dictionary_at_all() {
        let dir = folder("all-broken");
        fs::write(dir.join("bad.bin"), b"not a dictionary").unwrap();
        let state = inspect(std::slice::from_ref(&dir));
        assert_eq!(state, DictionaryState::Broken(1));
        assert_eq!((state.code(), state.detail().as_str()), ("broken", "1"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_broken_binary_dictionary_is_reported_not_hidden() {
        let dir = folder("broken");
        fs::write(dir.join("bad.bin"), b"not a dictionary").unwrap();
        fs::write(dir.join("good.tsv"), "にほん\t日本\n").unwrap();
        let state = inspect(std::slice::from_ref(&dir));
        assert_eq!(
            state,
            DictionaryState::Unreadable {
                broken: 1,
                usable: 1
            }
        );
        assert_eq!(state.code(), "unreadable");
        let _ = fs::remove_dir_all(dir);
    }
}
