//! What a candidate window shows, the same as the Linux window
//! (`frontend-wayland/src/candidate.rs`): the reading at the top, the page of
//! candidates numbered 1 to 9 with the chosen one marked (by a sign as well as
//! a colour), and at the bottom the page and the keys. The Windows window draws
//! this ([`crate::candidate`]); applications that draw candidates themselves
//! get the same list.

use ime_core::CandidateList;

/// One line of the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Zero-based index into the [`CandidateList`].
    pub index: usize,
    /// What to press to choose it, 1 to 9 on every page.
    pub number: usize,
    pub text: String,
    /// The meaning of a Korean Hanja, if any.
    pub annotation: Option<String>,
    pub selected: bool,
}

impl Row {
    /// The number, with a sign when this is the chosen candidate.
    pub fn label(&self) -> String {
        if self.selected {
            format!("> {}", self.number)
        } else {
            format!("  {}", self.number)
        }
    }
}

/// The page of candidates that holds the chosen one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// What is being converted.
    pub reading: String,
    pub rows: Vec<Row>,
    /// Optional one-time notice shown above the key hint line.
    pub notice: Option<String>,
    /// The page and the keys.
    pub footer: String,
}

/// The page to show for `list`, or `None` if there is nothing to choose.
/// `composition` is what the document shows: the reading when the list does
/// not give one (Korean Hanja converts the syllable being composed).
pub fn page(list: &CandidateList, composition: &str) -> Option<Page> {
    page_with_notice(list, composition, None)
}

/// Like [`page`], attaching an optional one-time `notice` line.
pub fn page_with_notice(
    list: &CandidateList,
    composition: &str,
    notice: Option<String>,
) -> Option<Page> {
    if list.items.is_empty() || list.selected >= list.items.len() {
        return None;
    }
    let reading = if list.reading.is_empty() {
        composition.to_owned()
    } else {
        list.reading.clone()
    };
    let rows = (list.page_start()..list.page_end())
        .enumerate()
        .map(|(row, index)| Row {
            index,
            number: row + 1,
            text: list.items[index].clone(),
            annotation: list
                .annotations
                .get(index)
                .filter(|annotation| !annotation.is_empty())
                .cloned(),
            selected: index == list.selected,
        })
        .collect();
    let footer = format!(
        "{}/{}  PgUp/PgDn  1-{}/Enter  Esc",
        list.page_number(),
        list.page_count(),
        list.page_size()
    );
    Some(Page {
        reading,
        rows,
        notice,
        footer,
    })
}

/// The row on the current page at client `y` coordinate, given `header_height`
/// and `row_height` in pixels (`row_count` rows below the header).
pub fn row_at(y: i32, header_height: i32, row_height: i32, row_count: usize) -> Option<usize> {
    if row_height <= 0 || row_count == 0 || y < header_height {
        return None;
    }
    let row = ((y - header_height) / row_height) as usize;
    (row < row_count).then_some(row)
}

/// Where each page of `list` starts: what an application that draws the
/// candidates itself is told, so its pages are the ones the number keys pick
/// from.
pub fn page_starts(list: &CandidateList) -> Vec<u32> {
    (0..list.items.len())
        .step_by(list.page_size())
        .map(|start| start as u32)
        .collect()
}

/// The page holding the chosen candidate, counted from 0.
pub fn current_page(list: &CandidateList) -> u32 {
    (list.page_number() - 1) as u32
}

/// What changed between two lists, as an application that draws the
/// candidates itself is told (it redraws only that).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Changes {
    pub count: bool,
    pub strings: bool,
    pub selection: bool,
    /// The page holding the chosen candidate.
    pub page: bool,
    /// Where the pages start.
    pub pages: bool,
}

impl Changes {
    /// A new list: everything is new.
    pub const ALL: Changes = Changes {
        count: true,
        strings: true,
        selection: true,
        page: true,
        pages: true,
    };

    pub fn any(&self) -> bool {
        *self != Changes::default()
    }
}

