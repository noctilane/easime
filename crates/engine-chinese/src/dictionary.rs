//! The words with their pinyin and how common they are.
//!
//! # File layout (all integers little endian)
//!
//! ```text
//! offset  size  field
//!      0     8  magic            b"EASIMEPY"
//!      8     4  version          1
//!     12     4  n                number of readings
//!     16     4  meta_len         bytes of the free-form UTF-8 meta text
//!     20     4  blob_len
//!     24        meta             meta_len bytes (attribution text)
//!               offsets          (n + 1) * u32, into the blob
//!               blob             one block per reading
//! ```
//!
//! A block is the reading (`varint length, bytes`: small letters, syllables
//! joined with `'`, as in `zhong'guo`), `varint count`, then `count` times
//! `u16 cost, varint length, UTF-8 bytes`. The cost of a word is
//! `-ln(share of all text) * 1000`: costs add up along a sentence, and the
//! smallest sum is the likeliest sentence.
//!
//! Readings are sorted by the first letters of their syllables (`zg`), then
//! by themselves. All words that shortened letters can stand for are then
//! next to each other, whatever was left out.
//!
//! The whole file is checked when it is opened, so a corrupt or truncated
//! file is refused, and lookups afterwards cannot go out of bounds.

use std::fmt;
use std::io;
use std::path::Path;
use std::sync::Arc;

/// Where the engine finds words.
pub trait Dictionary: Send + Sync {
    /// Look at every reading whose syllables start with the letters
    /// `initials` (`zg` for `zhong'guo`, `zai'gen`, ...); for those `wanted`
    /// says yes to, give every word and its cost to `found`.
    fn words(
        &self,
        initials: &str,
        wanted: &dyn Fn(&str) -> bool,
        found: &mut dyn FnMut(&str, &str, u16),
    );

    /// Whether there are any words at all.
    fn is_available(&self) -> bool {
        true
    }
}

impl<D: Dictionary + ?Sized> Dictionary for Arc<D> {
    fn words(
        &self,
        initials: &str,
        wanted: &dyn Fn(&str) -> bool,
        found: &mut dyn FnMut(&str, &str, u16),
    ) {
        (**self).words(initials, wanted, found);
    }

    fn is_available(&self) -> bool {
        (**self).is_available()
    }
}

/// No words: the letters stay letters.
#[derive(Debug, Clone, Copy, Default)]
pub struct EmptyDictionary;

impl Dictionary for EmptyDictionary {
    fn words(&self, _: &str, _: &dyn Fn(&str) -> bool, _: &mut dyn FnMut(&str, &str, u16)) {}

    fn is_available(&self) -> bool {
        false
    }
}

/// The first letters of the syllables of `reading`.
fn initials(reading: &str) -> impl Iterator<Item = u8> {
    reading
        .split('\'')
        .map(|syllable| syllable.bytes().next().unwrap_or(0))
}

/// One word of a dictionary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    /// Syllables joined with `'`.
    pub reading: String,
    pub text: String,
    pub cost: u16,
}

/// The order of the file: see the module documentation.
fn sort(words: &mut [Word]) {
    words.sort_by(|a, b| {
        initials(&a.reading)
            .cmp(initials(&b.reading))
            .then_with(|| a.reading.cmp(&b.reading))
            .then_with(|| a.cost.cmp(&b.cost))
            .then_with(|| a.text.cmp(&b.text))
    });
}

/// Words in memory: tests and small lists.
#[derive(Debug, Clone, Default)]
pub struct MemoryDictionary {
    words: Vec<Word>,
}

impl MemoryDictionary {
    pub fn new(mut words: Vec<Word>) -> Self {
        sort(&mut words);
        Self { words }
    }

