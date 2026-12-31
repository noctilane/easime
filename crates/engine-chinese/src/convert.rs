//! What the typed letters can stand for: the likeliest sentence, and the words
//! they can begin with.

use crate::dictionary::Dictionary;
use crate::syllable::{Kind, Piece, Pieces};
use ime_core::LearningHistory;
use std::collections::HashSet;

/// The longest word of the dictionary, in syllables.
const LONGEST_WORD: usize = 4;
/// The cost of a letter that stands for itself: more than any word.
const LETTER_COST: u32 = 40_000;
/// The cost of a phrase the user has put together and the dictionary does not
/// know: that of a common word.
const LEARNED_COST: u32 = 9_000;
/// How many candidates are offered at most.
const MOST: usize = 1000;

/// Something the letters from the start can be converted to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub text: String,
    /// The pinyin it was found under, syllables joined with `'`.
    pub reading: String,
    /// How many letters it takes up.
    pub letters: usize,
}

/// What [`convert`] found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Conversion {
    /// The best for all letters first, then the words the letters can begin
    /// with, those that take up the most letters first.
    pub candidates: Vec<Candidate>,
    /// Where the syllables of the best sentence end.
    pub ends: Vec<usize>,
}

/// A word on the way of the sentence search.
struct Found {
    text: String,
    reading: String,
    cost: u32,
    /// The pieces it takes up.
    ends: Vec<usize>,
}

/// The likeliest way to a place.
struct Step {
    cost: u32,
    from: usize,
    found: Found,
}

/// Convert `pieces` with the words of `dictionary` and what the user has
/// chosen before.
pub fn convert(
    pieces: &Pieces,
    dictionary: &dyn Dictionary,
    learned: Option<&LearningHistory>,
) -> Conversion {
    let count = pieces.len();
    if count == 0 {
        return Conversion::default();
    }
    // Every word from the start is a candidate; from the other places only the
    // likeliest word to each end matters.
    let mut first: Vec<Found> = Vec::new();
    let mut steps: Vec<Option<Step>> = (0..=count).map(|_| None).collect();
    for from in 0..count {
        let so_far = match &steps[from] {
            Some(step) => step.cost,
            None if from == 0 => 0,
            None => continue,
        };
        let mut best: Vec<Option<Found>> = Vec::new();
        best.resize_with(count + 1 - from, || None);
        words_at(
            pieces,
            from,
            dictionary,
            &mut |reading, text, cost, ends| {
                let end = *ends.last().expect("a word has a piece");
                let slot = &mut best[end - from];
                let better = slot.as_ref().is_none_or(|found| cost < found.cost);
                if better || from == 0 {
                    let found = || Found {
                        text: text.to_owned(),
                        reading: reading.to_owned(),
                        cost,
                        ends: ends.to_vec(),
                    };
                    if from == 0 {
                        first.push(found());
                    }
                    if better {
                        *slot = Some(found());
                    }
                }
            },
        );
        if let Some(history) = learned {
            learned_at(pieces, from, history, &mut |reading, text, ends| {
                let end = *ends.last().expect("a word has a piece");
                // One character chosen once says little about the sentences
                // it could be in.
                if ends.len() == 1 && (from, end) != (0, count) {
                    return;
                }
                let slot = &mut best[end - from];
                let found = |cost| Found {
                    text: text.to_owned(),
                    reading: reading.to_owned(),
                    cost,
                    ends: ends.to_vec(),
                };
                let cost = slot
                    .as_ref()
                    .map_or(LEARNED_COST, |found| found.cost.saturating_sub(1));
                if from == 0 {
                    first.push(found(cost));
                }
                *slot = Some(found(cost));
            });
        }
        for piece in pieces.at(from) {
            if piece.kind == Kind::Letter {
                best[piece.end - from] = Some(Found {
                    text: pieces.text(*piece).to_owned(),
                    reading: String::new(),
                    cost: LETTER_COST,
                    ends: vec![piece.end],
                });
            }
        }
        for (length, found) in best.into_iter().enumerate() {
            let Some(found) = found else { continue };
            let cost = so_far + found.cost;
            let step = &mut steps[from + length];
            if step.as_ref().is_none_or(|step| cost < step.cost) {
                *step = Some(Step { cost, from, found });
            }
        }
    }

    // Back from the end along the likeliest way.
    let mut sentence: Vec<&Found> = Vec::new();
    let mut place = count;
    while place > 0 {
        let Some(step) = &steps[place] else {
            // Something in the letters fits no word at all.
            sentence.clear();
            break;
        };
        sentence.push(&step.found);
        place = step.from;
    }
    sentence.reverse();
    let ends = if sentence.is_empty() {
        pieces.fewest()
    } else {
        sentence.iter().flat_map(|f| f.ends.clone()).collect()
    };

    let mut candidates: Vec<Candidate> = Vec::new();
    let has_words = sentence.iter().any(|found| !found.reading.is_empty());
    if has_words {
        let readings: Vec<&str> = sentence.iter().map(|f| f.reading.as_str()).collect();
        candidates.push(Candidate {
            text: sentence.iter().map(|f| f.text.as_str()).collect(),
            // A letter that stands for itself has no pinyin: nothing to learn.
            reading: if readings.contains(&"") {
                String::new()
            } else {
                readings.join("'")
            },
            letters: count,
        });
    }
    first.sort_by(|a, b| {
        let end = |found: &Found| found.ends.last().copied();
        end(b).cmp(&end(a)).then_with(|| a.cost.cmp(&b.cost))
    });
    let mut seen: HashSet<String> = candidates.iter().map(|c| c.text.clone()).collect();
    for found in first {
        if candidates.len() == MOST {
            break;
        }
        if seen.insert(found.text.clone()) {
            candidates.push(Candidate {
                letters: *found.ends.last().expect("a word has a piece"),
                text: found.text,
                reading: found.reading,
            });
        }
    }
    Conversion { candidates, ends }
}