/// What changed from `before` to `after`.
pub fn changes(before: &CandidateList, after: &CandidateList) -> Changes {
    Changes {
        count: before.items.len() != after.items.len(),
        strings: before.items != after.items,
        selection: before.selected != after.selected,
        page: current_page(before) != current_page(after),
        pages: page_starts(before) != page_starts(after),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applications_get_the_same_pages_of_nine() {
        assert_eq!(page_starts(&list(20, 0)), [0, 9, 18]);
        assert_eq!(page_starts(&list(9, 0)), [0]);
        assert_eq!(page_starts(&list(0, 0)), Vec::<u32>::new());
        assert_eq!(current_page(&list(20, 8)), 0);
        assert_eq!(current_page(&list(20, 9)), 1);
        assert_eq!(current_page(&list(20, 19)), 2);
    }

    #[test]
    fn custom_page_size_updates_page_starts_and_footer_range() {
        let mut custom = list(12, 5);
        custom.page_size = 5;
        assert_eq!(page_starts(&custom), [0, 5, 10]);
        assert_eq!(current_page(&custom), 1);
        let p = page(&custom, "候補6").unwrap();
        assert_eq!(p.rows.len(), 5);
        assert_eq!(p.footer, "2/3  PgUp/PgDn  1-5/Enter  Esc");
    }

    #[test]
    fn only_what_changed_is_reported() {
        let first = list(12, 0);
        assert!(!changes(&first, &first).any());
        assert_eq!(
            changes(&first, &list(12, 1)),
            Changes {
                selection: true,
                ..Changes::default()
            },
            "the next candidate on the same page"
        );
        assert_eq!(
            changes(&first, &list(12, 9)),
            Changes {
                selection: true,
                page: true,
                ..Changes::default()
            },
            "the next page"
        );
        let other = changes(&first, &list(3, 0));
        assert!(other.count && other.strings && other.pages);
        assert!(!other.selection && !other.page);
        assert!(Changes::ALL.any());
    }

    fn list(count: usize, selected: usize) -> CandidateList {
        CandidateList {
            items: (1..=count).map(|n| format!("候補{n}")).collect(),
            selected,
            annotations: Vec::new(),
            reading: "こうほ".into(),
            ..CandidateList::default()
        }
    }

    #[test]
    fn the_page_of_the_chosen_candidate_is_numbered_from_one() {
        let page = page(&list(12, 10), "候補11").unwrap();
        assert_eq!(page.reading, "こうほ");
        let texts: Vec<&str> = page.rows.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(texts, ["候補10", "候補11", "候補12"]);
        assert_eq!(page.rows[0].number, 1);
        assert_eq!(page.rows[1].label(), "> 2", "the chosen one is marked");
        assert_eq!(page.rows[0].label(), "  1");
        assert_eq!(page.footer, "2/2  PgUp/PgDn  1-9/Enter  Esc");
    }

    #[test]
    fn korean_hanja_show_the_syllable_and_the_meanings() {
        let hanja = CandidateList {
            items: vec!["韓".into(), "漢".into()],
            selected: 0,
            annotations: vec!["나라 이름 한".into(), String::new()],
            reading: String::new(),
            ..CandidateList::default()
        };
        let page = page(&hanja, "한").unwrap();
        assert_eq!(page.reading, "한");
        assert_eq!(page.rows[0].annotation.as_deref(), Some("나라 이름 한"));
        assert_eq!(
            page.rows[1].annotation, None,
            "an empty meaning is no meaning"
        );
        assert_eq!(page.footer, "1/1  PgUp/PgDn  1-9/Enter  Esc");
    }

    #[test]
    fn nothing_to_choose_shows_no_page() {
        assert_eq!(page(&list(0, 0), ""), None);
        assert_eq!(page(&list(2, 5), ""), None);
    }

    #[test]
    fn page_rows_preserve_zero_based_candidate_index() {
        let p1 = page(&list(12, 2), "").unwrap();
        assert_eq!(p1.rows[0].index, 0);
        assert_eq!(p1.rows[0].number, 1);
        assert_eq!(p1.rows[8].index, 8);
        assert_eq!(p1.rows[8].number, 9);

        let p2 = page(&list(12, 10), "").unwrap();
        let indices: Vec<(usize, usize)> =
            p2.rows.iter().map(|row| (row.index, row.number)).collect();
        assert_eq!(indices, [(9, 1), (10, 2), (11, 3)]);
    }

    #[test]
    fn row_at_maps_y_within_header_rows_and_footer() {
        assert_eq!(row_at(-1, 26, 28, 3), None);
        assert_eq!(row_at(0, 26, 28, 3), None);
        assert_eq!(row_at(25, 26, 28, 3), None);
        assert_eq!(row_at(26, 26, 28, 3), Some(0));
        assert_eq!(row_at(53, 26, 28, 3), Some(0));
        assert_eq!(row_at(54, 26, 28, 3), Some(1));
        assert_eq!(row_at(82, 26, 28, 3), Some(2));
        assert_eq!(row_at(109, 26, 28, 3), Some(2));
        assert_eq!(row_at(110, 26, 28, 3), None);
        assert_eq!(row_at(30, 26, 0, 3), None);
        assert_eq!(row_at(30, 26, 28, 0), None);
    }

    #[test]
    fn page_with_notice_keeps_rows_and_footer_intact() {
        let p = page_with_notice(&list(3, 1), "", Some("No dictionary".into())).unwrap();
        assert_eq!(p.rows.len(), 3);
        assert_eq!(p.notice.as_deref(), Some("No dictionary"));
        assert_eq!(p.footer, "1/1  PgUp/PgDn  1-9/Enter  Esc");
        assert_eq!(page(&list(3, 1), "").unwrap().notice, None);
    }
}
