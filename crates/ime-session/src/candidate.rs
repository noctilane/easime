//! Shared candidate-window text helpers with no OS or UI toolkit dependency:
//! character-by-character wrapping for truncated candidates and localized text
//! for one-time conversion notices.

use ime_core::{CandidateList, CandidateNotice, Key, Language};

/// Wrap `text` into lines that fit within `max_width` using `measure` for text
/// widths. Breaks by character so CJK strings without spaces wrap cleanly, and
/// always puts at least one character on a line so even a narrow width
/// terminates.
pub fn wrap_text(text: &str, max_width: u32, mut measure: impl FnMut(&str) -> u32) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut lines = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        if ch == '\n' {
            if !current.is_empty() {
                lines.push(std::mem::take(&mut current));
            }
            continue;
        }
        if !current.is_empty() {
            let mut next = String::with_capacity(current.len() + ch.len_utf8());
            next.push_str(&current);
            next.push(ch);
            if measure(&next) > max_width {
                lines.push(std::mem::take(&mut current));
            }
        }
        current.push(ch);
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// The last line of a candidate window: the page, and the keys. Enter takes a
/// candidate of a conversion the user asked for; where candidates are offered
/// while typing it keeps the letters, and Space takes one.
pub fn footer(list: &CandidateList) -> String {
    format!(
        "{}/{}  PgUp/PgDn  1-{}/{}  Esc",
        list.page_number(),
        list.page_count(),
        list.page_size(),
        if list.while_typing { "Space" } else { "Enter" }
    )
}

/// Whether `key`, pressed while candidates are on the screen, ends the choice.
/// Held down, such a key must not go on into the text: after Enter took a
/// candidate, the repeats would be new lines the user did not ask for.
pub fn ends_choice(key: Key, while_typing: bool) -> bool {
    match key {
        Key::Enter | Key::Escape | Key::Char('1'..='9') => true,
        // In a conversion the user asked for, Space goes to the next one.
        Key::Space => while_typing,
        _ => false,
    }
}

/// Short, polite notice text for the first display language among `tags`
/// (the same five languages as the settings apps; English otherwise).
pub fn notice_text(notice: CandidateNotice, tags: &[String]) -> &'static str {
    let language = display_language(tags);
    match (notice, language) {
        (CandidateNotice::DictionaryMissing, Language::Korean) => {
            "사전이 없어 가나로 변환합니다. 설정에서 사전 상태를 확인하세요."
        }
        (CandidateNotice::DictionaryMissing, Language::Japanese) => {
            "辞書が見つからないためかなのみ変換します。設定で辞書の確認をしてください。"
        }
        (CandidateNotice::DictionaryMissing, Language::ChineseTraditional) => {
            "找不到辭典，僅轉換為假名。請在設定中確認辭典狀態。"
        }
        (CandidateNotice::DictionaryMissing, Language::ChineseSimplified) => {
            "找不到词典，仅转换为假名。请在设置中确认词典状态。"
        }
        (CandidateNotice::DictionaryMissing, Language::English) => {
            "No dictionary found; converting to kana only. Check dictionary status in Settings."
        }
        (CandidateNotice::PinyinDictionaryMissing, Language::Korean) => {
            "중국어 사전이 없어 병음 그대로 입력합니다. 설정에서 사전 상태를 확인하세요."
        }
        (CandidateNotice::PinyinDictionaryMissing, Language::Japanese) => {
            "中国語の辞書が見つからないためピンインのまま入力します。設定で辞書の確認をしてください。"
        }
        (CandidateNotice::PinyinDictionaryMissing, Language::ChineseTraditional) => {
            "找不到中文辭典，將直接輸入拼音。請在設定中確認辭典狀態。"
        }
        (CandidateNotice::PinyinDictionaryMissing, Language::ChineseSimplified) => {
            "找不到中文词典，将直接输入拼音。请在设置中确认词典状态。"
        }
        (CandidateNotice::PinyinDictionaryMissing, Language::English) => {
            "No Chinese dictionary found; pinyin stays letters. Check dictionary status in Settings."
        }
        (CandidateNotice::NoCandidates, Language::Korean) => "변환 후보가 없습니다.",
        (CandidateNotice::NoCandidates, Language::Japanese) => "変換候補がありません。",
        (CandidateNotice::NoCandidates, Language::ChineseTraditional) => "沒有轉換候選。",
        (CandidateNotice::NoCandidates, Language::ChineseSimplified) => "没有转换候选。",
        (CandidateNotice::NoCandidates, Language::English) => "No conversion candidates.",
    }
}

fn display_language(tags: &[String]) -> Language {
    for tag in tags {
        match easime_config::language_for_tag(tag) {
            Some(language) => return language,
            None if tag.to_ascii_lowercase().starts_with("en") => return Language::English,
            None => {}
        }
    }
    Language::English
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_that_end_a_choice_are_not_repeated() {
        for while_typing in [false, true] {
            for key in [Key::Enter, Key::Escape, Key::Char('1'), Key::Char('9')] {
                assert!(ends_choice(key, while_typing), "{key:?}");
            }
            for key in [Key::Down, Key::PageDown, Key::Backspace, Key::Char('a')] {
                assert!(!ends_choice(key, while_typing), "{key:?}");
            }
        }
        assert!(!ends_choice(Key::Space, false), "the next candidate");
        assert!(ends_choice(Key::Space, true), "takes the candidate");
    }

    #[test]
    fn the_footer_names_the_key_that_takes_a_candidate() {
        let mut list = CandidateList {
            items: vec!["你好".into(); 12],
            page_size: 5,
            selected: 5,
            ..CandidateList::default()
        };
        assert_eq!(footer(&list), "2/3  PgUp/PgDn  1-5/Enter  Esc");
        list.while_typing = true;
        assert_eq!(footer(&list), "2/3  PgUp/PgDn  1-5/Space  Esc");
    }

    fn tags(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn wrap_text_breaks_cjk_and_handles_edges() {
        assert!(wrap_text("", 10, |s| s.chars().count() as u32).is_empty());
        assert_eq!(
            wrap_text("가나다라마바사", 3, |s| s.chars().count() as u32),
            vec!["가나다", "라마바", "사"]
        );
        assert_eq!(
            wrap_text("日本語\nテスト", 10, |s| s.chars().count() as u32),
            vec!["日本語", "テスト"]
        );
        // Even when a single character exceeds max_width, it makes progress.
        assert_eq!(wrap_text("漢字", 1, |_| 5), vec!["漢", "字"]);
    }

    #[test]
    fn notice_text_follows_display_language_tags() {
        assert_eq!(
            notice_text(CandidateNotice::NoCandidates, &tags(&["ko_KR.UTF-8"])),
            "변환 후보가 없습니다."
        );
        assert_eq!(
            notice_text(CandidateNotice::DictionaryMissing, &tags(&["ja_JP"])),
            "辞書が見つからないためかなのみ変換します。設定で辞書の確認をしてください。"
        );
        assert_eq!(
            notice_text(CandidateNotice::NoCandidates, &tags(&["zh_TW"])),
            "沒有轉換候選。"
        );
        assert_eq!(
            notice_text(CandidateNotice::NoCandidates, &tags(&["zh_CN"])),
            "没有转换候选。"
        );
        assert_eq!(
            notice_text(CandidateNotice::DictionaryMissing, &tags(&["fr_FR"])),
            "No dictionary found; converting to kana only. Check dictionary status in Settings."
        );
    }
}
