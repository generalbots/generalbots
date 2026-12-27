//! Clipboard HTML table parsing for paste (#787, #4836).
//!
//! Excel and Google Sheets put an HTML table flavour on the clipboard. This
//! module parses `<table><tr><td>/<th>` structure into a value grid, keeps
//! formulas, inline styles and number formats for Paste Special, and honours
//! colspan / rowspan spanning.

use std::collections::HashMap;

use crate::types::CellStyle;

/// A single parsed clipboard cell (HTML table flavor).
#[derive(Clone)]
pub struct HtmlCell {
    pub value: String,
    pub formula: Option<String>,
    pub format: Option<String>,
    pub style: Option<String>,
    pub colspan: usize,
    pub rowspan: usize,
}

/// Parses an HTML table fragment from the clipboard (Excel/Sheets flavor) into
/// a value grid. Handles `<table><tr><td>` structure, inline styles for the
/// `formats` Paste Special mode, and cells spanning via colspan/rowspan.
pub fn parse_html_table(html: &str) -> Vec<Vec<HtmlCell>> {
    let mut grid: Vec<Vec<HtmlCell>> = Vec::new();
    let mut pos = 0usize;
    let lower = html.to_ascii_lowercase();

    // `occupied` tracks columns still claimed by a rowspan from a previous row.
    let mut occupied: Vec<(usize, usize)> = Vec::new();

    while let Some(tr_start) = find_tag(&lower, "tr", pos) {
        let row_open_end = find_tag_close(&lower, tr_start);
        let row_close = find_tag(&lower, "/tr", row_open_end)
            .or_else(|| find_tag(&lower, "/table", row_open_end))
            .unwrap_or(lower.len());
        if row_close <= tr_start {
            break;
        }
        let mut out_row: Vec<HtmlCell> = Vec::new();
        let mut col = 0usize;
        let mut cell_pos = row_open_end;

        while cell_pos < row_close {
            let next_td = find_tag(&lower, "td", cell_pos);
            let next_th = find_tag(&lower, "th", cell_pos);
            let cell_start = match (next_td, next_th) {
                (Some(td), Some(th)) => td.min(th),
                (Some(td), None) => td,
                (None, Some(th)) => th,
                (None, None) => break,
            };
            if cell_start >= row_close {
                break;
            }
            let cell_open_end = find_tag_close(&lower, cell_start);
            if cell_open_end <= cell_start {
                break;
            }
            let cell_close = [
                find_tag(&lower, "/td", cell_open_end),
                find_tag(&lower, "/th", cell_open_end),
            ]
            .into_iter()
            .flatten()
            .filter(|&c| c < row_close)
            .min()
            .unwrap_or(row_close);
            let content = extract_text(html, cell_open_end, cell_close);
            let attrs = extract_tag_attrs(html, &lower, cell_start);
            let formula = attrs
                .get("data-formula")
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
                .map(|value| if value.starts_with('=') { value } else { format!("={value}") });
            let format = attrs
                .get("data-format")
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
                .or_else(|| {
                    attrs
                        .get("style")
                        .and_then(|style| number_format_for(style))
                });
            let cell = HtmlCell {
                value: content,
                formula,
                format,
                style: attrs.get("style").cloned(),
                colspan: attrs
                    .get("colspan")
                    .and_then(|v| v.trim().parse().ok())
                    .unwrap_or(1)
                    .max(1),
                rowspan: attrs
                    .get("rowspan")
                    .and_then(|v| v.trim().parse().ok())
                    .unwrap_or(1)
                    .max(1),
            };

            while occupied.iter().any(|(c, _)| *c == col) {
                col += 1;
            }
            while out_row.len() < col + cell.colspan {
                out_row.push(HtmlCell {
                    value: String::new(),
                    formula: None,
                    format: None,
                    style: None,
                    colspan: 1,
                    rowspan: 1,
                });
            }
            if out_row.get(col).is_some() {
                out_row[col] = cell.clone();
            }
            if cell.rowspan > 1 {
                for c in col..col + cell.colspan {
                    occupied.push((c, cell.rowspan));
                }
            }
            col += cell.colspan;
            cell_pos = cell_open_end;
        }

        // Account for rowspans continuing into this row.
        for (_, span) in occupied.iter_mut() {
            *span = span.saturating_sub(1);
        }
        occupied.retain(|(_, span)| *span > 0);

        if !out_row.is_empty() {
            grid.push(out_row);
        }
        pos = find_tag_close(&lower, row_close);
    }

    grid
}

