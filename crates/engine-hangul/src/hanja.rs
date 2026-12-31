//! Bundled single-syllable Hanja and consonant symbol data, with the upstream candidate order.

use ime_core::CandidateList;
use std::collections::HashMap;
use std::sync::OnceLock;

type Entry = (&'static str, &'static str);

fn load_table(table: &mut HashMap<&'static str, Vec<Entry>>, data: &'static str) {
    for line in data.lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let mut fields = line.splitn(3, ':');
        if let (Some(key), Some(value), Some(annotation)) =
            (fields.next(), fields.next(), fields.next())
        {
            table.entry(key).or_default().push((value, annotation));
        }
    }
}

pub(crate) fn lookup(
    reading: &str,
    consonant_symbols: bool,
    page_size: usize,
) -> Option<CandidateList> {
    static HANJA: OnceLock<HashMap<&str, Vec<Entry>>> = OnceLock::new();
    static SYMBOLS: OnceLock<HashMap<&str, Vec<Entry>>> = OnceLock::new();
    let hanja = HANJA.get_or_init(|| {
        let mut table = HashMap::new();
        load_table(
            &mut table,
            include_str!("../../../data/hanja/single-syllable.txt"),
        );
        table
    });
    let entries = hanja.get(reading).or_else(|| {
        if !consonant_symbols {
            return None;
        }
        let symbols = SYMBOLS.get_or_init(|| {
            let mut table = HashMap::new();
            load_table(&mut table, include_str!("../../../data/hanja/mssymbol.txt"));
            table
        });
        symbols.get(reading)
    })?;
    Some(CandidateList {
        items: entries.iter().map(|(value, _)| (*value).into()).collect(),
        annotations: entries.iter().map(|(_, note)| (*note).into()).collect(),
        selected: 0,
        // The Hangul preedit stays visible while converting and is the reading.
        reading: String::new(),
        page_size,
        ..CandidateList::default()
    })
}
