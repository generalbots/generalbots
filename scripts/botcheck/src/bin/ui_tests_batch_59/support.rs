use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};

pub fn repo_root() -> PathBuf {
    if let Some(manifest) = option_env!("CARGO_MANIFEST_DIR") {
        let candidate = Path::new(manifest).join("../..");
        if candidate.join("botui/ui/suite").is_dir() {
            return candidate;
        }
    }
    let mut cursor = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    loop {
        if cursor.join("botui/ui/suite").is_dir() && cursor.join("scripts/botcheck").is_dir() {
            return cursor;
        }
        if !cursor.pop() {
            return PathBuf::from(".");
        }
    }
}

pub fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| { assert!(false, "read {}: {error}", path.display()); unreachable!() })
}

pub fn suite(rel: &str) -> String {
    read(&format!("botui/ui/suite/{rel}"))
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

pub fn require_absent(text: &str, pattern: &str, label: &str) {
    assert!(!matches(text, pattern), "{label}: unexpected /{pattern}/");
}

pub fn require_text(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

pub fn plain_text(html: &str) -> String {
    regex(r"<[^>]+>").replace_all(html, "").into_owned()
}

pub fn js_len(value: &str) -> usize {
    value.encode_utf16().count()
}

pub fn strip_comments(source: &str) -> String {
    regex(r"/\*[\s\S]*?\*/").replace_all(source, "").into_owned()
}

pub fn between<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let Some(at) = source.find(start) else {
        return "";
    };
    let from = at + start.len();
    match source[from..].find(end) {
        Some(offset) => &source[at..from + offset],
        None => &source[at..],
    }
}
