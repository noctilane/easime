//! In-memory clipboard history and popup state machine.
//!
//! OS-independent: frontends deliver clipboard text and offered MIME types
//! (e.g. from `ext_data_control_v1` on Wayland), draw the popup, and commit
//! the chosen text with their native commit path.
//!
//! Privacy boundary: history lives strictly in memory (never written to disk),
//! is disabled by default, stores text only, and excludes entries carrying
//! known password-manager hints (`x-kde-passwordManagerHint` and similar).
//! Hint filtering cannot guarantee that every sensitive string is excluded, so
//! frontends and settings must expose pause and clear controls without
//! promising automatic protection for all secrets.

use std::collections::VecDeque;

/// Maximum number of clipboard items kept in memory.
pub const MAX_CLIPBOARD_ITEMS: usize = 50;

/// Maximum UTF-8 byte length kept for a single clipboard item (1 MiB) so
/// accidental giant copies cannot exhaust memory while normal text stays exact.
pub const MAX_CLIPBOARD_ITEM_BYTES: usize = 1024 * 1024;

/// MIME types that signal a password manager or concealed secret.
const PASSWORD_HINT_MIMES: &[&str] = &[
    "x-kde-passwordManagerHint",
    "application/x-nspasteboard-concealed-type",
    "application/x-nspasteboard-auto-generated-type",
];

/// Preferred plain-text MIME types, ordered from most specific UTF-8 to legacy.
const TEXT_MIME_PRIORITY: &[&str] = &[
    "text/plain;charset=utf-8",
    "text/plain",
    "utf8_string",
    "string",
    "text",
];

/// True if any offered MIME type marks the clipboard entry as a password or
/// concealed secret. Comparison is ASCII case-insensitive.
pub fn is_password_hint(mime_types: &[&str]) -> bool {
    mime_types.iter().any(|mime| {
        let mime = mime.trim();
        PASSWORD_HINT_MIMES
            .iter()
            .any(|hint| mime.eq_ignore_ascii_case(hint))
    })
}

/// Choose the plain-text MIME type to read from `mime_types`, or `None` if
/// the entry carries a password-manager hint or offers no plain text.
pub fn preferred_text_mime<'a>(mime_types: &[&'a str]) -> Option<&'a str> {
    preferred_text_mime_with_policy(mime_types, true)
}

/// Like [`preferred_text_mime`], optionally allowing entries that carry
/// password-manager hint MIME types when `exclude_password_hints` is `false`.
pub fn preferred_text_mime_with_policy<'a>(
    mime_types: &[&'a str],
    exclude_password_hints: bool,
) -> Option<&'a str> {
    if exclude_password_hints && is_password_hint(mime_types) {
        return None;
    }
    for wanted in TEXT_MIME_PRIORITY {
        if let Some(found) = mime_types
            .iter()
            .copied()
            .find(|mime| mime.trim().eq_ignore_ascii_case(wanted))
        {
            return Some(found);
        }
    }
    // Also accept parameterized text/plain;... (e.g. charset=UTF-8 with spaces).
    mime_types.iter().copied().find(|mime| {
        let lower = mime.trim().to_ascii_lowercase();
        lower.starts_with("text/plain;")
    })
}

/// In-memory text-only clipboard history.
#[derive(Debug, Clone)]
pub struct ClipboardHistory {
    /// Newest item first.
    items: VecDeque<String>,
    max_items: usize,
    exclude_password_hints: bool,
    paused: bool,
}

impl Default for ClipboardHistory {
    fn default() -> Self {
        Self::new()
    }
}

impl ClipboardHistory {
    pub fn new() -> Self {
        Self::with_limit(MAX_CLIPBOARD_ITEMS)
    }

