use regex::Regex;
use std::fs;
use std::path::PathBuf;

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

pub fn repo(rel: &str) -> String {
    let path = repo_root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| { assert!(false, "{}: {error}", path.display()); unreachable!() })
}

pub fn suite(rel: &str) -> String {
    repo(&format!("botui/ui/suite/{rel}"))
}

pub fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|error| { assert!(false, "bad regex {pattern}: {error}"); unreachable!() })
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

pub fn count_occurrences(haystack: &str, needle: &str) -> usize {
    if needle.is_empty() {
        return 0;
    }
    haystack.match_indices(needle).count()
}

pub fn strip_css_comments(text: &str) -> String {
    regex(r"(?s)/\*.*?\*/")
        .replace_all(text, "")
        .into_owned()
}

pub fn norm_space(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Clone, Debug)]
pub struct CssBlock {
    pub prelude: String,
    pub body: String,
}

pub fn css_blocks(source: &str) -> Vec<CssBlock> {
    let clean = strip_css_comments(source);
    let mut out = Vec::new();
    let mut index = 0usize;
    while index < clean.len() {
        let open = match clean[index..].find('{') {
            Some(offset) => index + offset,
            None => break,
        };
        let prelude = clean[index..open].trim().to_string();
        let mut depth = 0i32;
        let mut close = clean.len();
        for (offset, ch) in clean[open..].char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        close = open + offset;
                        break;
                    }
                }
                _ => {}
            }
        }
        if close >= clean.len() {
            break;
        }
        out.push(CssBlock {
            prelude,
            body: clean[open + 1..close].to_string(),
        });
        index = close + 1;
    }
    out
}

/// JS `blockAt(source, selector)`: first literal selector followed by a balanced block.
pub fn block_at(source: &str, selector: &str) -> Option<String> {
    let start = source.find(selector)?;
    let open = if selector.ends_with('{') {
        start + selector.len() - 1
    } else {
        source[start + selector.len()..].find('{')? + start + selector.len()
    };
    if source.as_bytes().get(open) != Some(&b'{') {
        return None;
    }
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

/// JS #3823 `rule(css, selector)`: exact whitespace-normalized prelude match.
pub fn css_rule(source: &str, selector: &str) -> Option<String> {
    fn walk(source: &str, selector: &str) -> Option<String> {
        for block in css_blocks(source) {
            if norm_space(&block.prelude) == norm_space(selector) {
                return Some(block.body);
            }
            if block.prelude.trim_start().starts_with('@') {
                if let Some(found) = walk(&block.body, selector) {
                    return Some(found);
                }
            }
        }
        None
    }
    walk(source, selector)
}

/// JS #3824 `rules(css, selector, mediaPattern)`: concatenated bodies of every
/// rule containing `selector`, optionally constrained to an @media prelude.
pub fn css_rules(source: &str, selector: &str, media_pattern: Option<&str>) -> String {
    fn walk(
        source: &str,
        selector: &str,
        media_re: Option<&Regex>,
        media: Option<String>,
        out: &mut Vec<String>,
    ) {
        for block in css_blocks(source) {
            if block.prelude.trim_start().starts_with('@') {
                walk(
                    &block.body,
                    selector,
                    media_re,
                    Some(block.prelude.trim().to_string()),
                    out,
                );
                continue;
            }
            if let Some(pattern) = media_re {
                match media.as_deref() {
                    Some(value) if pattern.is_match(value) => {}
                    _ => continue,
                }
            }
            let wanted = norm_space(selector);
            if block
                .prelude
                .split(',')
                .any(|part| norm_space(part) == wanted)
            {
                out.push(norm_space(&block.body));
            }
        }
    }
    let media_re = media_pattern.map(regex);
    let mut out = Vec::new();
    walk(source, selector, media_re.as_ref(), None, &mut out);
    out.join(";")
}

pub fn declaration(body: &str, prop: &str) -> String {
    let pattern = format!(r"(?i)(?:^|;)\s*{}\s*:\s*([^;]+)", regex::escape(prop));
    match regex(&pattern).captures(body) {
        Some(caps) => caps
            .get(1)
            .map(|value| value.as_str().trim().to_string())
            .unwrap_or_default(),
        None => String::new(),
    }
}

pub fn px_value(value: &str) -> Option<f64> {
    regex(r"(-?\d+(?:\.\d+)?)px")
        .captures(value)
        .and_then(|caps| caps.get(1))
        .and_then(|capture| capture.as_str().parse::<f64>().ok())
}

pub fn spacing_values(value: &str) -> Vec<f64> {
    regex(r"-?\d+(?:\.\d+)?px")
        .find_iter(value)
        .filter_map(|found| found.as_str().trim_end_matches("px").parse::<f64>().ok())
        .collect()
}

pub fn numeric_first(value: &str) -> Option<f64> {
    regex(r"(-?\d+(?:\.\d+)?)")
        .captures(value)
        .and_then(|caps| caps.get(1))
        .and_then(|capture| capture.as_str().parse::<f64>().ok())
}

pub fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let combined = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((combined >> 18) & 63) as usize] as char);
        out.push(TABLE[((combined >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((combined >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(combined & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

pub fn base64_decode(text: &str) -> Vec<u8> {
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let mut buffer = 0u32;
    let mut bits = 0u32;
    for byte in text.bytes() {
        if byte == b'=' {
            break;
        }
        let value = match alphabet.iter().position(|candidate| *candidate == byte) {
            Some(index) => index as u32,
            None => continue,
        };
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buffer >> bits) & 0xff) as u8);
        }
    }
    out
}
