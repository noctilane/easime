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
            // One spelling of the syllable: the engine takes both typed.
            "lve" => "lue",
            "nve" => "nue",
            other => other,
        })
        .collect();
    let usable = frequency.is_finite()
        && frequency > 0.0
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
    let utf_16 = |text: &[u8], from: fn([u8; 2]) -> u16| {
        let (pairs, rest) = text.as_chunks();
        if !rest.is_empty() {
            return Err("UTF-16 text that ends in half a character".to_owned());
        }
        let units: Vec<u16> = pairs.iter().map(|pair| from(*pair)).collect();
        String::from_utf16(&units).map_err(|e| e.to_string())
    };
    match bytes {
        [0xff, 0xfe, text @ ..] => utf_16(text, u16::from_le_bytes),
        [0xfe, 0xff, text @ ..] => utf_16(text, u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, text @ ..] | text => {
            String::from_utf8(text.to_vec()).map_err(|e| e.to_string())
        }
    }
}

/// Simplified characters whose traditional form depends on the reading, which
/// OpenCC's tables do not know: the character, the reading, and the forms that
/// have it, the usual first. The other readings take the table's forms.
const BY_READING: &[(char, &str, &str)] = &[
    ('万', "mo", "万"),
    ('了', "le", "了"),
    ('仇', "qiu", "仇"),
    ('价', "jie", "价"),
    ('佛', "fo", "佛"),
    ('卜', "bu", "卜"),
    ('厂', "an", "厂"),
    ('参', "can", "參"),
    ('参', "cen", "參"),
    ('叶', "xie", "叶"),
    ('吁', "xu", "吁"),
    ('呆', "ai", "呆"),
    ('咽', "ye", "咽"),
    ('干', "qian", "乾"),
    ('广', "an", "广"),
    ('恶', "wu", "惡"),
    ('折', "she", "折"),
    ('术', "shu", "術"),
    ('术', "zhu", "朮"),
    ('朴', "piao", "朴"),
    ('朴', "po", "朴"),
    ('柜', "ju", "柜"),
    ('沈', "chen", "沈"),
    ('种', "chong", "种"),
    ('系', "ji", "繫"),
    ('纤', "qian", "縴"),
    ('纤', "xian", "纖"),
    ('腊', "xi", "腊"),
    ('腌', "a", "腌"),
    ('蜡', "zha", "蜡"),
    ('谷', "yu", "谷"),
    ('辟', "bi", "辟"),
    ('适', "kuo", "适"),
];

/// The forms [`BY_READING`] has for `character` read `syllable`.
fn by_reading(character: char, syllable: &str) -> Option<&'static str> {
    BY_READING
        .iter()
        .find(|(c, reading, _)| *c == character && *reading == syllable)
        .map(|(_, _, forms)| *forms)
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
    /// place, else the character as it is read there (`reading`: syllables
    /// joined with `'`).
    fn word(&self, word: &str, reading: &str) -> String {
        let characters: Vec<char> = word.chars().collect();
        let syllables: Vec<&str> = reading.split('\'').collect();
        let mut out = String::new();
        let mut at = 0;
        while at < characters.len() {
            let most = self.longest.min(characters.len() - at);
            let found = (1..=most).rev().find_map(|length| {
                if length == 1
                    && let Some(forms) = by_reading(characters[at], syllables[at])
                {
                    return Some((1, &forms[..forms.chars().next()?.len_utf8()]));
                }
                let key: String = characters[at..at + length].iter().collect();
                Some((length, self.to_traditional.get(&key)?.first()?.as_str()))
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

    /// Every traditional character a simplified one read `syllable` can be, the
    /// usual first (发 is 發 or 髮).
    fn characters(&self, character: &str, syllable: &str) -> Vec<String> {
        if let Some(forms) = character
            .chars()
            .next()
            .and_then(|c| by_reading(c, syllable))
        {
            return forms
                .chars()
                .map(|c| self.as_in_taiwan(&c.to_string()))
                .collect();
        }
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

    /// Characters that are only the traditional form of another one, also as
    /// Taiwan writes it (裡 for 裏, and 汙 for 污, which others leave as it is).
    fn traditional_forms(&self) -> HashSet<String> {
        let in_taiwan = self
            .taiwan
            .iter()
            .filter(|(key, value)| key != value)
            .map(|(_, value)| value.to_string());
        self.to_traditional
            .iter()
            .filter(|(key, _)| key.chars().count() == 1)
            .flat_map(|(key, values)| {
                values
                    .iter()
                    .flat_map(|value| [value.clone(), self.as_in_taiwan(value)])
                    .filter(move |value| value != key)
            })
            .chain(in_taiwan)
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
            opencc.characters(line.word, &line.reading)
        } else {
            vec![opencc.word(line.word, &line.reading)]
        };
        // Taiwan's standard writes 臺, its people 台: that one first.
        let mut forms: Vec<String> = Vec::new();
        for text in texts {
            let usual = text.contains('臺').then(|| text.replace('臺', "台"));
            for form in usual.into_iter().chain([text]) {
                if !forms.contains(&form) {
                    forms.push(form);
                }
            }
        }
        let mut frequency = line.frequency;
        forms.into_iter().map(move |text| {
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
                         镕 1 1 rong\n嗯 50 0 ng\n嗯 50 0 n\n台湾 90 0 tai wan\n里 800 0 li\n裡 1 1 li\n污 9 0 wu\n汙 1 1 wu\n\
                         台 700 0 tai\n抬 15 0 tai\n朴 40 0 pu\n朴 30 0 piao\n朴正 3 0 piao zheng\n\
                         战略 60 0 zhan lve\n怪 inf 0 guai\nbad line\n";

    fn opencc() -> OpenCc {
        OpenCc::new(
            "# comment\n发\t發 髮\n国\t國\n台\t臺 台 檯\n朴\t樸 朴\n战\t戰\n湾\t灣\n头\t頭\n里\t裏 里\n",
            "头发\t頭髮\n",
            "裏\t裡\n污\t汙\n",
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
        assert_eq!(texts(&simplified, "li"), ["里"], "not 裡, a form of Taiwan");
        assert_eq!(texts(&simplified, "wu"), ["污"], "not 汙, one more of them");
        assert_eq!(texts(&simplified, "zhan'lue"), ["战略"], "one spelling");
        assert_eq!(unusable, 3);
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
        assert_eq!(
            texts(&traditional, "tai"),
            ["台", "臺", "檯", "抬"],
            "a form that comes up twice counts once"
        );
    }

    #[test]
    fn the_reading_decides_between_traditional_forms() {
        let (_, traditional, _) = convert(WORDS, &opencc());
        assert_eq!(texts(&traditional, "pu"), ["樸", "朴"]);
        assert_eq!(texts(&traditional, "piao"), ["朴"], "the surname");
        assert_eq!(texts(&traditional, "piao'zheng"), ["朴正"]);
        for (at, (character, reading, forms)) in BY_READING.iter().enumerate() {
            assert!(is_syllable(reading) && !forms.is_empty());
            assert!(
                BY_READING[..at]
                    .iter()
                    .all(|(c, r, _)| (c, r) != (character, reading)),
                "{character} {reading} is there twice"
            );
        }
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
        assert_eq!(decode("\u{feff}中".as_bytes()).unwrap(), "中");
        assert!(decode(&[0xff]).is_err());
        bytes.push(0);
        assert!(decode(&bytes).is_err(), "cut off");
    }
}