    /// Lines of `reading<TAB>word<TAB>cost`. Others are left out.
    pub fn parse(text: &str) -> Self {
        Self::new(
            text.lines()
                .filter_map(|line| {
                    let mut fields = line.split('\t');
                    Some(Word {
                        reading: fields.next().filter(|r| !r.is_empty())?.to_owned(),
                        text: fields.next().filter(|t| !t.is_empty())?.to_owned(),
                        cost: fields.next()?.trim().parse().ok()?,
                    })
                })
                .collect(),
        )
    }
}

impl Dictionary for MemoryDictionary {
    fn words(
        &self,
        wanted_initials: &str,
        wanted: &dyn Fn(&str) -> bool,
        found: &mut dyn FnMut(&str, &str, u16),
    ) {
        let from = self
            .words
            .partition_point(|w| initials(&w.reading).lt(wanted_initials.bytes()));
        for word in self.words[from..]
            .iter()
            .take_while(|w| initials(&w.reading).eq(wanted_initials.bytes()))
        {
            if wanted(&word.reading) {
                found(&word.reading, &word.text, word.cost);
            }
        }
    }

    fn is_available(&self) -> bool {
        !self.words.is_empty()
    }
}

/// File signature.
pub const MAGIC: [u8; 8] = *b"EASIMEPY";
/// The only format version this code reads and writes.
pub const VERSION: u32 = 1;
const HEADER_LEN: usize = 24;

/// Why a dictionary file cannot be used.
#[derive(Debug)]
pub enum DictionaryError {
    Io(io::Error),
    /// The file does not start with the signature of a pinyin dictionary.
    BadMagic,
    /// A version this code does not understand.
    UnsupportedVersion(u32),
    /// The file has another size than its header says.
    WrongSize,
    /// The content is inconsistent.
    Corrupt(&'static str),
    /// The words given to the writer are not usable.
    InvalidInput(String),
}

impl fmt::Display for DictionaryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "i/o error: {e}"),
            Self::BadMagic => write!(f, "not an easime pinyin dictionary (bad signature)"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported dictionary version {v}"),
            Self::WrongSize => write!(f, "dictionary file is truncated or too long"),
            Self::Corrupt(why) => write!(f, "corrupt dictionary: {why}"),
            Self::InvalidInput(why) => write!(f, "invalid dictionary input: {why}"),
        }
    }
}

impl std::error::Error for DictionaryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for DictionaryError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// The most bytes of a varint: 28 bits, far more than any word has.
const VARINT_BYTES: usize = 4;

fn push_varint(out: &mut Vec<u8>, mut value: usize) -> Result<(), DictionaryError> {
    if value >> (7 * VARINT_BYTES) != 0 {
        return Err(DictionaryError::InvalidInput(format!(
            "{value} is too long"
        )));
    }
    while value >= 0x80 {
        out.push((value & 0x7f) as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
    Ok(())
}

fn is_reading(text: &str) -> bool {
    text.split('\'')
        .all(|syllable| !syllable.is_empty() && syllable.bytes().all(|b| b.is_ascii_lowercase()))
}

/// Encode a dictionary file. `meta` is free-form attribution text.
pub fn encode(meta: &str, mut words: Vec<Word>) -> Result<Vec<u8>, DictionaryError> {
    if let Some(bad) = words
        .iter()
        .find(|w| !is_reading(&w.reading) || w.text.is_empty())
    {
        return Err(DictionaryError::InvalidInput(format!("{bad:?}")));
    }
    sort(&mut words);
    let too_long = |_| DictionaryError::InvalidInput("more than 32 bits can count".into());
    let mut offsets = vec![0u32];
    let mut blob = Vec::new();
    for group in words.chunk_by(|a, b| a.reading == b.reading) {
        let reading = &group[0].reading;
        push_varint(&mut blob, reading.len())?;
        blob.extend_from_slice(reading.as_bytes());
        push_varint(&mut blob, group.len())?;
        for word in group {
            blob.extend_from_slice(&word.cost.to_le_bytes());
            push_varint(&mut blob, word.text.len())?;
            blob.extend_from_slice(word.text.as_bytes());
        }
        offsets.push(u32::try_from(blob.len()).map_err(too_long)?);
    }
    let mut out = Vec::with_capacity(HEADER_LEN + meta.len() + 4 * offsets.len() + blob.len());
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&VERSION.to_le_bytes());
    for size in [offsets.len() - 1, meta.len(), blob.len()] {
        out.extend_from_slice(&u32::try_from(size).map_err(too_long)?.to_le_bytes());
    }
    out.extend_from_slice(meta.as_bytes());
    for offset in &offsets {
        out.extend_from_slice(&offset.to_le_bytes());
    }
    out.extend_from_slice(&blob);
    Ok(out)
}

/// Reads one block after another without ever leaving `data`.
struct Reader<'a> {
    data: &'a [u8],
}