fn find_tag(haystack: &str, tag: &str, from: usize) -> Option<usize> {
    let needle = format!("<{tag}");
    let mut idx = from;
    while idx < haystack.len() {
        let rel = haystack[idx..].find(&needle)?;
        let abs = idx + rel;
        let boundary_ok = haystack[abs + needle.len()..]
            .chars()
            .next()
            .map(|c| matches!(c, '>' | ' ' | '/' | '\n' | '\t' | '\r'))
            .unwrap_or(true);
        if boundary_ok {
            return Some(abs);
        }
        idx = abs + needle.len();
    }
    None
}

fn find_tag_close(haystack: &str, tag_start: usize) -> usize {
    let rel = haystack[tag_start..].find('>').unwrap_or(0);
    tag_start + rel + 1
}

/// Reads attributes from the start tag while keeping quoted values (including
/// spaces in `style="font-weight: bold; color: red"`) intact and case folded
/// attribute names only.
fn extract_tag_attrs(original: &str, lower: &str, tag_start: usize) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let end = lower[tag_start..]
        .find('>')
        .map(|rel| tag_start + rel)
        .unwrap_or(lower.len());
    let tag_end = end.min(original.len());
    let bytes = original.as_bytes();
    let lower_bytes = lower.as_bytes();
    let mut i = tag_start;
    // Skip `<tag`.
    while i < tag_end && lower_bytes[i] != b' ' && lower_bytes[i] != b'\t' && lower_bytes[i] != b'\n' && lower_bytes[i] != b'\r' {
        i += 1;
    }
    while i < tag_end {
        while i < tag_end && (lower_bytes[i] as char).is_ascii_whitespace() {
            i += 1;
        }
        if i >= tag_end || lower_bytes[i] == b'/' {
            break;
        }
        let key_start = i;
        while i < tag_end && lower_bytes[i] != b'=' && !(lower_bytes[i] as char).is_ascii_whitespace() {
            i += 1;
        }
        let key = lower.get(key_start..i).unwrap_or("").trim().to_string();
        if key.is_empty() {
            i += 1;
            continue;
        }
        while i < tag_end && (lower_bytes[i] as char).is_ascii_whitespace() {
            i += 1;
        }
        if i >= tag_end || lower_bytes[i] != b'=' {
            out.insert(key, String::new());
            continue;
        }
        i += 1;
        while i < tag_end && (lower_bytes[i] as char).is_ascii_whitespace() {
            i += 1;
        }
        if i >= tag_end {
            break;
        }
        let value = if bytes[i] == b'"' || bytes[i] == b'\'' {
            let quote = bytes[i];
            i += 1;
            let value_start = i;
            while i < tag_end && bytes[i] != quote {
                i += 1;
            }
            let raw = original.get(value_start..i).unwrap_or("");
            if i < tag_end {
                i += 1;
            }
            decode_entities(raw)
        } else {
            let value_start = i;
            while i < tag_end && !(lower_bytes[i] as char).is_ascii_whitespace() {
                i += 1;
            }
            decode_entities(original.get(value_start..i).unwrap_or(""))
        };
        out.insert(key, value);
    }
    out
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find(';') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let entity = &after[..end];
        let decoded = match entity.to_ascii_lowercase().as_str() {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some(' '),
            other if other.starts_with("#x") => u32::from_str_radix(&other[2..], 16)
                .ok()
                .and_then(char::from_u32),
            other if other.starts_with('#') => other[1..]
                .parse::<u32>()
                .ok()
                .and_then(char::from_u32),
            _ => None,
        };
        if let Some(ch) = decoded {
            out.push(ch);
            rest = &after[end + 1..];
        } else {
            out.push('&');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

fn extract_text(html: &str, start: usize, end: usize) -> String {
    let slice = &html[start..end.min(html.len())];
    let mut out = String::new();
    let mut tag = String::new();
    let mut in_tag = false;
    for c in slice.chars() {
        match c {
            '<' => {
                in_tag = true;
                tag.clear();
            }
            '>' => {
                if tag.trim_start().to_ascii_lowercase().starts_with("br") {
                    out.push('\n');
                }
                in_tag = false;
                tag.clear();
            }
            _ if in_tag => tag.push(c),
            _ => out.push(c),
        }
    }
    let decoded = decode_entities(&out);
    decoded
        .split('\n')
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

/// Whether a Paste Special mode includes formatting. `values`/`formulas`
/// drop styling; `formats`/`all` and combinations containing formats copy it.
pub fn mode_includes_formats(mode: &str) -> bool {
    let lower = mode.to_ascii_lowercase();
    let mut any = false;
    for token in lower
        .split(|c: char| matches!(c, '+' | ',' | '&' | '|' | ' ' | '\t'))
        .filter(|token| !token.is_empty())
    {
        any = true;
        if matches!(
            token,
            "all" | "formats" | "format" | "formats_only" | "formats-only" | "formatting"
        ) {
            return true;
        }
    }
    !any
}

/// Translates an HTML inline style snippet into a cell style for the
/// `formats` Paste Special mode. Values and formulas modes drop styling
/// entirely.
pub fn style_for(style: Option<&str>, mode: &str) -> Option<CellStyle> {
    if !mode_includes_formats(mode) {
        return None;
    }
    let raw = style?.trim();
    if raw.is_empty() {
        return None;
    }
    let mut cell = CellStyle::default();
    let mut borders: Vec<String> = Vec::new();
    for declaration in raw.split(';') {
        let Some(colon) = declaration.find(':') else {
            continue;
        };
        let key = declaration[..colon].trim().to_ascii_lowercase();
        let value = declaration[colon + 1..]
            .trim()
            .trim_matches('"')
            .trim_matches('\'')
            .trim()
            .to_string();
        if value.is_empty() || value.eq_ignore_ascii_case("inherit") {
            continue;
        }
        match key.as_str() {
            "font-family" => cell.font_family = Some(value),
            "font-size" => cell.font_size = parse_font_size(&value),
            "font-weight" => cell.font_weight = Some(value),
            "font-style" => cell.font_style = Some(value),
            "text-decoration" | "text-decoration-line" => {
                cell.text_decoration = Some(value)
            }
            "color" => cell.color = Some(value),
            "background-color" | "background" => {
                if cell.background.is_none() || key == "background-color" {
                    cell.background = Some(value);
                }
            }
            "text-align" => cell.text_align = Some(value),
            "vertical-align" => cell.vertical_align = Some(value),
            "border" => borders.insert(0, value),
            "border-top" | "border-right" | "border-bottom" | "border-left" => {
                borders.push(value)
            }
            _ => {}
        }
    }
    if !borders.is_empty() {
        cell.border = Some(borders.join("; "));
    }
    let has_any = cell.font_family.is_some()
        || cell.font_size.is_some()
        || cell.font_weight.is_some()
        || cell.font_style.is_some()
        || cell.text_decoration.is_some()
        || cell.color.is_some()
        || cell.background.is_some()
        || cell.text_align.is_some()
        || cell.vertical_align.is_some()
        || cell.border.is_some();
    if has_any { Some(cell) } else { None }
}

fn parse_font_size(raw: &str) -> Option<u32> {
    let lower = raw.trim().to_ascii_lowercase();
    let number: String = lower
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let value: f64 = number.parse().ok()?;
    let px = if lower.ends_with("pt") {
        value * 96.0 / 72.0
    } else if lower.ends_with("em") || lower.ends_with("rem") {
        value * 16.0
    } else {
        value
    };
    if !px.is_finite() || px <= 0.0 {
        return None;
    }
    Some(px.round().clamp(1.0, 409.0) as u32)
}

/// Reads Excel's `mso-number-format` inline CSS property for the formats mode.
pub fn number_format_for(style: &str) -> Option<String> {
    for declaration in style.split(';') {
        let Some(colon) = declaration.find(':') else {
            continue;
        };
        if declaration[..colon].trim().eq_ignore_ascii_case("mso-number-format") {
            let raw = declaration[colon + 1..]
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .trim();
            if raw.is_empty() || raw.eq_ignore_ascii_case("general") {
                return None;
            }
            let unescaped = raw.replace("\\,", ",").replace("\\.", ".");
            return Some(unescaped);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_basic_html_table() {
        let html = "<table><tr><td>A1</td><td>B1</td></tr><tr><td>A2</td><td>42</td></tr></table>";
        let grid = parse_html_table(html);
        assert_eq!(grid.len(), 2);
        assert_eq!(grid[0].len(), 2);
        assert_eq!(grid[0][0].value, "A1");
        assert_eq!(grid[0][1].value, "B1");
        assert_eq!(grid[1][1].value, "42");
    }

    #[test]
    fn parses_th_headers_and_styles() {
        let html = "<table><tr><th style=\"font-weight:bold\">Name</th><th>Qty</th></tr><tr><td>x</td><td>1</td></tr></table>";
        let grid = parse_html_table(html);
        assert_eq!(grid[0][0].value, "Name");
        assert_eq!(grid[0][0].style.as_deref(), Some("font-weight:bold"));
        assert_eq!(grid[1][0].value, "x");
    }

    #[test]
    fn handles_colspan() {
        let html =
            "<table><tr><td colspan=\"2\">wide</td></tr><tr><td>a</td><td>b</td></tr></table>";
        let grid = parse_html_table(html);
        assert_eq!(grid[0].len(), 2);
        assert_eq!(grid[0][0].value, "wide");
    }

    #[test]
    fn keeps_spaced_styles_non_formula_metadata_and_entities() {
        let html = concat!(
            "<table><tr><td style=\"font-weight: bold; background-color: #ff0000; ",
            "mso-number-format: &quot;0\\.00&quot;\" data-formula=\"=SUM(A1:A2)\">",
            "1 &amp; 2&nbsp;units</td></tr></table>"
        );
        let grid = parse_html_table(html);
        let cell = &grid[0][0];
        assert_eq!(cell.value, "1 & 2 units");
        assert_eq!(cell.formula.as_deref(), Some("=SUM(A1:A2)"));
        assert_eq!(cell.format.as_deref(), Some("0.00"));
        let style = style_for(cell.style.as_deref(), "formats").expect("style parsed");
        assert_eq!(style.font_weight.as_deref(), Some("bold"));
        assert_eq!(style.background.as_deref(), Some("#ff0000"));
        assert!(style.border.is_none(), "raw CSS is not stored as a border");
    }

    #[test]
    fn style_for_drops_styling_for_values_and_formulas_modes() {
        assert!(style_for(Some("font-weight: bold"), "values").is_none());
        assert!(style_for(Some("font-weight: bold"), "formulas").is_none());
        let style = style_for(
            Some("font-family: Arial; font-size: 12pt; font-style: italic; color: #123456; text-align: right; border-bottom: 1px solid #000"),
            "all",
        )
        .expect("all includes formatting");
        assert_eq!(style.font_family.as_deref(), Some("Arial"));
        assert_eq!(style.font_size, Some(16));
        assert_eq!(style.font_style.as_deref(), Some("italic"));
        assert_eq!(style.color.as_deref(), Some("#123456"));
        assert_eq!(style.text_align.as_deref(), Some("right"));
        assert_eq!(style.border.as_deref(), Some("1px solid #000"));
    }
}
