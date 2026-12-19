use regex::Regex;
use std::fs;
use std::path::PathBuf;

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
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => { assert!(false, "{}: {error}", path.display()); unreachable!() },
    }
}

pub fn between(source: &str, start: &str, end: &str) -> String {
    let Some(at) = source.find(start) else {
        return String::new();
    };
    let from = at + start.len();
    match source[from..].find(end) {
        Some(offset) => source[at..from + offset].to_string(),
        None => source[at..].to_string(),
    }
}

pub fn regex(pattern: &str) -> Regex {
    match Regex::new(pattern) {
        Ok(regex) => regex,
        Err(error) => { assert!(false, "bad regex {pattern}: {error}"); unreachable!() },
    }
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

pub fn occurrences(text: &str, needle: &str) -> usize {
    text.matches(needle).count()
}

pub fn ui_catalog(locale: &str) -> String {
    read(&format!("botlib/locales/{locale}/ui-apps-runtime.ftl"))
}

pub fn has_ftl_key(catalog: &str, key: &str) -> bool {
    let pattern = format!(r"(?m)^{} = ", regex::escape(key));
    matches(catalog, &pattern)
}
