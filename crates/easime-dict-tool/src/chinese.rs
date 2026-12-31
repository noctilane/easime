//! Makes the two pinyin dictionaries from the word list of the Android Open
//! Source Project's pinyin input method, and for traditional Chinese the
//! simplified to traditional tables of OpenCC.
//!
//! The word list is UTF-16 text, `word frequency flag syllable syllable...`.
//! Words are written in simplified characters (flag 0); single characters
//! outside the simplified standard are marked 1: traditional forms and rare
//! characters (names).

use engine_chinese::dictionary::Word;
use engine_chinese::syllable::is_syllable;
use std::collections::{HashMap, HashSet};

/// Attribution text embedded in the dictionaries. The full notices are in
/// `THIRD_PARTY_LICENSES.md`, shipped with the packages.
pub fn notice(traditional: bool) -> String {
    let mut text = "easime pinyin dictionary converted from the word list of the Android Open \
                    Source Project's PinyinIME (Copyright (c) 2009, The Android Open Source \
                    Project; Apache License 2.0)."
        .to_owned();
    if traditional {
        text.push_str(
            " Traditional characters by the tables of OpenCC \
             (https://github.com/BYVoid/OpenCC; Apache License 2.0).",
        );
    }
    text.push_str(" Changed by easime. Full notices: THIRD_PARTY_LICENSES.md.");
    text
}

/// One line of the word list.
#[derive(Debug, Clone, PartialEq)]
struct Line<'a> {
    word: &'a str,
    frequency: f64,
    /// Outside the simplified standard.
    outside: bool,
    /// Syllables joined with `'`.
    reading: String,
}

fn parse(line: &str) -> Option<Line<'_>> {
    let mut fields = line.split_whitespace();
    let word = fields.next()?;
    let frequency: f64 = fields.next()?.parse().ok()?;
    let outside = match fields.next()? {
        "0" => false,
        "1" => true,
        _ => return None,
    };
    let syllables: Vec<&str> = fields
        .map(|syllable| match syllable {
            // An interjection written with a nasal alone (嗯): typed `en`.
            "ng" => "en",
            other => other,
        })
        .collect();
    let usable = frequency > 0.0
        && syllables.len() == word.chars().count()
        && syllables.iter().all(|syllable| is_syllable(syllable));
    usable.then(|| Line {
        word,
        frequency,
        outside,
        reading: syllables.join("'"),
    })
}

/// UTF-16 with a byte order mark, as the word list is, or UTF-8.
pub fn decode(bytes: &[u8]) -> Result<String, String> {
    let units = |from: fn([u8; 2]) -> u16| -> Vec<u16> {
        bytes[2..]
            .as_chunks()
            .0
            .iter()
            .map(|pair| from(*pair))
            .collect()
    };
    match bytes {
        [0xff, 0xfe, ..] => String::from_utf16(&units(u16::from_le_bytes)),
        [0xfe, 0xff, ..] => String::from_utf16(&units(u16::from_be_bytes)),
        _ => return String::from_utf8(bytes.to_vec()).map_err(|e| e.to_string()),
    }
    .map_err(|e| e.to_string())
}

/// The tables of OpenCC: `key<TAB>value value...`, `#` comments.
#[derive(Debug, Default)]
pub struct OpenCc {
    /// Simplified characters and phrases to traditional ones.
    to_traditional: HashMap<String, Vec<String>>,
    /// Traditional characters to the forms Taiwan uses.
    taiwan: HashMap<char, char>,
    /// How many characters the longest phrase has.
    longest: usize,
}

fn table(text: &str) -> impl Iterator<Item = (&str, Vec<String>)> {
    text.lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let (key, values) = line.split_once('\t')?;
            let values: Vec<String> = values.split_whitespace().map(str::to_owned).collect();
            (!key.is_empty() && !values.is_empty()).then_some((key, values))
        })
}

impl OpenCc {
    /// From the texts of `STCharacters.txt`, `STPhrases.txt` and
    /// `TWVariants.txt`.
    pub fn new(characters: &str, phrases: &str, taiwan: &str) -> Self {
        let mut to_traditional: HashMap<String, Vec<String>> = HashMap::new();
        let mut longest = 1;
        for (key, values) in table(phrases).chain(table(characters)) {
            longest = longest.max(key.chars().count());
            to_traditional.insert(key.to_owned(), values);
        }
        let taiwan = table(taiwan)
            .filter_map(|(key, values)| Some((key.chars().next()?, values[0].chars().next()?)))
            .collect();
        Self {
            to_traditional,
            taiwan,
            longest,
        }
    }

    fn as_in_taiwan(&self, text: &str) -> String {
        text.chars()
            .map(|c| self.taiwan.get(&c).copied().unwrap_or(c))
            .collect()
    }

    /// A word in traditional characters: the longest phrase known at each
    /// place, else the character.
    fn word(&self, word: &str) -> String {
        let characters: Vec<char> = word.chars().collect();
        let mut out = String::new();
        let mut at = 0;
        while at < characters.len() {
            let most = self.longest.min(characters.len() - at);
            let found = (1..=most).rev().find_map(|length| {
                let key: String = characters[at..at + length].iter().collect();
                Some((length, self.to_traditional.get(&key)?.first()?))
            });
            match found {
                Some((length, traditional)) => {
                    out.push_str(traditional);
                    at += length;
                }
                None => {
                    out.push(characters[at]);
                    at += 1;
                }
            }
        }
        self.as_in_taiwan(&out)
    }

