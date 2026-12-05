//! Text encoding shared by the content stream, the outline and the info
//! dictionary.
//!
//! The writer uses the non-embedded base-14 Helvetica family with
//! `WinAnsiEncoding`, so every string has to be reduced to that code page:
//! Latin-1 and the typographic punctuation editors produce map to their WinAnsi
//! slots, and a character without a glyph degrades to `?` instead of corrupting
//! the byte stream (documented limitation — font embedding is future work).

/// WinAnsi code for a character Helvetica can render without a font embed.
pub fn win_ansi_code(ch: char) -> Option<u8> {
    let code = ch as u32;
    match ch {
        '\u{2013}' => Some(0x96), // en dash
        '\u{2014}' => Some(0x97), // em dash
        '\u{2018}' => Some(0x91),
        '\u{2019}' => Some(0x92),
        '\u{201C}' => Some(0x93),
        '\u{201D}' => Some(0x94),
        '\u{2022}' => Some(0x95), // bullet
        '\u{2026}' => Some(0x85), // ellipsis
        '\u{00A0}' => Some(0x20), // non-breaking space
        _ if (0x20..=0x7E).contains(&code) => Some(code as u8),
        _ if (0xA0..=0xFF).contains(&code) => Some(code as u8),
        _ => None,
    }
}

/// Escapes a string for a PDF literal (`( … )`), reducing it to WinAnsi.
pub fn pdf_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            _ => match win_ansi_code(ch) {
                Some(byte) if (0x20..=0x7E).contains(&(byte as u32)) => out.push(byte as char),
                Some(byte) => out.push_str(&format!("\\{byte:03o}")),
                None => out.push('?'),
            },
        }
    }
    out
}

/// Escapes a string for a PDF *name* (`/Name`), keeping only safe characters.
pub fn pdf_name(text: &str) -> String {
    text.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '+') {
                ch
            } else {
                '#'
            }
        })
        .collect()
}

/// Approximate Helvetica advance width in PDF points.
///
/// Exact metrics are unnecessary: the value decides wrapping and column
/// alignment only, never the glyph positions inside a line.
pub fn measure(text: &str, size: f32, bold: bool, mono: bool) -> f32 {
    let per_char = if mono {
        0.6
    } else if bold {
        0.54
    } else {
        0.5
    };
    text.chars().count() as f32 * size * per_char
}