    pub fn with_limit(max_items: usize) -> Self {
        Self {
            items: VecDeque::new(),
            max_items: max_items.max(1),
            exclude_password_hints: true,
            paused: false,
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn max_items(&self) -> usize {
        self.max_items
    }

    /// Update the maximum number of retained entries, trimming older entries if needed.
    pub fn set_max_items(&mut self, max_items: usize) {
        self.max_items = max_items.max(1);
        while self.items.len() > self.max_items {
            self.items.pop_back();
        }
    }

    pub fn exclude_password_hints(&self) -> bool {
        self.exclude_password_hints
    }

    pub fn set_exclude_password_hints(&mut self, exclude: bool) {
        self.exclude_password_hints = exclude;
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    pub fn toggle_paused(&mut self) -> bool {
        self.paused = !self.paused;
        self.paused
    }

    pub fn items(&self) -> &VecDeque<String> {
        &self.items
    }

    /// Record `text` with its offered `mime_types`. Returns `true` if the
    /// history changed. Preserves exact text (newlines, emoji, kaomoji).
    pub fn record(&mut self, text: &str, mime_types: &[&str]) -> bool {
        if self.paused
            || text.is_empty()
            || text.len() > MAX_CLIPBOARD_ITEM_BYTES
            || preferred_text_mime_with_policy(mime_types, self.exclude_password_hints).is_none()
        {
            return false;
        }
        if let Some(pos) = self.items.iter().position(|existing| existing == text) {
            if pos == 0 {
                return false;
            }
            let existing = self.items.remove(pos).expect("index came from position");
            self.items.push_front(existing);
            return true;
        }
        self.items.push_front(text.to_owned());
        while self.items.len() > self.max_items {
            self.items.pop_back();
        }
        true
    }

    /// Record plain UTF-8 text (convenience wrapper for tests and callers that
    /// already verified the MIME list and password hints).
    pub fn record_text(&mut self, text: &str) -> bool {
        self.record(text, &["text/plain;charset=utf-8"])
    }

    /// Items matching `query` (Unicode case-insensitive substring), preserving
    /// their index in the full history so deletion targets the right entry.
    pub fn filtered(&self, query: &str) -> Vec<(usize, &str)> {
        if query.is_empty() {
            return self
                .items
                .iter()
                .enumerate()
                .map(|(i, s)| (i, s.as_str()))
                .collect();
        }
        let needle = query.to_lowercase();
        self.items
            .iter()
            .enumerate()
            .filter(|(_, s)| s.to_lowercase().contains(&needle))
            .map(|(i, s)| (i, s.as_str()))
            .collect()
    }

    /// Delete the entry at `index` (from newest = 0).
    pub fn delete(&mut self, index: usize) -> Option<String> {
        self.items.remove(index)
    }

    /// Clear every entry from memory.
    pub fn clear(&mut self) {
        self.items.clear();
    }
}

/// Format a clipboard entry for a single-line popup row without mutating the
/// stored text returned on paste. Line breaks become `↵` and tabs become spaces.
pub fn preview_row(text: &str, max_chars: usize) -> String {
    let mut out = String::new();
    let mut count = 0usize;
    let mut chars = text.chars().peekable();
    let mut truncated = false;
    while let Some(ch) = chars.next() {
        let display = match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    let _ = chars.next();
                }
                '↵'
            }
            '\n' => '↵',
            '\t' => ' ',
            other => other,
        };
        if count == max_chars {
            truncated = true;
            break;
        }
        out.push(display);
        count += 1;
    }
    if truncated {
        out.push('…');
    }
    out
}

/// Outcome of a user action inside [`ClipboardPopup`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PopupAction {
    /// Nothing changed.
    None,
    /// Popup state changed; redraw.
    Updated,
    /// Close the popup without pasting.
    Closed,
    /// Close the popup and commit this exact clipboard entry once.
    Paste(String),
}

/// Popup state machine separating typing in the target field, searching inside
/// the popup, and selecting a match (DESIGN.md 5.4).
#[derive(Debug, Default)]
pub struct ClipboardPopup {
    open: bool,
    query: String,
    /// Active IME preedit text inside the popup search field, never leaked to
    /// the target application.
    composing: String,
    selected: usize,
}

impl ClipboardPopup {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn composing(&self) -> &str {
        &self.composing
    }

