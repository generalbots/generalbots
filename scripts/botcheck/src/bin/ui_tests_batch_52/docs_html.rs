use super::support::regex;

pub(super) const CELL_A: &str = "<td><p>Principal AI Architect</p><p>HELIX DYNAMICS 2021 - PRESENT</p><p>Led the platform team that shipped the assistant</p></td>";
pub(super) const CELL_B: &str = "<td><p>Staff Engineer</p><p>ORBIT LABS 2018 - 2021</p></td>";
pub(super) const ARTICLE: &str = "<h1>ALEX RIVERA</h1><table style=\"border-collapse:collapse;width:100%\"><tbody><tr><td><p>Principal AI Architect</p><p>HELIX DYNAMICS 2021 - PRESENT</p><p>Led the platform team that shipped the assistant</p></td></tr><tr><td><p>Staff Engineer</p><p>ORBIT LABS 2018 - 2021</p></td></tr></tbody></table><p>Education</p>";

pub(super) const PAGE_H: f64 = 1123.0;
pub(super) const LINE_H: f64 = 24.0;
pub(super) const LINE_CHARS: f64 = 92.0;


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
    text.len().saturating_sub(1)
}

fn tag_name(tag: &str) -> String {
    let mut chars = tag.chars().peekable();
    if chars.peek() == Some(&'<') {
        chars.next();
    }
    if chars.peek() == Some(&'/') {
        chars.next();
    }
    while let Some(ch) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
        } else {
            break;
        }
    }
    let mut name = String::new();
    while let Some(&ch) = chars.peek() {
        if ch.is_ascii_alphabetic() || (!name.is_empty() && (ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || ch == ':')) {
            name.push(ch.to_ascii_lowercase());
            chars.next();
        } else {
            break;
        }
    }
    name
}

fn is_void(name: &str) -> bool {
    matches!(
        name,
        "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link" | "meta" | "param" | "source" | "track" | "wbr"
    )
}

fn is_raw(name: &str) -> bool {
    matches!(name, "script" | "style" | "textarea" | "title")
}

pub(super) fn split_top_level(html: &str) -> Vec<String> {
    let text = html;
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    let mut i = 0usize;
    while i < text.len() {
        let lt = match text[i..].find('<') {
            Some(offset) => i + offset,
            None => break,
        };
        if depth == 0 && lt > start {
            out.push(text[start..lt].to_string());
            start = lt;
        }
        if text[lt..].starts_with("<!--") {
            let comment_end = match text[lt + 4..].find("-->") {
                Some(offset) => lt + 4 + offset + 3,
                None => text.len(),
            };
            i = comment_end;
            if depth == 0 {
                out.push(text[start..i].to_string());
                start = i;
            }
            continue;
        }
        let end = tag_end(text, lt);
        let tag = if end < text.len() {
            &text[lt..=end]
        } else {
            &text[lt..]
        };
        let name = tag_name(tag);
        let closing = tag.starts_with("</");
        let self_close = tag.trim_end().ends_with("/>");
        if depth == 0 {
            if closing {
                out.push(tag.to_string());
                start = end.saturating_add(1).min(text.len());
                i = start;
            } else if name.is_empty() || is_void(&name) || self_close {
                out.push(tag.to_string());
                start = end.saturating_add(1).min(text.len());
                i = start;
            } else {
                depth = 1;
                start = lt;
                i = end.saturating_add(1).min(text.len());
                if is_raw(&name) {
                    let needle = format!("</{name}");
                    if let Some(close) = text.to_ascii_lowercase().find(&needle) {
                        if close >= i {
                            i = close;
                        }
                    }
                }
            }
        } else if !closing && !name.is_empty() && !is_void(&name) && !self_close {
            depth += 1;
            i = end.saturating_add(1).min(text.len());
            if is_raw(&name) {
                let needle = format!("</{name}");
                if let Some(close) = text.to_ascii_lowercase().find(&needle) {
                    if close >= i {
                        i = close;
                    }
                }
            }
        } else if closing {
            depth -= 1;
            i = end.saturating_add(1).min(text.len());
            if depth == 0 {
                out.push(text[start..i].to_string());
                start = i;
            }
        } else {
            i = end.saturating_add(1).min(text.len());
        }
    }
    if depth == 0 && start < text.len() {
        out.push(text[start..].to_string());
    } else if depth > 0 {
        out.push(text[start..].to_string());
    }
    out
}

