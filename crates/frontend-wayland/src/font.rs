//! Finding a font that can draw the indicator glyphs.
//!
//! The Latin "A" works with nearly any font. "한", "あ" and "中" need a CJK
//! font, which most Linux desktops have as Noto Sans CJK (or Source Han Sans).
//! We look for a well-known family first, so the same glyph looks right for
//! its language (Japanese "あ" and Chinese "中" are drawn from the matching
//! regional font), and fall back to any installed font that has the glyph.
//! If nothing has it, the caller draws an empty box. This module never panics
//! on missing or broken fonts.
//!
//! A CJK font file is some 20 MB and holds every region's shapes, so a file that
//! is drawn from is kept once and every font from it shares those bytes. A file
//! of the system is mapped: only the pages with the glyphs in use take memory.
//! One the user can write to is read instead, because a mapped file that is
//! overwritten in place takes the whole input method down ([`keep`]). Files
//! that are only looked at while searching are let go again.
//!
//! **Partly portable.** `fontdb` and `ab_glyph` work on every OS, but the family names
//! below are the ones Linux desktops have. Windows and macOS ship their own CJK
//! fonts, so a frontend there needs its own list (`docs/platforms.md`).

use ab_glyph::{Font, FontRef, VariableFont};
use fontdb::{Database, Family, Query, Source, Weight};
use ime_core::Language;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// A font of the system. Cheap to keep and to clone: the file's bytes are shared.
pub type SystemFont = FontRef<'static>;

/// Weight requested from variable fonts for the cursor-adjacent box.
const INDICATOR_WEIGHT: f32 = 600.0;
/// Weight requested for small task bar icons so strokes stay crisp at 16-32 px.
const TRAY_WEIGHT: f32 = 700.0;

const KOREAN: &[&str] = &[
    "Noto Sans CJK KR",
    "Noto Sans KR",
    "Source Han Sans K",
    "Source Han Sans KR",
    "Noto Sans Mono CJK KR",
    "NanumGothic",
];
const JAPANESE: &[&str] = &[
    "Noto Sans CJK JP",
    "Noto Sans JP",
    "Source Han Sans",
    "Source Han Sans JP",
    "Noto Sans Mono CJK JP",
];
const SIMPLIFIED: &[&str] = &[
    "Noto Sans CJK SC",
    "Noto Sans SC",
    "Source Han Sans SC",
    "Source Han Sans CN",
    "Noto Sans Mono CJK SC",
    "WenQuanYi Micro Hei",
];
const TRADITIONAL: &[&str] = &[
    "Noto Sans CJK TC",
    "Noto Sans TC",
    "Source Han Sans TC",
    "Source Han Sans TW",
    "Noto Sans Mono CJK TC",
    "Noto Sans CJK HK",
];
const LATIN: &[&str] = &["Noto Sans", "DejaVu Sans", "Liberation Sans", "Cantarell"];

/// The languages whose fonts are tried for a character, best first: the
/// language's own, then those whose shapes are nearest. The simplified shapes
/// are the last resort for the traditional script (DESIGN.md), which Korean
/// and Japanese fonts are closer to.
pub fn font_order(language: Language) -> [Language; 5] {
    use Language::{
        ChineseSimplified as Simplified, ChineseTraditional as Traditional, English, Japanese,
        Korean,
    };
    match language {
        // English has no window of its own; what is drawn is mostly Korean.
        Korean | English => [Korean, Japanese, Traditional, Simplified, English],
        Japanese => [Japanese, Korean, Traditional, Simplified, English],
        Simplified => [Simplified, Traditional, Japanese, Korean, English],
        Traditional => [Traditional, Korean, Japanese, Simplified, English],
    }
}

/// The families whose shapes are right for `language`, best first, and a
/// character only a font for that language is sure to have.
fn fonts_of(language: Language) -> (char, &'static [&'static str]) {
    match language {
        Language::Korean => ('한', KOREAN),
        Language::Japanese => ('あ', JAPANESE),
        // Not a character the two scripts share: those would find a font of
        // the other one, with its shapes.
        Language::ChineseSimplified => ('们', SIMPLIFIED),
        Language::ChineseTraditional => ('們', TRADITIONAL),
        Language::English => ('A', LATIN),
    }
}

/// The bytes of a font file that is drawn from, kept once for the life of the
/// process. There are only as many as there are fonts in use, a handful.
fn keep(path: &Path) -> Option<&'static [u8]> {
    static FILES: OnceLock<Mutex<HashMap<PathBuf, &'static [u8]>>> = OnceLock::new();
    let mut files = FILES
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(data) = files.get(path) {
        return Some(data);
    }
    let mut file = std::fs::File::open(path).ok()?;
    let data: &'static [u8] = if belongs_to_the_system(&file.metadata().ok()?) {
        // SAFETY: a mapping is only sound while nobody shortens or rewrites
        // the file in place. This one is root's and only root may write to
        // it, and package managers put a new file in its place instead (the
        // mapping keeps the old one).
        let map = unsafe { memmap2::Mmap::map(&file) }.ok()?;
        Box::leak(Box::new(map))
    } else {
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).ok()?;
        Box::leak(bytes.into_boxed_slice())
    };
    files.insert(path.to_owned(), data);
    Some(data)
}

