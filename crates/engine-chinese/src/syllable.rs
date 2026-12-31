//! Cutting typed letters into pinyin syllables.
//!
//! Nobody types the borders between syllables, so the letters can often be
//! cut in several ways (`xian` is one syllable or `xi'an`, `fangan` is
//! `fang'an` or `fan'gan`), and people shorten syllables to how they begin
//! (`zg` or `zhongg` for `zhong'guo`). [`Pieces`] holds every way that leaves
//! the fewest syllables incomplete; which of them is meant is decided by the
//! words that fit ([`crate::convert`]).

/// Every syllable of standard Mandarin, without tones, sorted. `ü` is written
/// `v` after `n` and `l` (`nv`, `lv`), as every pinyin input method does, and
/// `u` in `nue` and `lue` (`nve` and `lve` are understood too).
pub const SYLLABLES: &[&str] = &[
    "a", "ai", "an", "ang", "ao", "ba", "bai", "ban", "bang", "bao", "bei", "ben", "beng", "bi",
    "bian", "biao", "bie", "bin", "bing", "bo", "bu", "ca", "cai", "can", "cang", "cao", "ce",
    "cen", "ceng", "cha", "chai", "chan", "chang", "chao", "che", "chen", "cheng", "chi", "chong",
    "chou", "chu", "chua", "chuai", "chuan", "chuang", "chui", "chun", "chuo", "ci", "cong", "cou",
    "cu", "cuan", "cui", "cun", "cuo", "da", "dai", "dan", "dang", "dao", "de", "dei", "den",
    "deng", "di", "dia", "dian", "diao", "die", "ding", "diu", "dong", "dou", "du", "duan", "dui",
    "dun", "duo", "e", "ei", "en", "eng", "er", "fa", "fan", "fang", "fei", "fen", "feng", "fiao",
    "fo", "fou", "fu", "ga", "gai", "gan", "gang", "gao", "ge", "gei", "gen", "geng", "gong",
    "gou", "gu", "gua", "guai", "guan", "guang", "gui", "gun", "guo", "ha", "hai", "han", "hang",
    "hao", "he", "hei", "hen", "heng", "hong", "hou", "hu", "hua", "huai", "huan", "huang", "hui",
    "hun", "huo", "ji", "jia", "jian", "jiang", "jiao", "jie", "jin", "jing", "jiong", "jiu", "ju",
    "juan", "jue", "jun", "ka", "kai", "kan", "kang", "kao", "ke", "kei", "ken", "keng", "kong",
    "kou", "ku", "kua", "kuai", "kuan", "kuang", "kui", "kun", "kuo", "la", "lai", "lan", "lang",
    "lao", "le", "lei", "leng", "li", "lia", "lian", "liang", "liao", "lie", "lin", "ling", "liu",
    "lo", "long", "lou", "lu", "luan", "lue", "lun", "luo", "lv", "ma", "mai", "man", "mang",
    "mao", "me", "mei", "men", "meng", "mi", "mian", "miao", "mie", "min", "ming", "miu", "mo",
    "mou", "mu", "na", "nai", "nan", "nang", "nao", "ne", "nei", "nen", "neng", "ni", "nian",
    "niang", "niao", "nie", "nin", "ning", "niu", "nong", "nou", "nu", "nuan", "nue", "nuo", "nv",
    "o", "ou", "pa", "pai", "pan", "pang", "pao", "pei", "pen", "peng", "pi", "pian", "piao",
    "pie", "pin", "ping", "po", "pou", "pu", "qi", "qia", "qian", "qiang", "qiao", "qie", "qin",
    "qing", "qiong", "qiu", "qu", "quan", "que", "qun", "ran", "rang", "rao", "re", "ren", "reng",
    "ri", "rong", "rou", "ru", "ruan", "rui", "run", "ruo", "sa", "sai", "san", "sang", "sao",
    "se", "sen", "seng", "sha", "shai", "shan", "shang", "shao", "she", "shei", "shen", "sheng",
    "shi", "shou", "shu", "shua", "shuai", "shuan", "shuang", "shui", "shun", "shuo", "si", "song",
    "sou", "su", "suan", "sui", "sun", "suo", "ta", "tai", "tan", "tang", "tao", "te", "tei",
    "teng", "ti", "tian", "tiao", "tie", "ting", "tong", "tou", "tu", "tuan", "tui", "tun", "tuo",
    "wa", "wai", "wan", "wang", "wei", "wen", "weng", "wo", "wu", "xi", "xia", "xian", "xiang",
    "xiao", "xie", "xin", "xing", "xiong", "xiu", "xu", "xuan", "xue", "xun", "ya", "yan", "yang",
    "yao", "ye", "yi", "yin", "ying", "yo", "yong", "you", "yu", "yuan", "yue", "yun", "za", "zai",
    "zan", "zang", "zao", "ze", "zei", "zen", "zeng", "zha", "zhai", "zhan", "zhang", "zhao",
    "zhe", "zhei", "zhen", "zheng", "zhi", "zhong", "zhou", "zhu", "zhua", "zhuai", "zhuan",
    "zhuang", "zhui", "zhun", "zhuo", "zi", "zong", "zou", "zu", "zuan", "zui", "zun", "zuo",
];