    pub fn is_search_composing(&self) -> bool {
        !self.composing.is_empty()
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn open(&mut self) {
        self.open = true;
        self.query.clear();
        self.composing.clear();
        self.selected = 0;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.query.clear();
        self.composing.clear();
        self.selected = 0;
    }

    /// Update search query text produced by an IME (or plain character input).
    pub fn apply_search_composition(&mut self, commit: &str, preedit: &str) {
        if !commit.is_empty() {
            self.query.push_str(commit);
            self.selected = 0;
        }
        self.composing.clear();
        self.composing.push_str(preedit);
    }

    pub fn push_search_text(&mut self, text: &str) {
        if !text.is_empty() {
            self.query.push_str(text);
            self.selected = 0;
        }
    }

    pub fn backspace_search(&mut self) -> PopupAction {
        if !self.open || self.query.pop().is_none() {
            return PopupAction::None;
        }
        self.selected = 0;
        PopupAction::Updated
    }

    pub fn move_selection(&mut self, delta: isize, history: &ClipboardHistory) -> PopupAction {
        if !self.open {
            return PopupAction::None;
        }
        let matches = history.filtered(&self.query);
        if matches.is_empty() {
            self.selected = 0;
            return PopupAction::None;
        }
        let len = matches.len() as isize;
        let current = self.selected.min(matches.len() - 1) as isize;
        let next = (current + delta).rem_euclid(len) as usize;
        if next == self.selected {
            PopupAction::None
        } else {
            self.selected = next;
            PopupAction::Updated
        }
    }

    pub fn clamp_selection(&mut self, history: &ClipboardHistory) {
        let len = history.filtered(&self.query).len();
        if len == 0 {
            self.selected = 0;
        } else if self.selected >= len {
            self.selected = len - 1;
        }
    }

    /// Handle Enter inside the popup: if search text is currently being
    /// composed, callers must commit that composition first so one Enter never
    /// also pastes an item.
    pub fn confirm(&mut self, history: &ClipboardHistory) -> PopupAction {
        if !self.open {
            return PopupAction::None;
        }
        if !self.composing.is_empty() {
            self.query.push_str(&self.composing);
            self.composing.clear();
            self.selected = 0;
            return PopupAction::Updated;
        }
        let matches = history.filtered(&self.query);
        let Some((_, text)) = matches.get(self.selected.min(matches.len().saturating_sub(1)))
        else {
            return PopupAction::None;
        };
        let chosen = (*text).to_owned();
        self.close();
        PopupAction::Paste(chosen)
    }

    /// Handle Escape predictably: cancel active search composition, else clear
    /// non-empty search query, else close the popup.
    pub fn escape(&mut self) -> PopupAction {
        if !self.open {
            return PopupAction::None;
        }
        if !self.composing.is_empty() {
            self.composing.clear();
            return PopupAction::Updated;
        }
        if !self.query.is_empty() {
            self.query.clear();
            self.selected = 0;
            return PopupAction::Updated;
        }
        self.close();
        PopupAction::Closed
    }

    /// Delete the currently selected match from `history`.
    pub fn delete_selected(&mut self, history: &mut ClipboardHistory) -> PopupAction {
        if !self.open {
            return PopupAction::None;
        }
        let index = {
            let matches = history.filtered(&self.query);
            let Some(&(idx, _)) = matches.get(self.selected.min(matches.len().saturating_sub(1)))
            else {
                return PopupAction::None;
            };
            idx
        };
        history.delete(index);
        self.clamp_selection(history);
        PopupAction::Updated
    }
}

/// Localized labels for the clipboard popup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipboardStrings {
    pub title: &'static str,
    pub empty: &'static str,
    pub no_match: &'static str,
    pub paused: &'static str,
    pub footer: &'static str,
}

