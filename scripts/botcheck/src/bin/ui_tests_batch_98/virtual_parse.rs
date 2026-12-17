//! Parsing and block helpers for the docs virtual model port.

//! Port of `docs/modules/94_virtual_model.js` core model/index logic.

pub(super) const PAGE_H: i64 = 1123;
pub(super) const LINE_H: i64 = 24;
pub(super) const LINE_CHARS: i64 = 92;
pub(super) const OVERSCAN_PAGES: i64 = 1;
pub(super) const MAX_MOUNTED_BLOCKS: usize = 80;
pub(super) const MAX_MOUNTED_NODES: i64 = 220;
pub(super) const VIRTUAL_MIN_PAGES: i64 = 40;
pub(super) const VIRTUAL_MIN_BLOCKS: usize = 1500;
pub(super) const VIRTUAL_MIN_BYTES: usize = 400000;

#[derive(Clone, Debug)]
pub(super) struct Block {
    pub(super) id: String,
    pub(super) index: usize,
    pub(super) html: String,
    pub(super) kind: String,
    pub(super) text: String,
    pub(super) height: i64,
    pub(super) measured_height: i64,
    pub(super) node_cost: i64,
    pub(super) text_start: i64,
    pub(super) start_y: i64,
    pub(super) end_y: i64,
    pub(super) page: usize,
}

#[derive(Clone, Debug)]
pub(super) struct Model {
    pub(super) page_h: i64,
    pub(super) blocks: Vec<Block>,
    pub(super) source_bytes: usize,
    pub(super) text_length: i64,
    pub(super) page_count: usize,
    pub(super) indexed_height: i64,
    pub(super) total_height: i64,
}

fn is_void(name: &str) -> bool {
    matches!(
        name,
        "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input"
            | "link" | "meta" | "param" | "source" | "track" | "wbr"
    )
}

fn is_raw(name: &str) -> bool {
    matches!(name, "script" | "style" | "textarea" | "title")
}

fn tag_end(text: &str, at: usize) -> usize {
    let bytes = text.as_bytes();
    let mut quote = 0u8;
    let mut i = at + 1;
    while i < bytes.len() {
        let ch = bytes[i];
        if quote != 0 {
            if ch == quote {
                quote = 0;
            }
        } else if ch == b'\'' || ch == b'"' {
            quote = ch;
        } else if ch == b'>' {
            return i;
        }
        i += 1;
    }
    if text.is_empty() { 0 } else { text.len() - 1 }
}

fn tag_name(tag: &str) -> String {
    let bytes = tag.as_bytes();
    let mut i = 0usize;
    if i < bytes.len() && bytes[i] == b'<' {
        i += 1;
    }
    if i < bytes.len() && bytes[i] == b'/' {
        i += 1;
    }
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let start = i;
    if i < bytes.len() && bytes[i].is_ascii_alphabetic() {
        i += 1;
        while i < bytes.len() {
            let ch = bytes[i];
            if ch.is_ascii_alphanumeric() || ch == b'_' || ch == b':' || ch == b'-' {
                i += 1;
            } else {
                break;
            }
        }
    }
    if i > start { tag[start..i].to_ascii_lowercase() } else { String::new() }
}

fn find_from(text: &str, needle: &str, start: usize) -> Option<usize> {
    if start > text.len() {
        return None;
    }
    text[start..].find(needle).map(|pos| start + pos)
}

