use regex::Regex;
use std::fs;
use std::path::PathBuf;
pub trait OrAssert<T> {
    fn or_assert(self, message: &str) -> T;
}

impl<T> OrAssert<T> for Option<T> {
    fn or_assert(self, message: &str) -> T {
        match self {
            Some(value) => value,
            None => {
                assert!(false, "{message}");
                loop {}
            }
        }
    }
}

impl<T, E: std::fmt::Display> OrAssert<T> for Result<T, E> {
    fn or_assert(self, message: &str) -> T {
        match self {
            Ok(value) => value,
            Err(error) => {
                assert!(false, "{message}: {error}");
                loop {}
            }
        }
    }
}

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

pub fn between<'a>(source: &'a str, start_marker: &str, end_marker: &str, label: &str) -> &'a str {
    let start = source
        .find(start_marker)
        .unwrap_or_else(|| { assert!(false, "{label}: missing start marker {start_marker:?}"); loop {} });
    let rest = &source[start + start_marker.len()..];
    let end = rest
        .find(end_marker)
        .unwrap_or_else(|| { assert!(false, "{label}: missing end marker {end_marker:?}"); loop {} });
    &source[start..start + start_marker.len() + end]
}

pub fn utf16_units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

pub fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

pub fn utf16_slice(text: &str, start: usize, end: usize) -> String {
    let units = utf16_units(text);
    let bounded_start = start.min(units.len());
    let bounded_end = end.min(units.len()).max(bounded_start);
    String::from_utf16_lossy(&units[bounded_start..bounded_end])
}

pub fn apply_delta_text(text: &str, position: usize, content: &str, remove_length: usize) -> String {
    let units = utf16_units(text);
    let pos = position.min(units.len());
    let remove_end = (pos + remove_length).min(units.len());
    let mut next = Vec::with_capacity(units.len() + utf16_len(content));
    next.extend_from_slice(&units[..pos]);
    next.extend(utf16_units(content));
    next.extend_from_slice(&units[remove_end..]);
    String::from_utf16_lossy(&next)
}