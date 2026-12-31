//! Checks whether installed Linux fonts cover the indicator glyphs (`한`, `あ`, `中`)
//! using `fc-list`. If `fc-list` is unavailable or fails, returns an empty list
//! so the settings window never shows a false warning.

use std::process::Command;

/// Returns a comma-separated list of enabled-checkable languages whose primary
/// indicator glyph has no matching font (`"korean"`, `"japanese"`, `"chinese"`).
pub fn missing_languages() -> String {
    let mut missing = Vec::new();
    for (code, codepoint) in [
        ("korean", "d55c"),
        ("japanese", "3042"),
        ("chinese", "4e2d"),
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