impl ClipboardStrings {
    pub fn for_locale(locale: &str) -> Self {
        let lower = locale.to_ascii_lowercase();
        if lower.starts_with("ko") {
            Self {
                title: "클립보드 기록",
                empty: "복사한 텍스트가 여기에 표시됩니다",
                no_match: "다른 검색어로 찾아보세요",
                paused: "일시정지됨",
                footer: "↑↓ 이동 · Enter 붙여넣기 · Del 삭제 · Esc 닫기",
            }
        } else if lower.starts_with("ja") {
            Self {
                title: "クリップボード履歴",
                empty: "コピーしたテキストがここに表示されます",
                no_match: "別の検索語で試してください",
                paused: "一時停止中",
                footer: "↑↓ 移動 · Enter 貼り付け · Del 削除 · Esc 閉じる",
            }
        } else if lower.contains("hant") || lower.starts_with("zh-tw") || lower.starts_with("zh-hk")
        {
            Self {
                title: "剪貼簿紀錄",
                empty: "複製的文字會顯示在這裡",
                no_match: "請改用其他關鍵字搜尋",
                paused: "已暫停",
                footer: "↑↓ 移動 · Enter 貼上 · Del 刪除 · Esc 關閉",
            }
        } else if lower.starts_with("zh") {
            Self {
                title: "剪贴板记录",
                empty: "复制的文本会显示在这里",
                no_match: "请换个关键词搜索",
                paused: "已暂停",
                footer: "↑↓ 移动 · Enter 粘贴 · Del 删除 · Esc 关闭",
            }
        } else {
            Self {
                title: "Clipboard history",
                empty: "Copied text will appear here",
                no_match: "Try a different search",
                paused: "Paused",
                footer: "↑↓ Move · Enter Paste · Del Delete · Esc Close",
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excludes_password_hints_and_non_text_mimes() {
        let mut h = ClipboardHistory::new();
        assert!(!h.record(
            "secret",
            &["text/plain;charset=utf-8", "x-kde-passwordManagerHint"]
        ));
        assert!(!h.record("secret2", &["text/plain", "X-KDE-PASSWORDMANAGERHINT"]));
        assert!(!h.record(
            "concealed",
            &["text/plain", "application/x-nspasteboard-concealed-type"]
        ));
        assert!(!h.record("png bytes", &["image/png"]));
        assert!(!h.record("", &["text/plain"]));
        assert!(h.is_empty());

        assert_eq!(
            preferred_text_mime(&["text/html", "text/plain;charset=utf-8", "text/plain"]),
            Some("text/plain;charset=utf-8")
        );
        assert_eq!(
            preferred_text_mime(&["text/plain", "x-kde-passwordManagerHint"]),
            None
        );
        assert_eq!(preferred_text_mime(&["image/png"]), None);
    }

    #[test]
    fn dedupes_to_front_caps_at_50_and_preserves_exact_text() {
        let mut h = ClipboardHistory::new();
        let multiline = "첫 줄\r\n둘째 줄 (╯°□°）╯︵ ┻━┻\n👨‍👩‍👧‍👦";
        assert!(h.record_text(multiline));
        assert!(h.record_text("second"));
        assert!(h.record_text(multiline));
        assert_eq!(h.len(), 2);
        assert_eq!(h.items()[0], multiline);
        assert_eq!(h.items()[1], "second");
        assert!(!h.record_text(multiline));

        for i in 0..60 {
            h.record_text(&format!("item-{i}"));
        }
        assert_eq!(h.len(), MAX_CLIPBOARD_ITEMS);
        assert_eq!(h.items()[0], "item-59");
        assert_eq!(h.items()[MAX_CLIPBOARD_ITEMS - 1], "item-10");
    }

    #[test]
    fn pause_delete_clear_and_search_work() {
        let mut h = ClipboardHistory::new();
        h.record_text("Alpha");
        h.record_text("Beta");
        assert!(h.toggle_paused());
        assert!(!h.record_text("Ignored"));
        assert_eq!(h.len(), 2);
        assert!(!h.toggle_paused());
        assert!(h.record_text("한글 메모"));

        let matches = h.filtered("alp");
        assert_eq!(matches, vec![(2, "Alpha")]);
        assert_eq!(h.filtered("한글"), vec![(0, "한글 메모")]);

        assert_eq!(h.delete(2), Some("Alpha".to_owned()));
        assert_eq!(h.len(), 2);
        h.clear();
        assert!(h.is_empty());
    }

    #[test]
    fn popup_separates_composition_search_selection_and_escape() {
        let mut h = ClipboardHistory::new();
        h.record_text("line1\nline2");
        h.record_text("hello world");

        let mut popup = ClipboardPopup::new();
        popup.open();
        assert!(popup.is_open());

        popup.apply_search_composition("", "hel");
        assert_eq!(
            popup.confirm(&h),
            PopupAction::Updated,
            "Enter commits search composition before pasting"
        );
        assert_eq!(popup.query(), "hel");
        assert!(popup.is_open());

        assert_eq!(
            popup.confirm(&h),
            PopupAction::Paste("hello world".to_owned())
        );
        assert!(!popup.is_open());

        popup.open();
        popup.push_search_text("line");
        assert_eq!(popup.escape(), PopupAction::Updated);
        assert_eq!(popup.query(), "");
        assert!(popup.is_open());
        assert_eq!(popup.escape(), PopupAction::Closed);
        assert!(!popup.is_open());

        popup.open();
        assert_eq!(popup.move_selection(1, &h), PopupAction::Updated);
        assert_eq!(popup.delete_selected(&mut h), PopupAction::Updated);
        assert_eq!(h.len(), 1);
        assert_eq!(h.items()[0], "hello world");

        assert_eq!(preview_row("a\r\nb\tc", 10), "a↵b c");
        assert_eq!(preview_row("abcdef", 3), "abc…");
    }

    #[test]
    fn clipboard_strings_include_documented_korean_guidance() {
        let ko = ClipboardStrings::for_locale("ko_KR.UTF-8");
        assert_eq!(ko.empty, "복사한 텍스트가 여기에 표시됩니다");
        assert_eq!(ko.no_match, "다른 검색어로 찾아보세요");
        let en = ClipboardStrings::for_locale("en_US.UTF-8");
        assert_eq!(en.empty, "Copied text will appear here");
    }

    #[test]
    fn max_items_trims_and_password_hint_policy_is_configurable() {
        let mut h = ClipboardHistory::new();
        for i in 0..15 {
            h.record_text(&format!("entry-{i}"));
        }
        assert_eq!(h.len(), 15);
        h.set_max_items(10);
        assert_eq!(h.max_items(), 10);
        assert_eq!(h.len(), 10);
        assert_eq!(h.items()[0], "entry-14");
        assert_eq!(h.items()[9], "entry-5");

        let mimes = ["text/plain;charset=utf-8", "x-kde-passwordManagerHint"];
        assert!(!h.record("secret", &mimes));
        h.set_exclude_password_hints(false);
        assert!(h.record("secret", &mimes));
        assert_eq!(h.items()[0], "secret");
    }
}
