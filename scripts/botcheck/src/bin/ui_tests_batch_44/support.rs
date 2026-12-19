use regex::Regex;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub fn repo_root() -> PathBuf {
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let root = PathBuf::from(manifest).join("../..");
        if root.join("botui/ui/suite").is_dir() {
            return root;
        }
    }
    let mut current = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    loop {
        if current.join("botui/ui/suite").is_dir() {
            return current;
        }
        match current.parent() {
            Some(parent) => current = parent.to_path_buf(),
            None => break,
        }
    }
    PathBuf::from(".")
}

pub fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| { assert!(false, "{}: {error}", path.display()); loop {} })
}

pub fn suite(rel: &str) -> String {
    read(&format!("botui/ui/suite/{rel}"))
}

pub fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|error| { assert!(false, "bad regex {pattern}: {error}"); loop {} })
}

pub fn matches(text: &str, pattern: &str) -> bool {
    regex(pattern).is_match(text)
}

pub fn require_match(text: &str, pattern: &str, label: &str) {
    assert!(matches(text, pattern), "{label}: missing /{pattern}/");
}

pub fn require_text(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

pub fn require_absent(text: &str, pattern: &str, label: &str) {
    assert!(!matches(text, pattern), "{label}: unexpected /{pattern}/");
}

pub fn strip_comments(source: &str) -> String {
    regex(r"(?s)/\*.*?\*/")
        .replace_all(source, "")
        .into_owned()
}

pub fn norm_ws(text: &str) -> String {
    regex(r"\s+").replace_all(text.trim(), " ").into_owned()
}

/// Mirrors the tests' `blockAt(source, selector, occurrence)` helper.
pub fn block_at_occurrence(source: &str, selector: &str, occurrence: usize) -> Option<String> {
    let mut from = 0usize;
    let mut start = None;
    for _ in 0..occurrence.max(1) {
        let found = source[from..].find(selector)? + from;
        start = Some(found);
        from = found + selector.len();
    }
    let start = start?;
    let open = start + source[start..].find('{')?;
    let mut depth = 0i32;
    for (offset, ch) in source[open..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(source[open + 1..open + offset].to_string());
                }
            }
            _ => {}
        }
    }
    None
}

pub fn block_at(source: &str, selector: &str) -> Option<String> {
    block_at_occurrence(source, selector, 1)
}

pub fn declaration(body: &str, prop: &str) -> String {
    let pattern = format!(
        r"(?i)(?:^|;)\s*{}\s*:\s*([^;]+)",
        ::regex::escape(prop)
    );
    regex(&pattern)
        .captures(body)
        .and_then(|captures| captures.get(1))
        .map(|value| value.as_str().trim().to_string())
        .unwrap_or_default()
}

pub fn px(value: &str) -> Option<f64> {
    regex(r"(-?\d+(?:\.\d+)?)px")
        .captures(value)
        .and_then(|captures| captures.get(1))
        .and_then(|value| value.as_str().parse::<f64>().ok())
}

pub fn ranked(value: &str) -> Option<f64> {
    regex(r"(-?\d+(?:\.\d+)?)")
        .captures(value)
        .and_then(|captures| captures.get(1))
        .and_then(|value| value.as_str().parse::<f64>().ok())
}

pub fn element_range(html: &str, id: &str) -> Option<String> {
    let marker = format!("id=\"{id}\"");
    let at = html.find(&marker)?;
    let open_at = html[..at].rfind('<')?;
    let tag = regex(r"^<([a-zA-Z][\w-]*)")
        .captures(&html[open_at..])?
        .get(1)?
        .as_str()
        .to_string();
    let open_re = regex(&format!(r"<{}\b", ::regex::escape(&tag)));
    let close_re = regex(&format!(r"</{}\s*>", ::regex::escape(&tag)));
    let mut depth = 0i32;
    let mut cursor = open_at;
    while cursor < html.len() {
        let close = match close_re.find(&html[cursor..]) {
            Some(found) => (cursor + found.start(), cursor + found.end()),
            None => return None,
        };
        if let Some(found) = open_re.find(&html[cursor..]) {
            let open_start = cursor + found.start();
            let open_end = cursor + found.end();
            if open_start < close.0 {
                depth += 1;
                cursor = open_end;
                continue;
            }
        }
        depth -= 1;
        cursor = close.1;
        if depth == 0 {
            return Some(html[open_at..cursor].to_string());
        }
    }
    None
}

