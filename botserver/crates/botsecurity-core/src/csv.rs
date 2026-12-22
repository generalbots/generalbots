//! Spreadsheet-facing CSV exports. Apply this policy to untrusted text
//! cells before encoding them. Typed numeric cells keep their numeric type.

use std::borrow::Cow;

/// Preserve the original text, prefixing a literal marker when a spreadsheet
/// may interpret the first meaningful character as a formula operator.
/// Call this before passing a field to an existing CSV writer.
pub fn spreadsheet_text(value: &str) -> Cow<'_, str> {
    let visible = value.trim_start_matches(|c: char| {
        c.is_whitespace() || c.is_control() || matches!(c, '\u{feff}' | '\u{200b}')
    });
    if visible.starts_with(['=', '+', '-', '@', '＝', '＋', '－', '＠']) {
        Cow::Owned(format!("'{value}"))
    } else {
        Cow::Borrowed(value)
    }
}

/// Encode a complete text field for a manually assembled comma-separated
/// record. Quoting by itself does not make formula-looking text literal.
pub fn csv_text_field(value: &str) -> String {
    let text = spreadsheet_text(value);
    if text.contains([',', '"', '\n', '\r', '\t', ';']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formula_markers_are_literal_even_after_invisible_prefixes() {
        for value in [
            "=1",
            "+1",
            "-1",
            "@label",
            "  =1",
            "\t=1",
            "\u{feff}＋1",
            "\u{200b}＠x",
        ] {
            let safe = spreadsheet_text(value);
            assert_eq!(safe, format!("'{value}"));
            assert_eq!(spreadsheet_text(&safe), safe);
        }
    }

    #[test]
    fn quotes_delimiters_and_line_breaks_stay_inside_the_cell() {
        assert_eq!(csv_text_field("=1,2"), "\"'=1,2\"");
        assert_eq!(csv_text_field("a\"b\rc"), "\"a\"\"b\rc\"");
        assert_eq!(csv_text_field("a;b"), "\"a;b\"");
        assert_eq!(csv_text_field("Olá - 123"), "Olá - 123");
        assert_eq!(csv_text_field(""), "");
    }
}