/// The longest syllable (`zhuang`, `chuang`, `shuang`).
const LONGEST: usize = 6;

/// How a syllable can begin when only that is typed.
const INITIALS: &[&str] = &[
    "b", "c", "ch", "d", "f", "g", "h", "j", "k", "l", "m", "n", "p", "q", "r", "s", "sh", "t",
    "w", "x", "y", "z", "zh",
];

/// The initials that with an `h` are also one initial: `sh` can be two
/// shortened syllables (上海) or one (是).
const BEFORE_H: &[u8] = b"csz";

/// Whether `text` is a whole syllable.
pub fn is_syllable(text: &str) -> bool {
    SYLLABLES.binary_search(&text).is_ok() || matches!(text, "lve" | "nve")
}

/// Whether a syllable starts with `text` and goes on.
fn is_beginning(text: &str) -> bool {
    let after = SYLLABLES.partition_point(|syllable| *syllable <= text);
    SYLLABLES
        .get(after)
        .is_some_and(|syllable| syllable.starts_with(text))
}

/// What a piece of the typed letters is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A whole syllable.
    Whole,
    /// The beginning of one.
    Beginning,
    /// A letter no syllable starts with here (`i`, `u`, `v`): it stands for
    /// itself.
    Letter,
}

impl Kind {
    /// How much is missing. One letter outside every syllable is worse than
    /// any number of incomplete syllables.
    fn cost(self) -> usize {
        match self {
            Kind::Whole => 0,
            Kind::Beginning => 2,
            Kind::Letter => 2000,
        }
    }
}

/// How much is missing in `piece`. `s` and `h` together count as much as `sh`
/// does, so that both ways to read it are kept.
fn missing(letters: &str, piece: &Piece) -> usize {
    let letters = letters.as_bytes();
    let half = piece.kind == Kind::Beginning
        && match letters[piece.start..piece.end] {
            [b'h'] => piece.start > 0 && BEFORE_H.contains(&letters[piece.start - 1]),
            [c] => BEFORE_H.contains(&c) && letters.get(piece.end) == Some(&b'h'),
            _ => false,
        };
    piece.kind.cost() / if half { 2 } else { 1 }
}

/// One syllable, or its beginning, somewhere in the letters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    pub start: usize,
    pub end: usize,
    pub kind: Kind,
}

/// The ways to cut the letters into syllables.
#[derive(Debug, Clone, Default)]
pub struct Pieces {
    /// The letters, without the separators the user typed.
    letters: String,
    /// By where they start.
    pieces: Vec<Vec<Piece>>,
}

