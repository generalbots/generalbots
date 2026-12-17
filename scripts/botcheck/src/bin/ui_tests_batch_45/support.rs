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

pub const LOCALES: &[&str] = &[
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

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

pub fn locale_catalog(locale: &str, file: &str) -> String {
    read(&format!("botlib/locales/{locale}/{file}"))
}

pub fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|error| { assert!(false, "bad regex {pattern}: {error}"); loop {} })
}

pub fn matches(text: &str, pattern: &str) -> bool {
    regex(pattern).is_match(text)
}

pub fn require_match(text: &str, pattern: &str, label: &str) {
    assert!(
        matches(text, pattern),
        "{label}: missing /{pattern}/"
    );
}

pub fn require_text(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

/// Strip CSS comments and split top-level `{ selector body }` rules.
pub fn css_blocks(source: &str) -> Vec<(String, String)> {
    let clean = regex(r"(?s)/\*.*?\*/")
        .replace_all(source, "")
        .to_string();
    let chars: Vec<char> = clean.chars().collect();
    let mut out = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        let Some(open_offset) = chars[index..].iter().position(|ch| *ch == '{') else {
            break;
        };
        let open = index + open_offset;
        let mut depth = 0usize;
        let mut close = open;
        while close < chars.len() {
            if chars[close] == '{' {
                depth += 1;
            } else if chars[close] == '}' {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            close += 1;
        }
        let selector: String = chars[index..open].iter().collect();
        let end = close.min(chars.len());
        let body: String = chars[(open + 1).min(end)..end].iter().collect();
        out.push((selector.trim().to_string(), body));
        index = end + 1;
    }
    out
}

pub fn norm_ws(text: &str) -> String {
    regex(r"\s+").replace_all(text.trim(), " ").to_string()
}