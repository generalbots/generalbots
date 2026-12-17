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

pub fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => { assert!(false, "{}: {error}", path.display()); loop {} },
    }
}

pub fn suite(rel: &str) -> String {
    read(&format!("botui/ui/suite/{rel}"))
}

pub fn regex(pattern: &str) -> Regex {
    match Regex::new(pattern) {
        Ok(value) => value,
        Err(error) => { assert!(false, "bad regex {pattern}: {error}"); loop {} },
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

pub fn file_exists(rel: &str) -> bool {
    repo_root().join(rel).is_file()
}

pub fn require_file(rel: &str) {
    assert!(file_exists(rel), "missing shipped file {rel}");
}
