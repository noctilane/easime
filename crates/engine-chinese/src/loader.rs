//! Finding the dictionary of a script in the folders dictionaries are in (the
//! same ones as for Japanese; the frontend knows them).

use crate::Script;
use crate::dictionary::FileDictionary;
use std::path::PathBuf;

/// What was found for one script.
#[derive(Debug, Default)]
pub struct Found {
    /// The first usable file, and where it is.
    pub dictionary: Option<(PathBuf, FileDictionary)>,
    /// Files before it that cannot be used, and why.
    pub failed: Vec<(PathBuf, String)>,
}

/// Open the dictionary of `script` from the first of `dirs` that has a usable
/// one (the user's folder comes first, so a file there replaces the installed
/// one). `mapped`: share its memory with other processes, see
/// [`FileDictionary::map`].
pub fn find(script: Script, dirs: &[PathBuf], mapped: bool) -> Found {
    let mut found = Found::default();
    for dir in dirs {
        let path = dir.join(script.dictionary_file());
        // Something else of that name (a folder, a broken link) is reported.
        if path.symlink_metadata().is_err() {
            continue;
        }
        let opened = if mapped {
            FileDictionary::map(&path)
        } else {
            FileDictionary::open(&path)
        };
        match opened {
            Ok(dictionary) => {
                found.dictionary = Some((path, dictionary));
                break;
            }
            Err(why) => found.failed.push((path, why.to_string())),
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictionary::{Word, encode};

    #[test]
    fn the_first_usable_file_of_the_script_is_used() {
        let base = std::env::temp_dir().join(format!("easime-pinyin-find-{}", std::process::id()));
        let dirs = [base.join("user"), base.join("installed")];
        for dir in &dirs {
            std::fs::create_dir_all(dir).unwrap();
        }
        let name = Script::Simplified.dictionary_file();
        assert!(find(Script::Simplified, &dirs, false).dictionary.is_none());

        let word = Word {
            reading: "zhong".into(),
            text: "中".into(),
            cost: 1,
        };
        std::fs::write(dirs[0].join(name), b"broken").unwrap();
        std::fs::write(dirs[1].join(name), encode("", vec![word]).unwrap()).unwrap();
        let found = find(Script::Simplified, &dirs, true);
        assert_eq!(found.failed.len(), 1);
        assert_eq!(found.dictionary.unwrap().0, dirs[1].join(name));
        assert!(find(Script::Traditional, &dirs, true).dictionary.is_none());
        assert!(find(Script::Traditional, &dirs, true).failed.is_empty());
        std::fs::create_dir(dirs[0].join(Script::Traditional.dictionary_file())).unwrap();
        for mapped in [false, true] {
            assert_eq!(find(Script::Traditional, &dirs, mapped).failed.len(), 1);
        }
        std::fs::remove_dir_all(&base).unwrap();
    }
}
