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
        Err(error) => {
            assert!(false, "cannot read {}: {error}", path.display());
            String::new()
        }
    }
}

pub fn suite(rel: &str) -> String {
    read(&format!("botui/ui/suite/{rel}"))
}

pub fn path_exists(rel: &str) -> bool {
    repo_root().join(rel).exists()
}

pub fn require_text(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

pub fn require_match(text: &str, pattern: &str, label: &str) {
    match Regex::new(pattern) {
        Ok(regex) => assert!(regex.is_match(text), "{label}: missing /{pattern}/"),
        Err(error) => assert!(false, "{label}: invalid regex {pattern}: {error}"),
    }
}

pub fn require_absent(text: &str, pattern: &str, label: &str) {
    match Regex::new(pattern) {
        Ok(regex) => assert!(!regex.is_match(text), "{label}: unexpected /{pattern}/"),
        Err(error) => assert!(false, "{label}: invalid regex {pattern}: {error}"),
    }
}

pub fn index_of(text: &str, needle: &str, label: &str) -> usize {
    match text.find(needle) {
        Some(index) => index,
        None => {
            assert!(false, "{label}: missing {needle:?}");
            0
        }
    }
}

pub fn fill_tokens(text: &str, params: &[(&str, &str)]) -> String {
    let mut value = text.to_string();
    for (name, replacement) in params {
        value = value.replace(&format!("{{{name}}}"), replacement);
        value = value.replace(&format!("{{${name}}}"), replacement);
        value = value.replace(&format!("{{ ${name} }}"), replacement);
    }
    value
}