impl Pieces {
    /// Cut `typed`: small letters, and `'` where the user says a syllable ends.
    pub fn new(typed: &str) -> Self {
        let mut letters = String::with_capacity(typed.len());
        // Whether the user put a separator before this letter.
        let mut separated = Vec::with_capacity(typed.len() + 1);
        separated.push(false);
        for c in typed.chars() {
            if c == '\'' {
                *separated.last_mut().expect("never empty") = true;
            } else if c.is_ascii() {
                letters.push(c);
                separated.push(false);
            }
        }
        let count = letters.len();
        let mut pieces: Vec<Vec<Piece>> = (0..count)
            .map(|start| pieces_at(&letters, &separated, start))
            .collect();

        // The least that is missing before and after every place; only pieces
        // on a way with the least in all are kept.
        let mut before = vec![usize::MAX; count + 1];
        before[0] = 0;
        for start in 0..count {
            if before[start] == usize::MAX {
                continue;
            }
            for piece in &pieces[start] {
                let cost = before[start] + missing(&letters, piece);
                before[piece.end] = before[piece.end].min(cost);
            }
        }
        let mut after = vec![0; count + 1];
        for start in (0..count).rev() {
            after[start] = pieces[start]
                .iter()
                .map(|piece| missing(&letters, piece) + after[piece.end])
                .min()
                .expect("every letter has a piece");
        }
        for (start, here) in pieces.iter_mut().enumerate() {
            here.retain(|piece| {
                before[start] != usize::MAX
                    && before[start] + missing(&letters, piece) + after[piece.end] == after[0]
            });
        }
        Self { letters, pieces }
    }

    /// The letters without separators. Places are counted in them.
    pub fn letters(&self) -> &str {
        &self.letters
    }

    /// How many letters there are.
    pub fn len(&self) -> usize {
        self.letters.len()
    }

    pub fn is_empty(&self) -> bool {
        self.letters.is_empty()
    }

    /// The pieces that start at `place`.
    pub fn at(&self, place: usize) -> &[Piece] {
        self.pieces.get(place).map_or(&[], Vec::as_slice)
    }

    /// The letters of `piece`.
    pub fn text(&self, piece: Piece) -> &str {
        &self.letters[piece.start..piece.end]
    }

    /// Whether `piece` can stand for `syllable`.
    pub fn fits(&self, piece: Piece, syllable: &str) -> bool {
        let text = self.text(piece);
        match piece.kind {
            Kind::Whole => match text {
                "lve" => syllable == "lue",
                "nve" => syllable == "nue",
                _ => text == syllable,
            },
            Kind::Beginning => syllable.starts_with(text),
            Kind::Letter => false,
        }
    }

    /// Where the pieces end on the way with the fewest of them: how to show
    /// the letters when no word says otherwise.
    pub fn fewest(&self) -> Vec<usize> {
        let count = self.len();
        // (pieces to the end, where the first of them ends)
        let mut best = vec![(usize::MAX, count); count + 1];
        best[count].0 = 0;
        for start in (0..count).rev() {
            for piece in self.at(start) {
                let rest = best[piece.end].0;
                if rest != usize::MAX && rest + 1 < best[start].0 {
                    best[start] = (rest + 1, piece.end);
                }
            }
        }
        let mut ends = Vec::new();
        let mut place = 0;
        while place < count {
            place = best[place].1;
            ends.push(place);
        }
        ends
    }
}

