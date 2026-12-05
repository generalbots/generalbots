//! Text runs and cell formatting for the PDF content stream.

/// Longest cell text rendered; longer values are truncated with an ellipsis.
const MAX_CELL_CHARS: usize = 16;

/// One positioned text run: `x y Tm (escaped) Tj`.
pub(super) fn text_cmd(x: f32, y: f32, text: &str) -> String {
    format!("1 0 0 1 {x:.1} {y:.1} Tm ({}) Tj\n", escape_text(text))
}

/// One positioned text run that selects its own size, so a report page can
/// mix a title, a repeat band and body rows in one content stream (#3200).
pub(super) fn sized_text_cmd(x: f32, y: f32, size: f32, text: &str) -> String {
    format!(
        "/F1 {size:.1} Tf 1 0 0 1 {x:.1} {y:.1} Tm ({}) Tj\n",
        escape_text(text)
    )
}

/// Like [`sized_text_cmd`], drawn with the bold base font.
pub(super) fn bold_text_cmd(x: f32, y: f32, size: f32, text: &str) -> String {
    format!(
        "/F2 {size:.1} Tf 1 0 0 1 {x:.1} {y:.1} Tm ({}) Tj\n",
        escape_text(text)
    )
}

/// Approximate Helvetica advance width in points at `size` (0.52 em/char).
pub(super) fn text_width(text: &str, size: f32) -> f32 {
    text.chars().count() as f32 * size * 0.52
}

/// Clips `text` to `width` points at `size`. A clipped run ends in `..` so the
/// reader sees the value is truncated; a run that fits is returned unchanged.
pub(super) fn fit_text(text: &str, size: f32, width: f32) -> String {
    if size <= 0.0 || width <= 0.0 {
        return String::new();
    }
    let max_chars = (width / (size * 0.52)).floor() as usize;
    if max_chars == 0 {
        return String::new();
    }
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    if max_chars <= 2 {
        return text.chars().take(max_chars).collect();
    }
    let mut clipped: String = text.chars().take(max_chars - 2).collect();
    clipped.push_str("..");
    clipped
}

/// A text run rotated 45° around its start point, used for the watermark.
/// The `Tm` operands are the rotation matrix (unit scale), so the glyph size
/// still comes from `Tf`.
pub(super) fn rotated_text_cmd(x: f32, y: f32, text: &str) -> String {
    const DIAGONAL: f32 = 0.707_106_77;
    format!(
        "{DIAGONAL:.4} {DIAGONAL:.4} -{DIAGONAL:.4} {DIAGONAL:.4} {x:.1} {y:.1} Tm ({}) Tj\n",
        escape_text(text)
    )
}

/// Escapes PDF string specials and replaces characters outside WinAnsi.
fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for ch in text.chars() {
        match ch {
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            '\\' => out.push_str("\\\\"),
            ch if (' '..='~').contains(&ch) => out.push(ch),
            _ => out.push('?'),
        }
    }
    out
}

/// Zero-based column index to spreadsheet letters (`0 -> A`, `27 -> AB`).
pub(super) fn column_letter(col: u32) -> String {
    if col > 16_383 {
        return "?".to_string();
    }
    let mut name = String::new();
    let mut n = col + 1;
    while n > 0 {
        let rem = (n - 1) % 26;
        name.insert(0, (b'A' + rem as u8) as char);
        n = (n - 1) / 26;
    }
    name
}

/// Truncates long values to keep a page legible.
pub(super) fn cell_to_text(value: &str) -> String {
    if value.chars().count() <= MAX_CELL_CHARS {
        return value.to_string();
    }
    let truncated: String = value.chars().take(MAX_CELL_CHARS - 1).collect();
    format!("{truncated}…")
}

pub(super) fn parse_key(key: &str) -> Option<(u32, u32)> {
    let (row, col) = key.split_once(',')?;
    Some((row.parse().ok()?, col.parse().ok()?))
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;