impl<'a> Reader<'a> {
    fn bytes(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.data.split_at_checked(count)?;
        self.data = rest;
        Some(taken)
    }

    fn varint(&mut self) -> Option<usize> {
        let mut value = 0usize;
        for shift in 0..VARINT_BYTES {
            let byte = self.bytes(1)?[0];
            value |= usize::from(byte & 0x7f) << (7 * shift);
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }

    fn text(&mut self) -> Option<&'a str> {
        let length = self.varint()?;
        std::str::from_utf8(self.bytes(length)?).ok()
    }

    fn word(&mut self) -> Option<(&'a str, u16)> {
        let cost = self.bytes(2)?;
        let cost = u16::from_le_bytes([cost[0], cost[1]]);
        Some((self.text()?, cost))
    }
}

/// The bytes of a dictionary file: read into memory, or mapped from the file.
enum Bytes {
    Owned(Vec<u8>),
    Mapped(memmap2::Mmap),
}

impl std::ops::Deref for Bytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match self {
            Self::Owned(data) => data,
            Self::Mapped(map) => map,
        }
    }
}

/// A checked dictionary file.
pub struct FileDictionary {
    data: Bytes,
    count: usize,
    meta_len: usize,
}

impl fmt::Debug for FileDictionary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FileDictionary")
            .field("readings", &self.count)
            .field("bytes", &self.data.len())
            .finish()
    }
}