pub(super) fn split_top_level(html: &str) -> Vec<String> {
    let text = html.to_string();
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    let mut i = 0usize;
    while i < text.len() {
        let lt = match find_from(&text, "<", i) {
            Some(value) => value,
            None => break,
        };
        if depth == 0 && lt > start {
            out.push(text[start..lt].to_string());
            start = lt;
        }
        if text[lt..].starts_with("<!--") {
            let comment_end = match find_from(&text, "-->", lt + 4) {
                Some(value) => value + 3,
                None => text.len(),
            };
            i = comment_end;
            if depth == 0 {
                out.push(text[start..i].to_string());
                start = i;
            }
            continue;
        }
        let end = tag_end(&text, lt);
        let tag = &text[lt..=end];
        let name = tag_name(tag);
        let closing = tag.starts_with("</");
        let trimmed_tag = tag.trim_end();
        let self_close = trimmed_tag.ends_with("/>");
        if depth == 0 {
            if closing {
                out.push(tag.to_string());
                start = end + 1;
                i = end + 1;
            } else if name.is_empty() || is_void(&name) || self_close {
                out.push(tag.to_string());
                start = end + 1;
                i = end + 1;
            } else {
                depth = 1;
                start = lt;
                i = end + 1;
                if is_raw(&name) {
                    let lower = text[i..].to_lowercase();
                    let needle = format!("</{name}");
                    if let Some(pos) = lower.find(&needle) {
                        i += pos;
                    }
                }
            }
        } else if !closing && !name.is_empty() && !is_void(&name) && !self_close {
            depth += 1;
            i = end + 1;
            if is_raw(&name) {
                let lower = text[i..].to_lowercase();
                let needle = format!("</{name}");
                if let Some(pos) = lower.find(&needle) {
                    i += pos;
                }
            }
        } else if closing {
            depth -= 1;
            i = end + 1;
            if depth == 0 {
                out.push(text[start..i].to_string());
                start = i;
            }
        } else if bytes.len() >= end {
            i = end + 1;
        }
    }
    if start < text.len() {
        out.push(text[start..].to_string());
    }
    out
}

pub(super) fn decode(text: &str) -> String {
    let mut out = String::new();
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'&' {
            let ch = match text[i..].chars().next() {
                Some(value) => value,
                None => break,
            };
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        let semi = match find_from(text, ";", i + 1) {
            Some(value) if value - i <= 12 => value,
            _ => {
                out.push('&');
                i += 1;
                continue;
            }
        };
        let token = text[i + 1..semi].to_ascii_lowercase();
        let replacement = match token.as_str() {
            "nbsp" => Some(' '),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "amp" => Some('&'),
            _ => {
                if let Some(digits) = token.strip_prefix('#') {
                    let code = if let Some(hex) = digits.strip_prefix('x') {
                        u32::from_str_radix(hex, 16).ok()
                    } else {
                        digits.parse::<u32>().ok()
                    };
                    match code {
                        Some(value) if value > 0 && value < 1_114_112 => char::from_u32(value),
                        _ => None,
                    }
                } else {
                    None
                }
            }
        };
        match replacement {
            Some(ch) => {
                out.push(ch);
                i = semi + 1;
            }
            None => {
                out.push('&');
                i += 1;
            }
        }
    }
    out
}

fn collapse_ws(text: &str) -> String {
    let mut out = String::new();
    let mut last_space = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(ch);
            last_space = false;
        }
    }
    out
}

pub(super) fn text_of(html: &str) -> String {
    if !html.contains('<') {
        return collapse_ws(&decode(html));
    }
    let mut spaced = String::new();
    let bytes = html.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let lt = match find_from(html, "<", i) {
            Some(value) => value,
            None => {
                spaced.push_str(&html[i..]);
                break;
            }
        };
        if lt > i {
            spaced.push_str(&html[i..lt]);
        }
        let end = tag_end(html, lt);
        let tag = &html[lt..=end];
        let lower = tag.to_ascii_lowercase();
        if lower.starts_with("<br") {
            spaced.push('\n');
        } else if lower.starts_with("</")
            && ["</p>", "</div>", "</li>", "</h1>", "</h2>", "</h3>", "</h4>", "</h5>",
                "</h6>", "</tr>", "</td>", "</th>", "</blockquote>", "</pre>", "</figcaption>",
                "</section>", "</article>"]
                .iter()
                .any(|needle| lower.as_str() == *needle || lower.starts_with(*needle))
        {
            spaced.push(' ');
        }
        i = end + 1;
    }
    let decoded = decode(&spaced);
    collapse_ws(&decoded).trim_matches(' ').to_string()
}

