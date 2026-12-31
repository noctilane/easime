//! Checks whether installed Linux fonts cover what each language shows (`한`,
//! `あ`, and a character only that Chinese script has) using `fc-list`. If `fc-list` is unavailable or fails, returns an empty list
//! so the settings window never shows a false warning.

use std::process::Command;

/// Returns a comma-separated list of the languages, named as in the settings
/// file, that no installed font can show.
pub fn missing_languages() -> String {
    let mut missing = Vec::new();
    for (code, codepoint) in [
        ("korean", "d55c"),
        ("japanese", "3042"),
        // 们 and 們: a Japanese or Korean font has 中 but not these, and would
        // hide that the script's own font is missing.
        ("chinese_simplified", "4eec"),
        ("chinese_traditional", "5011"),
    ] {
        if has_glyph(codepoint) == Some(false) {
            missing.push(code);
        }
    }
    missing.join(",")
}

/// Returns `Some(true)` if fontconfig lists a font covering `hex_codepoint`,
/// `Some(false)` if fontconfig succeeds with empty output, or `None` when
/// `fc-list` cannot be run or fails.
fn has_glyph(hex_codepoint: &str) -> Option<bool> {
    let output = Command::new("fc-list")
        .arg(format!(":charset={hex_codepoint}"))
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