impl FileDictionary {
    /// Read and check the file at `path`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, DictionaryError> {
        Self::from_bytes(std::fs::read(path)?)
    }

    /// Map the file at `path` and check it. Processes that map the same file
    /// share its memory (the Windows text service is loaded into every
    /// application). The file must not be shortened while it is mapped;
    /// replacing it, as installers and packages do, is fine.
    pub fn map(path: impl AsRef<Path>) -> Result<Self, DictionaryError> {
        let file = std::fs::File::open(path)?;
        // SAFETY: a read-only mapping. Another program changing the file in
        // place can only make lookups (all bounds-checked) find wrong words;
        // shortening it is what the documentation above rules out.
        let map = unsafe { memmap2::Mmap::map(&file) }?;
        Self::check(Bytes::Mapped(map))
    }

    /// Check `data` as a dictionary file and take ownership of it.
    pub fn from_bytes(data: Vec<u8>) -> Result<Self, DictionaryError> {
        Self::check(Bytes::Owned(data))
    }

    fn check(data: Bytes) -> Result<Self, DictionaryError> {
        if !data.starts_with(&MAGIC) {
            return Err(DictionaryError::BadMagic);
        }
        let header = |i: usize| read_u32(&data, 8 + 4 * i).ok_or(DictionaryError::WrongSize);
        let version = header(0)?;
        if version != VERSION {
            return Err(DictionaryError::UnsupportedVersion(version));
        }
        let (count, meta_len, blob_len) = (header(1)?, header(2)?, header(3)?);
        let size = HEADER_LEN as u64
            + u64::from(meta_len)
            + 4 * (u64::from(count) + 1)
            + u64::from(blob_len);
        if data.len() as u64 != size {
            return Err(DictionaryError::WrongSize);
        }
        let dictionary = Self {
            data,
            count: count as usize,
            meta_len: meta_len as usize,
        };
        dictionary.check_blocks(blob_len)?;
        Ok(dictionary)
    }

    fn check_blocks(&self, blob_len: u32) -> Result<(), DictionaryError> {
        let corrupt = DictionaryError::Corrupt;
        std::str::from_utf8(self.meta_bytes()).map_err(|_| corrupt("meta text is not UTF-8"))?;
        if self.offset(0) != Some(0) || self.offset(self.count) != Some(blob_len) {
            return Err(corrupt("offsets do not cover the words"));
        }
        let mut previous: Option<&str> = None;
        for index in 0..self.count {
            let mut block = self.block(index).ok_or(corrupt("offsets out of order"))?;
            let reading = block.text().ok_or(corrupt("unreadable reading"))?;
            if !is_reading(reading) {
                return Err(corrupt("reading is not pinyin"));
            }
            if previous.is_some_and(|p| {
                initials(p)
                    .cmp(initials(reading))
                    .then_with(|| p.cmp(reading))
                    .is_ge()
            }) {
                return Err(corrupt("readings out of order"));
            }
            previous = Some(reading);
            let words = block.varint().ok_or(corrupt("no word count"))?;
            if words == 0 {
                return Err(corrupt("reading without a word"));
            }
            for _ in 0..words {
                let (text, _) = block.word().ok_or(corrupt("unreadable word"))?;
                if text.is_empty() {
                    return Err(corrupt("empty word"));
                }
            }
            if !block.data.is_empty() {
                return Err(corrupt("bytes after the last word"));
            }
        }
        Ok(())
    }

    fn meta_bytes(&self) -> &[u8] {
        &self.data[HEADER_LEN..HEADER_LEN + self.meta_len]
    }

    /// The attribution text.
    pub fn meta(&self) -> &str {
        std::str::from_utf8(self.meta_bytes()).unwrap_or_default()
    }

    /// Number of readings.
    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    fn offset(&self, index: usize) -> Option<u32> {
        read_u32(&self.data, HEADER_LEN + self.meta_len + 4 * index)
    }

    fn block(&self, index: usize) -> Option<Reader<'_>> {
        let blob = HEADER_LEN + self.meta_len + 4 * (self.count + 1);
        // On 32-bit Windows an offset of a broken file can reach past the end
        // of the address space.
        let from = blob.checked_add(self.offset(index)? as usize)?;
        let to = blob.checked_add(self.offset(index + 1)? as usize)?;
        Some(Reader {
            data: self.data.get(from..to)?,
        })
    }

    fn reading(&self, index: usize) -> Option<&str> {
        self.block(index)?.text()
    }
}