fn pieces_at(letters: &str, separated: &[bool], start: usize) -> Vec<Piece> {
    let mut found = Vec::new();
    for end in start + 1..=letters.len().min(start + LONGEST) {
        if end > start + 1 && separated[end - 1] {
            break;
        }
        let text = &letters[start..end];
        // Something shortened in the middle is shortened to its initial; the
        // last one can be cut anywhere, the user is still typing it.
        let last = end == letters.len() || separated[end];
        let kind = if is_syllable(text) {
            Kind::Whole
        } else if INITIALS.contains(&text) || last && is_beginning(text) {
            Kind::Beginning
        } else {
            continue;
        };
        found.push(Piece { start, end, kind });
    }
    if found.is_empty() {
        found.push(Piece {
            start,
            end: start + 1,
            kind: Kind::Letter,
        });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every way to cut `typed`, written with separators.
    fn ways(typed: &str) -> Vec<String> {
        fn walk(pieces: &Pieces, place: usize, so_far: &str, out: &mut Vec<String>) {
            if place == pieces.len() {
                out.push(so_far.to_owned());
                return;
            }
            for &piece in pieces.at(place) {
                let separator = if so_far.is_empty() { "" } else { "'" };
                let next = format!("{so_far}{separator}{}", pieces.text(piece));
                walk(pieces, piece.end, &next, out);
            }
        }
        let mut out = Vec::new();
        walk(&Pieces::new(typed), 0, "", &mut out);
        out
    }

    #[test]
    fn the_table_is_sorted_and_no_syllable_is_too_long() {
        assert!(SYLLABLES.is_sorted());
        assert_eq!(SYLLABLES.iter().map(|s| s.len()).max(), Some(LONGEST));
        assert!(is_syllable("zhuang") && is_syllable("nv") && !is_syllable("zh"));
    }

    #[test]
    fn letters_are_cut_every_way_that_leaves_nothing_incomplete() {
        assert_eq!(ways("nihao"), ["ni'ha'o", "ni'hao"]);
        assert_eq!(ways("xian"), ["xi'an", "xian"]);
        assert_eq!(ways("fangan"), ["fan'gan", "fang'an"]);
        assert_eq!(ways("women"), ["wo'men"]);
    }

    #[test]
    fn a_separator_ends_a_syllable() {
        assert_eq!(ways("xi'an"), ["xi'an"]);
        assert_eq!(ways("fan'gan"), ["fan'gan"]);
        // Twice, at the start or at the end it changes nothing.
        assert_eq!(ways("'xi''an'"), ["xi'an"]);
    }

    #[test]
    fn syllables_can_be_shortened_to_how_they_begin() {
        assert_eq!(ways("zg"), ["z'g"]);
        assert_eq!(ways("zhg"), ["z'h'g", "zh'g"], "中国 or 自豪感");
        assert_eq!(ways("sh"), ["s'h", "sh"], "上海 or 是");
        // 十二 and 这儿 as well as 社人 and 这人.
        assert_eq!(ways("sher"), ["s'h'er", "sh'er", "she'r"]);
        assert_eq!(ways("zher"), ["z'h'er", "zh'er", "zhe'r"]);
        assert_eq!(ways("cher"), ["c'h'er", "ch'er", "che'r"]);
        assert_eq!(ways("shan"), ["shan"], "nothing is missing");
        assert_eq!(ways("nich"), ["ni'c'h", "ni'ch"]);
        assert_eq!(ways("zhongg"), ["zhong'g"]);
        // The last one can be cut anywhere.
        assert_eq!(ways("zhonggu"), ["zhong'gu"]);
        assert_eq!(ways("zhon"), ["zhon"]);
        assert_eq!(ways("nizhon"), ["ni'zhon"]);
    }

    #[test]
    fn letters_outside_every_syllable_stand_for_themselves() {
        assert_eq!(ways("uni"), ["u'ni"]);
        assert_eq!(ways("v"), ["v"]);
        assert_eq!(Pieces::new("v").at(0)[0].kind, Kind::Letter);
        assert_eq!(ways(""), [""]);
    }

    #[test]
    fn umlauts_are_typed_with_v() {
        let pieces = Pieces::new("lve");
        let piece = *pieces.at(0).iter().find(|p| p.end == 3).unwrap();
        assert_eq!(piece.kind, Kind::Whole);
        assert!(pieces.fits(piece, "lue") && !pieces.fits(piece, "lv"));
        assert_eq!(ways("nver"), ["nv'er"]);
    }

    #[test]
    fn a_beginning_fits_every_syllable_that_starts_so() {
        let pieces = Pieces::new("z");
        let piece = pieces.at(0)[0];
        assert!(pieces.fits(piece, "zi") && pieces.fits(piece, "zhong"));
        assert!(!pieces.fits(piece, "ci"));
    }

    #[test]
    fn the_way_with_the_fewest_pieces() {
        assert_eq!(Pieces::new("nihao").fewest(), [2, 5]);
        assert_eq!(Pieces::new("xian").fewest(), [4]);
        assert!(Pieces::new("").fewest().is_empty());
    }
}
