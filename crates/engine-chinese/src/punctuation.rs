//! The marks Chinese is written with, on the keys of a US keyboard.

use crate::Script;

/// Turns ASCII marks into Chinese ones, opening and closing quotes in turn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Marks {
    double_open: bool,
    single_open: bool,
}

impl Marks {
    /// The mark for `c`, or `None` if Chinese has no other one for it.
    ///
    /// Taiwan's square brackets as quotes are on the bracket keys, as in
    /// other traditional input methods.
    pub fn of(&mut self, c: char, script: Script) -> Option<&'static str> {
        let traditional = script == Script::Traditional;
        Some(match c {
            ',' => "，",
            '.' => "。",
            '?' => "？",
            '!' => "！",
            ':' => "：",
            ';' => "；",
            '\\' => "、",
            '(' => "（",
            ')' => "）",
            '<' => "《",
            '>' => "》",
            '^' => "……",
            '_' => "——",
            '~' => "～",
            '[' if traditional => "「",
            ']' if traditional => "」",
            '{' if traditional => "『",
            '}' if traditional => "』",
            '[' => "【",
            ']' => "】",
            '$' if !traditional => "￥",
            // Between the parts of a foreign name. Taiwan writes it wider.
            '`' if traditional => "‧",
            '`' => "·",
            '"' => {
                self.double_open = !self.double_open;
                if self.double_open { "“" } else { "”" }
            }
            '\'' => {
                self.single_open = !self.single_open;
                if self.single_open { "‘" } else { "’" }
            }
            _ => return None,
        })
    }

    /// Whether [`Marks::of`] has a mark for `c`.
    pub fn has(self, c: char, script: Script) -> bool {
        let mut copy = self;
        copy.of(c, script).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_open_and_close_in_turn() {
        let mut marks = Marks::default();
        let mut typed = |c| marks.of(c, Script::Simplified).unwrap();
        assert_eq!(
            [typed('"'), typed('\''), typed('\''), typed('"')],
            ["“", "‘", "’", "”"]
        );
        assert_eq!(typed('"'), "“");
    }

    #[test]
    fn brackets_and_money_differ_by_script() {
        let mut marks = Marks::default();
        assert_eq!(marks.of('[', Script::Simplified), Some("【"));
        assert_eq!(marks.of('[', Script::Traditional), Some("「"));
        assert_eq!(marks.of('$', Script::Simplified), Some("￥"));
        assert_eq!(marks.of('$', Script::Traditional), None);
        assert_eq!(marks.of('`', Script::Simplified), Some("·"));
        assert_eq!(marks.of('`', Script::Traditional), Some("‧"));
        assert!(!marks.has('@', Script::Simplified) && !marks.has('a', Script::Simplified));
    }
}