/// Told about a word: its reading, text and cost, and where its syllables end.
type OnWord<'a> = dyn FnMut(&str, &str, u32, &[usize]) + 'a;

/// Every word of `dictionary` the letters from `from` can stand for: its
/// reading, text and cost, and where its syllables end.
fn words_at(pieces: &Pieces, from: usize, dictionary: &dyn Dictionary, found: &mut OnWord) {
    fn walk(
        pieces: &Pieces,
        way: &mut Vec<Piece>,
        place: usize,
        dictionary: &dyn Dictionary,
        found: &mut OnWord,
    ) {
        for &piece in pieces.at(place) {
            if piece.kind == Kind::Letter {
                continue;
            }
            way.push(piece);
            let initials: String = way
                .iter()
                .map(|p| &pieces.letters()[p.start..=p.start])
                .collect();
            let ends: Vec<usize> = way.iter().map(|p| p.end).collect();
            let fits = |reading: &str| {
                reading
                    .split('\'')
                    .zip(&*way)
                    .all(|(syllable, &piece)| pieces.fits(piece, syllable))
            };
            dictionary.words(&initials, &fits, &mut |reading, text, cost| {
                found(reading, text, u32::from(cost), &ends);
            });
            if way.len() < LONGEST_WORD {
                walk(pieces, way, piece.end, dictionary, found);
            }
            way.pop();
        }
    }
    walk(pieces, &mut Vec::new(), from, dictionary, found);
}