fn decode(text: &str) -> String {
    let mut out = text.to_string();
    for (pattern, replacement) in [
        (r"(?i)&nbsp;", " "),
        (r"(?i)&lt;", "<"),
        (r"(?i)&gt;", ">"),
        (r"(?i)&quot;", "\""),
        (r"(?i)&#39;|&apos;", "'"),
    ] {
        out = regex(pattern).replace_all(&out, replacement).to_string();
    }
    let numeric = regex(r"&#(\d+);");
    let mut replaced = String::new();
    let mut last = 0usize;
    for item in numeric.captures_iter(&out) {
        let whole = item.get(0).unwrap_or_else(|| { assert!(false, "whole"); unreachable!() });
        let digits = item.get(1).unwrap_or_else(|| { assert!(false, "digits"); unreachable!() });
        replaced.push_str(&out[last..whole.start()]);
        if let Ok(code) = digits.as_str().parse::<u32>() {
            if code > 0 && code < 1_114_112 {
                if let Some(ch) = char::from_u32(code) {
                    replaced.push(ch);
                }
            }
        }
        last = whole.end();
    }
    replaced.push_str(&out[last..]);
    let amp = regex(r"(?i)&amp;");
    amp.replace_all(&replaced, "&").to_string()
}

fn text_of(html: &str) -> String {
    if !html.contains('<') {
        return collapse_whitespace(&decode(html));
    }
    let br = regex(r"(?i)<br\s*/?>");
    let spaced = br.replace_all(html, "\n");
    let blocks = regex(r"(?i)</(p|div|li|h[1-6]|tr|td|th|blockquote|pre|figcaption|section|article)>");
    let spaced = blocks.replace_all(&spaced, " ");
    let tags = regex(r"<[^>]*>");
    let stripped = tags.replace_all(&spaced, "");
    collapse_whitespace(&decode(&stripped))
}

fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn flat_text(html: &str) -> String {
    if !html.contains('<') {
        return decode(html);
    }
    let mut out = String::new();
    let mut i = 0usize;
    while i < html.len() {
        let lt = match html[i..].find('<') {
            Some(offset) => i + offset,
            None => {
                out.push_str(&decode(&html[i..]));
                break;
            }
        };
        if lt > i {
            out.push_str(&decode(&html[i..lt]));
        }
        if html[lt..].starts_with("<!--") {
            i = match html[lt + 4..].find("-->") {
                Some(offset) => lt + 4 + offset + 3,
                None => html.len(),
            };
        } else {
            i = tag_end(html, lt).saturating_add(1).min(html.len());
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
        return if !text_of(text).is_empty() {
            "text".to_string()
        } else {
            "empty".to_string()
        };
    }
    let end = tag_end(text, 0);
    let tag = if end < text.len() { &text[..=end] } else { text };
    let name = tag_name(tag);
    if name == "hr" {
        return "page-break".to_string();
    }
    if name.is_empty() {
        "text".to_string()
    } else {
        name
    }
}

fn count_matches(text: &str, pattern: &str) -> usize {
    regex(pattern).find_iter(text).count()
}

pub(super) fn estimate_height(html: &str, kind: &str) -> f64 {
    if kind == "empty" || kind == "page-break" {
        return 0.0;
    }
    let text = text_of(html);
    if kind == "table" {
        return 16.0 + count_matches(html, r"(?i)<tr\b") as f64 * 30.0;
    }
    if kind == "ul" || kind == "ol" {
        return 12.0 + count_matches(html, r"(?i)<li\b") as f64 * 26.0;
    }
    if kind == "img" || kind == "figure" {
        return 190.0;
    }
    if let Some(rest) = kind.strip_prefix('h') {
        if let Ok(level) = rest.parse::<f64>() {
            if (1.0..=6.0).contains(&level) && rest.len() == 1 {
                return 32.0 + level * -2.0;
            }
        }
    }
    let length = text.chars().count() as f64;
    if kind == "blockquote" || kind == "pre" {
        return (length / LINE_CHARS).ceil().max(1.0) * LINE_H + 18.0;
    }
    if kind == "li" {
        return (length / (LINE_CHARS - 8.0)).ceil().max(1.0) * LINE_H + 8.0;
    }
    (length / LINE_CHARS).ceil().max(1.0) * LINE_H + 10.0
}

pub(super) fn node_cost(html: &str) -> f64 {
    let tags = count_matches(html, r"<[a-zA-Z!/]") as f64;
    let text_bonus = if !text_of(html).is_empty() { 1.0 } else { 0.0 };
    tags + text_bonus
}

pub(super) fn is_page_break(html: &str) -> bool {
    regex(r#"(?i)docs-page-break|gb-doc-page-break|data-page-break\s*=\s*["']?true|data-gb-page-break"#)
        .is_match(html)
}