fn read_u32(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

impl Dictionary for FileDictionary {
    fn words(
        &self,
        wanted_initials: &str,
        wanted: &dyn Fn(&str) -> bool,
        found: &mut dyn FnMut(&str, &str, u16),
    ) {
        let (mut low, mut high) = (0, self.count);
        while low < high {
            let middle = low + (high - low) / 2;
            let before = self
                .reading(middle)
                .is_some_and(|r| initials(r).lt(wanted_initials.bytes()));
            if before {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        for index in low..self.count {
            let Some(mut block) = self.block(index) else {
                return;
            };
            let Some(reading) = block.text() else {
                return;
            };
            if !initials(reading).eq(wanted_initials.bytes()) {
                return;
            }
            if !wanted(reading) {
                continue;
            }
            for _ in 0..block.varint().unwrap_or(0) {
                let Some((text, cost)) = block.word() else {
                    return;
                };
                found(reading, text, cost);
            }
        }
    }

    fn is_available(&self) -> bool {
        self.count > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORDS: &str = "zhong'guo\t中国\t6800\nzhong\t中\t6000\nzhong\t重\t7000\n\
                         zi'guan\t自管\t15000\nni'hao\t你好\t9000\nbad line\nx\t\t1\n";

    #[test]
    fn lengths_the_reader_does_not_take_are_not_written() {
        for (value, taken) in [
            (0, true),
            (127, true),
            ((1 << 28) - 1, true),
            (1 << 28, false),
        ] {
            let mut out = Vec::new();
            assert_eq!(push_varint(&mut out, value).is_ok(), taken, "{value}");
            assert!(out.len() <= VARINT_BYTES);
        }
    }

    fn all(dictionary: &dyn Dictionary, initials: &str) -> Vec<(String, String, u16)> {
        let mut out = Vec::new();
        dictionary.words(initials, &|_| true, &mut |reading, text, cost| {
            out.push((reading.to_owned(), text.to_owned(), cost));
        });
        out
    }

    fn encoded() -> Vec<u8> {
        encode("notice", MemoryDictionary::parse(WORDS).words).unwrap()
    }

    #[test]
    fn a_file_gives_back_the_words_by_their_first_letters() {
        let memory = MemoryDictionary::parse(WORDS);
        let file = FileDictionary::from_bytes(encoded()).unwrap();
        assert_eq!((file.len(), file.meta()), (4, "notice"));
        for initials in ["z", "zg", "nh", "n", "", "zzz", "a"] {
            assert_eq!(all(&file, initials), all(&memory, initials), "{initials}");
        }
        assert_eq!(
            all(&file, "zg"),
            [
                ("zhong'guo".into(), "中国".into(), 6800),
                ("zi'guan".into(), "自管".into(), 15000)
            ]
        );
        assert_eq!(all(&file, "z").len(), 2, "the commonest first");
        assert_eq!(all(&file, "z")[0].1, "中");
        let mut some = Vec::new();
        file.words("zg", &|r| r.starts_with("zi"), &mut |_, text, _| {
            some.push(text.to_owned())
        });
        assert_eq!(some, ["自管"]);
        assert!(!EmptyDictionary.is_available() && file.is_available());
    }

    #[test]
    fn a_broken_file_is_refused_wherever_it_is_broken() {
        let good = encoded();
        for length in 0..good.len() {
            assert!(
                FileDictionary::from_bytes(good[..length].to_vec()).is_err(),
                "cut at {length}"
            );
        }
        let mut longer = good.clone();
        longer.push(0);
        assert!(FileDictionary::from_bytes(longer).is_err());
        // Any changed byte is refused or harmless, never a crash.
        for at in 0..good.len() {
            for value in [0, 0x27, 0x7f, 0x80, 0xff] {
                let mut bad = good.clone();
                bad[at] = value;
                if let Ok(dictionary) = FileDictionary::from_bytes(bad) {
                    let _ = (all(&dictionary, "zg"), dictionary.meta().len());
                }
            }
        }
        assert!(matches!(
            FileDictionary::from_bytes(b"EASIMEDI".to_vec()),
            Err(DictionaryError::BadMagic)
        ));
    }

    #[test]
    fn a_mapped_file_is_the_same_dictionary() {
        let path =
            std::env::temp_dir().join(format!("easime-pinyin-{}.pinyin", std::process::id()));
        std::fs::write(&path, encoded()).unwrap();
        let mapped = FileDictionary::map(&path).unwrap();
        let read = FileDictionary::open(&path).unwrap();
        assert_eq!(all(&mapped, "zg"), all(&read, "zg"));
        drop(mapped);
        std::fs::remove_file(&path).unwrap();
        assert!(matches!(
            FileDictionary::open(&path),
            Err(DictionaryError::Io(_))
        ));
    }

    #[test]
    fn unusable_words_are_not_written() {
        for (reading, text) in [("", "中"), ("Zhong", "中"), ("zhong'", "中"), ("zhong", "")] {
            let word = Word {
                reading: reading.into(),
                text: text.into(),
                cost: 1,
            };
            assert!(encode("", vec![word]).is_err(), "{reading:?} {text:?}");
        }
    }
}