pub(super) fn flat_text(html: &str) -> String {
    if !html.contains('<') {
        return decode(html);
    }
    let mut out = String::new();
    let mut i = 0usize;
    while i < html.len() {
        let lt = match find_from(html, "<", i) {
            Some(value) => value,
            None => {
                out.push_str(&decode(&html[i..]));
                break;
            }
        };
        if lt > i {
            out.push_str(&decode(&html[i..lt]));
        }
        if html[lt..].starts_with("<!--") {
            i = match find_from(html, "-->", lt + 4) {
                Some(value) => value + 3,
                None => html.len(),
            };
        } else {
            i = tag_end(html, lt) + 1;
        }
    }
    out
}

pub(super) fn kind_of(html: &str) -> String {
    let text = html.trim_start();
    if text.is_empty() {
        return "empty".to_string();
    }
    if !text.starts_with('<') {
        return if !text_of(text).is_empty() { "text".to_string() } else { "empty".to_string() };
    }
    let end = tag_end(text, 0);
    let tag = if end < text.len() { &text[..=end] } else { text };
    let name = tag_name(tag);
    if name == "hr" {
        return "page-break".to_string();
    }
    if name.is_empty() { "text".to_string() } else { name }
}

pub(super) fn is_page_break(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    lower.contains("docs-page-break")
        || lower.contains("gb-doc-page-break")
        || lower.contains("data-gb-page-break")
        || (lower.contains("data-page-break") && lower.contains("true"))
}

fn count_pattern(text: &str, pattern: &str) -> i64 {
    text.to_ascii_lowercase().matches(pattern).count() as i64
}

pub(super) fn estimate_height(html: &str, kind: &str) -> i64 {
    if kind == "empty" || kind == "page-break" {
        return 0;
    }
    let text = text_of(html);
    let len = text.chars().count() as i64;
    if kind == "table" {
        return 16 + count_pattern(html, "<tr") * 30;
    }
    if kind == "ul" || kind == "ol" {
        return 12 + count_pattern(html, "<li") * 26;
    }
    if kind == "img" || kind == "figure" {
        return 190;
    }
    let bytes = kind.as_bytes();
    if bytes.len() == 2 && bytes[0] == b'h' && bytes[1] >= b'1' && bytes[1] <= b'6' {
        return 32 + ((bytes[1] - b'0') as i64) * -2;
    }
    if kind == "blockquote" || kind == "pre" {
        return ((len + LINE_CHARS - 1) / LINE_CHARS).max(1) * LINE_H + 18;
    }
    if kind == "li" {
        return ((len + LINE_CHARS - 8 - 1) / (LINE_CHARS - 8)).max(1) * LINE_H + 8;
    }
    ((len + LINE_CHARS - 1) / LINE_CHARS).max(1) * LINE_H + 10
}

pub(super) fn node_cost(html: &str) -> i64 {
    let lower = html.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut tags = 0i64;
    let mut i = 0usize;
    while i + 1 < bytes.len() {
        if bytes[i] == b'<' && (bytes[i + 1].is_ascii_alphabetic() || bytes[i + 1] == b'!' || bytes[i + 1] == b'/') {
            tags += 1;
        }
        i += 1;
    }
    tags + if text_of(html).is_empty() { 0 } else { 1 }
}

pub(super) fn make_block(html: &str, index: usize) -> Block {
    let kind = kind_of(html);
    Block {
        id: format!("vb-{index}"),
        index,
        html: html.to_string(),
        text: flat_text(html),
        height: estimate_height(html, &kind),
        kind,
        measured_height: 0,
        node_cost: node_cost(html),
        text_start: 0,
        start_y: 0,
        end_y: 0,
        page: 0,
    }
}