/// Whether only the system's administrator can write to the file: fonts in
/// `/usr/share/fonts`, not those in the user's `~/.local/share/fonts`.
fn belongs_to_the_system(file: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    only_root_writes(file.uid(), file.mode())
}

fn only_root_writes(owner: u32, mode: u32) -> bool {
    owner == 0 && mode & 0o022 == 0
}

/// The installed fonts, loaded once.
pub struct Fonts {
    db: Database,
}

impl Fonts {
    /// Scan the system font directories. Takes tens of milliseconds, so do it
    /// once and keep the result.
    pub fn load_system() -> Self {
        let mut db = Database::new();
        db.load_system_fonts();
        Self { db }
    }

    /// The system's fonts, scanned the first time they are asked for.
    pub fn system() -> &'static Self {
        static FONTS: OnceLock<Fonts> = OnceLock::new();
        FONTS.get_or_init(Self::load_system)
    }

    /// A font collection with nothing in it.
    pub fn empty() -> Self {
        Self {
            db: Database::new(),
        }
    }

    /// Number of installed font faces.
    pub fn len(&self) -> usize {
        self.db.len()
    }

    pub fn is_empty(&self) -> bool {
        self.db.is_empty()
    }

    #[cfg(test)]
    pub fn has_family(&self, name: &str) -> bool {
        self.db
            .faces()
            .any(|face| face.families.iter().any(|(family, _)| family == name))
    }

    /// The font whose Han characters have the shapes `language` expects.
    pub fn font_of(&self, language: Language) -> Option<SystemFont> {
        let (ch, _) = fonts_of(language);
        self.font_for(language, ch)
    }

    /// A font for `ch` in text of `language`: one that has a real (not
    /// ".notdef") glyph for it, in the shape of that language if any is
    /// installed.
    pub fn font_for(&self, language: Language, ch: char) -> Option<SystemFont> {
        self.find(ch, language, Weight::NORMAL, INDICATOR_WEIGHT)
    }

    /// A bolder font for small task bar icons (16–32 px), so the letter stays
    /// crisp and legible next to other tray icons.
    pub fn font_for_tray(&self, language: Language, ch: char) -> Option<SystemFont> {
        self.find(ch, language, Weight::BOLD, TRAY_WEIGHT)
    }

    fn find(
        &self,
        ch: char,
        language: Language,
        weight: Weight,
        var_weight: f32,
    ) -> Option<SystemFont> {
        let known = std::iter::once(language)
            .chain(font_order(language))
            .flat_map(|language| fonts_of(language).1)
            .filter_map(|name| {
                self.db.query(&Query {
                    families: &[Family::Name(name)],
                    weight,
                    ..Query::default()
                })
            });
        // Any font with the glyph: slower, but only reached when no known
        // family has it.
        let any = self
            .db
            .faces()
            .filter(|face| !face.post_script_name.is_empty() || !face.families.is_empty())
            .map(|face| face.id);
        known
            .chain(any)
            .filter(|&id| self.has(id, ch))
            .find_map(|id| self.load(id, var_weight))
    }

    /// Whether the font has `ch`. The file is only borrowed for the look: a
    /// search may go through every font there is.
    fn has(&self, id: fontdb::ID, ch: char) -> bool {
        self.db
            .with_face_data(id, |data, index| {
                FontRef::try_from_slice_and_index(data, index)
                    .is_ok_and(|font| font.glyph_id(ch).0 != 0)
            })
            .unwrap_or(false)
    }

    /// The font, with its bytes kept for good.
    fn load(&self, id: fontdb::ID, var_weight: f32) -> Option<SystemFont> {
        let (source, index) = self.db.face_source(id)?;
        let data: &'static [u8] = match source {
            Source::File(path) | Source::SharedFile(path, _) => keep(&path)?,
            // Not from a file: only fonts a test hands over.
            Source::Binary(data) => Box::leak((*data).as_ref().to_vec().into_boxed_slice()),
        };
        let mut font = FontRef::try_from_slice_and_index(data, index).ok()?;
        // Variable fonts (Noto Sans CJK is one on Fedora) start at their
        // default instance, which can be hair-thin at this size. Light text on
        // a dark box wants a heavier weight; static fonts have no such axis
        // and ignore the request.
        let _ = font.set_variation(b"wght", var_weight);
        Some(font)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LETTERS: [(Language, char); 5] = [
        (Language::English, 'A'),
        (Language::Korean, '한'),
        (Language::Japanese, 'あ'),
        (Language::ChineseSimplified, '中'),
        (Language::ChineseTraditional, '中'),
    ];

    #[test]
    fn no_fonts_means_no_font_and_no_panic() {
        let fonts = Fonts::empty();
        assert!(fonts.is_empty());
        for (language, ch) in LETTERS {
            assert!(fonts.font_for(language, ch).is_none());
        }
    }

    #[test]
    fn garbage_font_data_is_ignored() {
        let mut db = Database::new();
        db.load_font_data(b"this is not a font".to_vec());
        let fonts = Fonts { db };
        assert!(fonts.font_for(Language::English, 'A').is_none());
    }

    #[test]
    fn each_language_has_its_own_shapes() {
        for (language, region) in [
            (Language::Korean, "KR"),
            (Language::Japanese, "JP"),
            (Language::ChineseSimplified, "SC"),
            (Language::ChineseTraditional, "TC"),
        ] {
            let (_, families) = fonts_of(language);
            assert!(families[0].ends_with(region), "{language:?}: {families:?}");
        }
        // The simplified shapes are never the first answer for the traditional
        // script, nor the other way round (DESIGN.md).
        assert!(TRADITIONAL.iter().all(|name| !SIMPLIFIED.contains(name)));
        for language in LETTERS.map(|(language, _)| language) {
            let order = font_order(language);
            assert!(order[0] == language || language == Language::English);
            assert!(LETTERS.iter().all(|(other, _)| order.contains(other)));
        }
        let traditional = font_order(Language::ChineseTraditional);
        assert_eq!(
            traditional[3],
            Language::ChineseSimplified,
            "after the CJK fonts"
        );
    }

    #[test]
    fn a_font_file_is_mapped_once() {
        let fonts = Fonts::system();
        let Some(Source::File(path)) = fonts.db.faces().next().map(|face| face.source.clone())
        else {
            eprintln!("SKIPPED: no system fonts installed; nothing to check");
            return;
        };
        let (first, second) = (keep(&path).unwrap(), keep(&path).unwrap());
        assert!(std::ptr::eq(first, second));
        assert_eq!(first.len() as u64, std::fs::metadata(&path).unwrap().len());
        assert!(keep(Path::new("no-such-font.ttf")).is_none());
    }

    #[test]
    fn a_font_the_user_can_overwrite_is_not_mapped() {
        assert!(only_root_writes(0, 0o100644));
        assert!(!only_root_writes(1000, 0o100644), "~/.local/share/fonts");
        assert!(!only_root_writes(0, 0o100666), "anyone may write to it");
        assert!(!only_root_writes(0, 0o100664));

        // The bytes outlive the file being emptied, which would end the
        // process on the next look at a mapping.
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::temp_dir().join(format!("easime-font-{}.ttf", std::process::id()));
        std::fs::write(&path, vec![7; 10_000]).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o666)).unwrap();
        let kept = keep(&path).unwrap();
        std::fs::File::create(&path).unwrap();
        assert!(kept.iter().all(|&byte| byte == 7));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_search_keeps_no_font_open() {
        let fonts = Fonts::load_system();
        // No font has this one, so the search goes through all of them.
        assert!(fonts.font_for(Language::Korean, '\u{10FFFD}').is_none());
        let maps = std::fs::read_to_string("/proc/self/maps").unwrap_or_default();
        let open = fonts
            .db
            .faces()
            .filter_map(|face| match &face.source {
                Source::File(path) => Some(path.display().to_string()),
                _ => None,
            })
            .filter(|path| maps.contains(path.as_str()))
            .collect::<std::collections::HashSet<_>>();
        // Other tests of this process draw with a few: at most a normal and a
        // bold font of each language.
        assert!(open.len() <= 10, "{} files mapped: {open:?}", open.len());
    }

    #[test]
    fn system_fonts_cover_latin_when_any_are_installed() {
        let fonts = Fonts::load_system();
        if fonts.is_empty() {
            eprintln!("SKIPPED: no system fonts installed; nothing to check");
            return;
        }
        let font = fonts.font_for(Language::English, 'A');
        assert!(font.is_some(), "{} fonts, none has 'A'", fonts.len());
    }

    #[test]
    fn cjk_glyphs_are_found_when_noto_cjk_is_installed() {
        let fonts = Fonts::load_system();
        let has_noto_cjk = fonts.db.faces().any(|f| {
            f.families
                .iter()
                .any(|(name, _)| name.starts_with("Noto Sans CJK"))
        });
        if !has_noto_cjk {
            eprintln!("SKIPPED: Noto Sans CJK is not installed; CJK discovery not checked");
            return;
        }
        for (language, ch) in LETTERS {
            let font = fonts.font_for(language, ch);
            assert!(font.is_some(), "no font for {ch}");
            assert!(fonts.font_for_tray(language, ch).is_some());
        }
    }
}
