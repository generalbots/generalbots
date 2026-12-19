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

pub fn css_block(source: &str, selector: &str, occurrence: usize, label: &str) -> String {
    let mut start = None;
    let mut from = 0usize;
    let wanted = if occurrence == 0 { 1 } else { occurrence };
    for _ in 0..wanted {
        match source[from..].find(selector) {
            Some(offset) => {
                let absolute = from + offset;
                start = Some(absolute);
                from = absolute + selector.len();
            }
            None => { assert!(false, "{label}: missing CSS block {selector}"); loop {} },
        }
    }
    let start = start.unwrap_or_else(|| { assert!(false, "{label}: missing CSS block {selector}"); loop {} });
    let open = source[start..]
        .find('{')
        .map(|offset| start + offset)
        .unwrap_or_else(|| { assert!(false, "{label}: missing {{ for {selector}"); loop {} });
    let mut depth = 0i32;
    for (index, ch) in source[open..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return source[open + 1..open + index].to_string();
                }
            }
            _ => {}
        }
    }
    { assert!(false, "{label}: unclosed CSS block {selector}"); loop {} }
}