pub fn css_blocks(source: &str) -> Vec<(String, String)> {
    let clean = strip_comments(source);
    let bytes = clean.as_bytes();
    let mut out = Vec::new();
    let mut index = 0usize;
    while index < clean.len() {
        let open = match clean[index..].find('{') {
            Some(found) => index + found,
            None => break,
        };
        let mut depth = 1i32;
        let mut close = open + 1;
        while close < clean.len() {
            if bytes[close] == b'{' {
                depth += 1;
            } else if bytes[close] == b'}' {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            close += 1;
        }
        if close >= clean.len() {
            break;
        }
        out.push((
            clean[index..open].trim().to_string(),
            clean[open + 1..close].to_string(),
        ));
        index = close + 1;
    }
    out
}

fn collect_rules(css: &str, selector: &str, found: &mut Vec<String>) {
    for (prelude, body) in css_blocks(css) {
        if prelude.starts_with('@') {
            collect_rules(&body, selector, found);
            continue;
        }
        if prelude
            .split(',')
            .any(|part| norm_ws(part) == norm_ws(selector))
        {
            found.push(norm_ws(&body));
        }
    }
}

pub fn rules(css: &str, selector: &str) -> String {
    let mut found = Vec::new();
    collect_rules(css, selector, &mut found);
    found.join(";")
}

fn expand_css(source: &str, base_dir: &Path, depth: usize) -> String {
    if depth > 8 {
        return source.to_string();
    }
    let re = regex(r#"@import\s+url\(\s*["']?([^"')]+)["']?\s*\)\s*;"#);
    let mut out = String::new();
    let mut last = 0usize;
    for captures in re.captures_iter(source) {
        let whole = match captures.get(0) {
            Some(value) => value,
            None => continue,
        };
        let href = captures.get(1).map(|value| value.as_str()).unwrap_or("");
        out.push_str(&source[last..whole.start()]);
        let target = href.split('?').next().unwrap_or(href);
        let path = match target.strip_prefix("/suite/") {
            Some(rest) => suite_root().join(rest),
            None => base_dir.join(target),
        };
        let imported = fs::read_to_string(&path).unwrap_or_else(|error| {
            { assert!(false, "{}: {error}", path.display()); loop {} }
        });
        out.push_str(&expand_css(&imported, path.parent().unwrap_or(base_dir), depth + 1));
        last = whole.end();
    }
    out.push_str(&source[last..]);
    out
}

pub fn read_css(rel: &str) -> String {
    let path = repo_root().join(rel);
    let source = fs::read_to_string(&path)
        .unwrap_or_else(|error| { assert!(false, "{}: {error}", path.display()); loop {} });
    expand_css(&source, path.parent().unwrap_or(Path::new(".")), 0)
}

pub fn suite_root() -> PathBuf {
    repo_root().join("botui/ui/suite")
}

pub fn encode_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        let keep = byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if keep {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

pub fn decode_component(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::new();
    let mut index = 0usize;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                match (hex_value(bytes[index + 1]), hex_value(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        out.push(high * 16 + low);
                        index += 3;
                    }
                    _ => {
                        out.push(bytes[index]);
                        index += 1;
                    }
                }
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn query_string(params: &BTreeMap<String, String>) -> String {
    params
        .iter()
        .map(|(key, value)| format!("{}={}", encode_component(key), encode_component(value)))
        .collect::<Vec<_>>()
        .join("&")
}

pub fn parse_query(url: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let query = url.split_once('?').map(|(_, value)| value).unwrap_or("");
    for pair in query.split('&').filter(|part| !part.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(decode_component(key), decode_component(value));
    }
    map
}

pub fn catalog(rel: &str) -> BTreeMap<String, String> {
    let source = read(rel);
    let re = regex(r"(?m)^\s*([A-Za-z0-9_-]+)\s*=\s*(.*)$");
    let mut map = BTreeMap::new();
    for captures in re.captures_iter(&source) {
        if let (Some(key), Some(value)) = (captures.get(1), captures.get(2)) {
            map.insert(key.as_str().to_string(), value.as_str().trim().to_string());
        }
    }
    map
}