/// Every choice of the user the letters from `from` can stand for.
fn learned_at(
    pieces: &Pieces,
    from: usize,
    history: &LearningHistory,
    found: &mut dyn FnMut(&str, &str, &[usize]),
) {
    /// The ways the letters from `place` can be `syllables`.
    fn walk(
        pieces: &Pieces,
        place: usize,
        syllables: &[&str],
        ends: &mut Vec<usize>,
        found: &mut dyn FnMut(&[usize]),
    ) {
        let Some((syllable, rest)) = syllables.split_first() else {
            found(ends);
            return;
        };
        for &piece in pieces.at(place) {
            if pieces.fits(piece, syllable) {
                ends.push(piece.end);
                walk(pieces, piece.end, rest, ends, found);
                ends.pop();
            }
        }
    }
    for (reading, text) in history.starting_with(&pieces.letters()[from..=from]) {
        let syllables: Vec<&str> = reading.split('\'').collect();
        walk(pieces, from, &syllables, &mut Vec::new(), &mut |ends| {
            found(reading, text, ends);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictionary::MemoryDictionary;

    fn dictionary() -> MemoryDictionary {
        MemoryDictionary::parse(include_str!("../tests/words.tsv"))
    }

    fn with(typed: &str, history: &LearningHistory) -> Conversion {
        convert(&Pieces::new(typed), &dictionary(), Some(history))
    }

    fn texts(typed: &str) -> Vec<String> {
        convert(&Pieces::new(typed), &dictionary(), None)
            .candidates
            .into_iter()
            .map(|c| c.text)
            .collect()
    }

    #[test]
    fn a_word_then_the_characters_it_can_begin_with() {
        assert_eq!(texts("nihao"), ["你好", "你", "尼"]);
        assert_eq!(texts("zhong"), ["中", "重"]);
        assert!(texts("").is_empty());
    }

    #[test]
    fn the_likeliest_sentence_comes_first() {
        let all = texts("womenquzhongguo");
        assert_eq!(all[0], "我们去中国");
        assert_eq!(all[1], "我们", "then the words it can begin with");
        assert!(all.contains(&"我".to_owned()));
    }

    #[test]
    fn the_words_decide_where_the_syllables_end() {
        let one = convert(&Pieces::new("xian"), &dictionary(), None);
        assert_eq!(
            (one.candidates[0].text.as_str(), &one.ends[..]),
            ("先", &[4][..])
        );
        assert_eq!(
            one.candidates[1].text, "西安",
            "the other cut is offered too"
        );
        let two = convert(&Pieces::new("xi'an"), &dictionary(), None);
        assert_eq!(
            (two.candidates[0].text.as_str(), &two.ends[..]),
            ("西安", &[2, 4][..])
        );
        assert_eq!(texts("fangan")[0], "方案");
    }

    #[test]
    fn shortened_letters_find_the_word() {
        for typed in ["zg", "zhg", "zguo", "zhongg"] {
            assert_eq!(texts(typed)[0], "中国", "{typed}");
        }
        let found = convert(&Pieces::new("zg"), &dictionary(), None);
        assert_eq!(found.candidates[0].reading, "zhong'guo");
        assert_eq!(found.candidates[0].letters, 2);
    }

    #[test]
    fn letters_no_word_has_stand_for_themselves() {
        assert!(texts("v").is_empty(), "nothing to choose");
        let mixed = convert(&Pieces::new("uni"), &dictionary(), None);
        assert_eq!(mixed.candidates[0].text, "u你");
        assert_eq!(mixed.candidates[0].reading, "");
    }

    #[test]
    fn letters_without_a_word_are_still_cut_into_syllables() {
        let nothing = convert(&Pieces::new("zhuangkuang"), &dictionary(), None);
        assert!(nothing.candidates.is_empty());
        assert_eq!(nothing.ends, [6, 11]);
    }

    #[test]
    fn what_was_chosen_before_comes_first() {
        let mut history = LearningHistory::new();
        history.record("zhong", "重");
        assert_eq!(with("zhong", &history).candidates[0].text, "重");
        // One character does not change the sentences around it.
        assert_eq!(with("zhongguo", &history).candidates[0].text, "中国");

        // A phrase of the user's own, whole and shortened, alone and in a
        // sentence.
        history.record("ni'zhong", "尼重");
        assert_eq!(with("nizhong", &history).candidates[0].text, "尼重");
        assert_eq!(with("nzh", &history).candidates[0].text, "尼重");
        assert_eq!(
            with("womennizhong", &history).candidates[0].text,
            "我们尼重"
        );
        let again = with("nizhong", &history);
        assert_eq!(
            again.candidates.iter().filter(|c| c.text == "尼重").count(),
            1,
            "offered once"
        );
    }
}
