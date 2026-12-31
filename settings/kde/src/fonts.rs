//! Checks whether installed Linux fonts cover what each language shows, using
//! `fc-list`. If `fc-list` is unavailable or fails, returns an empty list so the
//! settings window never shows a false warning.

use std::process::Command;

/// Returns a comma-separated list of the languages, named as in the settings
/// file, that no installed font can show.
pub fn missing_languages() -> String {
    let mut missing = Vec::new();
    for (code, pattern) in [
        // 한 and あ: only fonts for the language have them.
        ("korean", ":charset=d55c"),
        ("japanese", ":charset=3042"),
        // No one character tells: Japanese fonts have 們 and still lack 說.
        // Fontconfig knows what a font needs for the language.
        ("chinese_simplified", ":lang=zh-cn"),
        ("chinese_traditional", ":lang=zh-tw"),
    ] {
        if has_font(pattern) == Some(false) {
            missing.push(code);
        }
    }
    missing.join(",")
}

/// Returns `Some(true)` if fontconfig lists a font that matches `pattern`,
/// `Some(false)` if fontconfig succeeds with empty output, or `None` when
/// `fc-list` cannot be run or fails.
fn has_font(pattern: &str) -> Option<bool> {
    let output = Command::new("fc-list")
        .arg(pattern)
        .arg("--format=%{family}\n")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    Some(parse_has_font(&text))
}

fn parse_has_font(output: &str) -> bool {
    output.lines().any(|line| !line.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_has_font_detects_non_empty_family_lines() {
        assert!(!parse_has_font(""));
        assert!(!parse_has_font("   \n\t\n"));
        assert!(parse_has_font("Noto Sans CJK KR\n"));
        assert!(parse_has_font("\nNoto Sans CJK JP\n"));
    }
}