    /// Every traditional character a simplified one can be, the usual first
    /// (发 is 發 or 髮).
    fn characters(&self, character: &str) -> Vec<String> {
        let mut all: Vec<String> = Vec::new();
        for value in self
            .to_traditional
            .get(character)
            .map_or(&[character.to_owned()][..], Vec::as_slice)
        {
            let value = self.as_in_taiwan(value);
            if !all.contains(&value) {
                all.push(value);
            }
        }
        all
    }

    /// Characters that are only the traditional form of another one.
    fn traditional_forms(&self) -> HashSet<&str> {
        self.to_traditional
            .iter()
            .filter(|(key, _)| key.chars().count() == 1)
            .flat_map(|(key, values)| values.iter().filter(move |value| *value != key))
            .map(String::as_str)
            .collect()
    }
}

/// Much rarer than the first form of a character: each further one.
const NEXT_FORM: f64 = 0.2;

/// The words of one script.
fn collect(lines: impl Iterator<Item = (String, String, f64)>, total: f64) -> Vec<Word> {
    let mut best: HashMap<(String, String), f64> = HashMap::new();
    for (reading, text, frequency) in lines {
        let slot = best.entry((reading, text)).or_default();
        *slot = slot.max(frequency);
    }
    best.into_iter()
        .map(|((reading, text), frequency)| Word {
            reading,
            text,
            cost: (-(frequency / total).ln() * 1000.0)
                .round()
                .clamp(0.0, 65535.0) as u16,
        })
        .collect()
}

/// The two dictionaries' words, simplified then traditional, and how many
/// lines of the word list could not be used.
pub fn convert(word_list: &str, opencc: &OpenCc) -> (Vec<Word>, Vec<Word>, usize) {
    let all = word_list.lines().filter(|line| !line.trim().is_empty());
    let count = all.clone().count();
    let lines: Vec<Line> = all.filter_map(parse).collect();
    let total: f64 = lines.iter().map(|line| line.frequency).sum();

    let forms = opencc.traditional_forms();
    let simplified = lines
        .iter()
        // 國 is no simplified character; 镕, in no standard, is one.
        .filter(|line| !(line.outside && forms.contains(line.word)))
        .map(|line| (line.reading.clone(), line.word.to_owned(), line.frequency));
    let traditional = lines.iter().flat_map(|line| {
        let texts = if line.word.chars().count() == 1 {
            opencc.characters(line.word)
        } else {
            vec![opencc.word(line.word)]
        };
        // Taiwan's standard writes 臺, its people 台: that one first.
        let texts = texts.into_iter().flat_map(|text| {
            let usual = text.contains('臺').then(|| text.replace('臺', "台"));
            usual.into_iter().chain([text])
        });
        let mut frequency = line.frequency;
        texts.map(move |text| {
            let this = frequency;
            frequency *= NEXT_FORM;
            (line.reading.clone(), text, this)
        })
    });
    (
        collect(simplified, total),
        collect(traditional, total),
        count - lines.len(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORDS: &str = "头发 1000 0 tou fa\n发 5000 0 fa\n中国 9000 0 zhong guo\n國 10 1 guo\n\
                         镕 1 1 rong\n嗯 50 0 ng\n嗯 50 0 n\n台湾 90 0 tai wan\n里 800 0 li\n裡 1 1 li\nbad line\n";

    fn opencc() -> OpenCc {
        OpenCc::new(
            "# comment\n发\t發 髮\n国\t國\n台\t臺\n湾\t灣\n头\t頭\n里\t裏 里\n",
            "头发\t頭髮\n",
            "裏\t裡\n",
        )
    }

    fn texts(words: &[Word], reading: &str) -> Vec<String> {
        let mut found: Vec<&Word> = words.iter().filter(|w| w.reading == reading).collect();
        found.sort_by_key(|w| w.cost);
        found.into_iter().map(|w| w.text.clone()).collect()
    }

    #[test]
    fn simplified_words_stay_as_they_are_without_traditional_forms() {
        let (simplified, _, unusable) = convert(WORDS, &opencc());
        assert_eq!(texts(&simplified, "tou'fa"), ["头发"]);
        assert_eq!(texts(&simplified, "zhong'guo"), ["中国"]);
        assert!(texts(&simplified, "guo").is_empty(), "國");
        assert_eq!(texts(&simplified, "rong"), ["镕"]);
        assert_eq!(texts(&simplified, "en"), ["嗯"], "typed en");
        assert_eq!(unusable, 2);
    }

    #[test]
    fn traditional_words_come_from_phrases_then_characters() {
        let (_, traditional, _) = convert(WORDS, &opencc());
        assert_eq!(texts(&traditional, "tou'fa"), ["頭髮"], "not 頭發");
        assert_eq!(texts(&traditional, "zhong'guo"), ["中國"]);
        assert_eq!(texts(&traditional, "fa"), ["發", "髮"], "both characters");
        assert_eq!(texts(&traditional, "guo"), ["國"]);
        assert_eq!(texts(&traditional, "tai'wan"), ["台灣", "臺灣"]);
        assert_eq!(texts(&traditional, "li"), ["裡", "里"], "as in Taiwan");
    }

    #[test]
    fn common_words_cost_less() {
        let (simplified, _, _) = convert(WORDS, &opencc());
        let cost = |text: &str| simplified.iter().find(|w| w.text == text).unwrap().cost;
        assert!(cost("中国") < cost("发") && cost("发") < cost("镕"));
    }

    #[test]
    fn the_word_list_is_utf_16() {
        let mut bytes = vec![0xff, 0xfe];
        bytes.extend("中 1 0 zhong".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(decode(&bytes).unwrap(), "中 1 0 zhong");
        assert_eq!(decode("中".as_bytes()).unwrap(), "中");
        assert!(decode(&[0xff]).is_err());
    }
}
