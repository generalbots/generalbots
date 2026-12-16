use super::model::char_len;
use super::support::regex;
use regex::Regex;

pub fn decode(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '&' {
            out.push(ch);
            continue;
        }
        let mut entity = String::new();
        while let Some(next) = chars.peek().copied() {
            if next == ';' || entity.len() > 12 {
                break;
            }
            entity.push(next);
            chars.next();
        }
        if chars.peek() == Some(&';') {
            chars.next();
        }
        let lower = entity.to_lowercase();
        match lower.as_str() {
            "nbsp" => out.push(' '),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "amp" => out.push('&'),
            "apos" | "#39" => out.push('\''),
            _ => {
                if let Some(code) = lower.strip_prefix('#').and_then(|v| v.parse::<u32>().ok()) {
                    if code > 0 && code < 1_114_112 {
                        if let Some(c) = char::from_u32(code) {
                            out.push(c);
                        }
                    }
                } else {
                    out.push('&');
                    out.push_str(&entity);
                }
            }
        }
    }
    out
}

fn collapse_space(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn text_of(html: &str) -> String {
    let source = html;
    if !source.contains('<') {
        return collapse_space(&decode(source));
    }
    let br = regex(r"(?i)<br\s*/?>");
    let blocks = regex(r"(?i)</(p|div|li|h[1-6]|tr|td|th|blockquote|pre|figcaption|section|article)>");
    let tags = Regex::new(r"<[^>]*>").expect("tag regex");
    let with_breaks = br.replace_all(source, "\n");
    let with_spaces = blocks.replace_all(&with_breaks, " ");
    let stripped = tags.replace_all(&with_spaces, "");
    collapse_space(&decode(&stripped))
}

pub fn flat_text(html: &str) -> String {
    let source = html;
    if !source.contains('<') {
        return decode(source);
    }
    let mut out = String::new();
    let bytes = source.as_bytes();
    let mut i = 0;
    while i < source.len() {
        match source[i..].find('<') {
            None => {
                out.push_str(&decode(&source[i..]));
                break;
            }
            Some(rel) => {
                let lt = i + rel;
                if lt > i {
                    out.push_str(&decode(&source[i..lt]));
                }
                if source[lt..].starts_with("<!--") {
                    i = match source[lt + 4..].find("-->") {
                        Some(end) => lt + 4 + end + 3,
                        None => source.len(),
                    };
                } else {
                    let end = tag_end(source, lt);
                    i = end + 1;
                }
            }
        }
        if i > bytes.len() {
            break;
        }
    }
    out
}

fn tag_end(text: &str, at: usize) -> usize {
    let bytes = text.as_bytes();
    let mut quote: Option<u8> = None;
    let mut i = at + 1;
    while i < bytes.len() {
        let ch = bytes[i];
        match quote {
            Some(q) => {
                if ch == q {
                    quote = None;
                }
            }
            None => {
                if ch == b'\'' || ch == b'"' {
                    quote = Some(ch);
                } else if ch == b'>' {
                    return i;
                }
            }
        }
        i += 1;
    }
    text.len().saturating_sub(1)
}

fn tag_name(tag: &str) -> String {
    let re = regex(r"^</?\s*([a-zA-Z][\w:-]*)");
    re.captures(tag)
        .and_then(|caps| caps.get(1))
        .map(|m| m.as_str().to_lowercase())
        .unwrap_or_default()
}

fn is_void(name: &str) -> bool {
    matches!(
        name,
        "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link"
            | "meta" | "param" | "source" | "track" | "wbr"
    )
}

fn is_raw(name: &str) -> bool {
    matches!(name, "script" | "style" | "textarea" | "title")
}

pub fn split_top_level(html: &str) -> Vec<String> {
    let text = html;
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    let mut i = 0usize;
    while i < text.len() {
        let lt = match text[i..].find('<') {
            Some(rel) => i + rel,
            None => break,
        };
        if depth == 0 && lt > start {
            out.push(text[start..lt].to_string());
            start = lt;
        }
        if text[lt..].starts_with("<!--") {
            let end = match text[lt + 4..].find("-->") {
                Some(pos) => lt + 4 + pos + 3,
                None => text.len(),
            };
            i = end;
            if depth == 0 {
                out.push(text[start..i].to_string());
                start = i;
            }
            continue;
        }
        let end = tag_end(text, lt);
        let tag = &text[lt..=end];
        let name = tag_name(tag);
        let closing = tag.starts_with("</");
        let self_close = tag.trim_end_matches('>').trim_end().ends_with('/');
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
                    let lower = text.to_lowercase();
                    if let Some(pos) = lower[i..].find(&format!("</{name}")) {
                        i += pos;
                    }
                }
            }
        } else if !closing && !name.is_empty() && !is_void(&name) && !self_close {
            depth += 1;
            i = end + 1;
            if is_raw(&name) {
                let lower = text.to_lowercase();
                if let Some(pos) = lower[i..].find(&format!("</{name}")) {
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
        } else {
            i = end + 1;
        }
    }
    if start < text.len() {
        out.push(text[start..].to_string());
    }
    out
}

pub fn kind_of(html: &str) -> String {
    let text = html.trim_start();
    if text.is_empty() {
        return "empty".to_string();
    }
    if !text.starts_with('<') {
        return if text_of(text).is_empty() {
            "empty".to_string()
        } else {
            "text".to_string()
        };
    }
    let end = tag_end(text, 0);
    let name = tag_name(&text[..=end]);
    if name == "hr" {
        return "page-break".to_string();
    }
    if name.is_empty() {
        "text".to_string()
    } else {
        name
    }
}

pub fn is_page_break(html: &str) -> bool {
    regex(r#"(?i)docs-page-break|gb-doc-page-break|data-page-break\s*=\s*["']?true|data-gb-page-break"#)
        .is_match(html)
}

pub fn estimate_height(html: &str, kind: Option<&str>) -> i64 {
    let tag = kind.map(str::to_string).unwrap_or_else(|| kind_of(html));
    if tag == "empty" || tag == "page-break" {
        return 0;
    }
    let text = text_of(html);
    let text_len = char_len(&text) as i64;
    match tag.as_str() {
        "table" => 16 + regex(r"(?i)<tr\b").find_iter(html).count() as i64 * 30,
        "ul" | "ol" => 12 + regex(r"(?i)<li\b").find_iter(html).count() as i64 * 26,
        "img" | "figure" => 190,
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            let level = tag[1..].parse::<i64>().unwrap_or(1);
            32 - level * 2
        }
        "blockquote" | "pre" => ((text_len + 91) / 92).max(1) * 24 + 18,
        "li" => ((text_len + 83) / 84).max(1) * 24 + 8,
        _ => ((text_len + 91) / 92).max(1) * 24 + 10,
    }
}

pub fn node_cost(html: &str) -> usize {
    let tags = regex(r"<[a-zA-Z!/]").find_iter(html).count();
    tags + usize::from(!text_of(html).is_empty())
}
