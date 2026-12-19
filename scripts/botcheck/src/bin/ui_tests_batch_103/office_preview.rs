use regex::Regex;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreviewCsv {
    pub rows: Vec<Vec<String>>,
    pub columns: usize,
}

pub fn preview_parse_csv(text: &str) -> PreviewCsv {
    let stripped = match text.strip_prefix('\u{feff}') {
        Some(rest) => rest,
        None => text,
    };
    let delimiter = if stripped.contains(',') {
        b','
    } else if stripped.contains(';') {
        b';'
    } else if stripped.contains('\t') {
        b'\t'
    } else {
        b'|'
    };
    let bytes = stripped.as_bytes();
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut index = 0usize;
    while index < bytes.len() {
        let ch = bytes[index];
        if in_quotes {
            if ch == b'"' {
                if index + 1 < bytes.len() && bytes[index + 1] == b'"' {
                    field.push('"');
                    index += 2;
                    continue;
                }
                in_quotes = false;
                index += 1;
                continue;
            }
            field.push(ch as char);
            index += 1;
            continue;
        }
        if ch == b'"' && field.is_empty() {
            in_quotes = true;
            index += 1;
            continue;
        }
        if ch == delimiter {
            row.push(std::mem::take(&mut field));
            index += 1;
            continue;
        }
        if ch == b'\r' || ch == b'\n' {
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
            if ch == b'\r' && index + 1 < bytes.len() && bytes[index + 1] == b'\n' {
                index += 2;
            } else {
                index += 1;
            }
            continue;
        }
        field.push(ch as char);
        index += 1;
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    let mut columns = 0usize;
    for entry in &rows {
        if entry.len() > columns {
            columns = entry.len();
        }
    }
    PreviewCsv { rows, columns }
}

pub fn preview_escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn preview_highlight_json(text: &str) -> String {
    let pattern = r#"("(?:\\.|[^"\\])*")(\s*):|("(?:\\.|[^"\\])*")|\b(true|false|null)\b|(-?\d+(?:\.\d+)?(?:[eE][-+]?\d+)?)"#;
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(_) => return preview_escape_html(text),
    };
    let mut out = String::new();
    let mut last = 0usize;
    for caps in rx.captures_iter(text) {
        let whole = match caps.get(0) {
            Some(found) => found,
            None => continue,
        };
        if let Some(between) = text.get(last..whole.start()) {
            out.push_str(&preview_escape_html(between));
        }
        if let Some(key) = caps.get(1) {
            out.push_str(&format!(
                "<span class=\"gb-tok-key\">{}</span>",
                preview_escape_html(key.as_str())
            ));
            if let Some(space) = caps.get(2) {
                out.push_str(&preview_escape_html(space.as_str()));
            }
            out.push(':');
        } else if let Some(string_value) = caps.get(3) {
            out.push_str(&format!(
                "<span class=\"gb-tok-str\">{}</span>",
                preview_escape_html(string_value.as_str())
            ));
        } else if let Some(bool_value) = caps.get(4) {
            out.push_str(&format!(
                "<span class=\"gb-tok-bool\">{}</span>",
                preview_escape_html(bool_value.as_str())
            ));
        } else if let Some(number) = caps.get(5) {
            out.push_str(&format!(
                "<span class=\"gb-tok-num\">{}</span>",
                preview_escape_html(number.as_str())
            ));
        }
        last = whole.end();
    }
    if let Some(rest) = text.get(last..) {
        out.push_str(&preview_escape_html(rest));
    }
    out
}

pub fn escape_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn sanitize_without_dom(html: &str) -> String {
    escape_text(html)
}
