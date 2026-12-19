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
            assert!(false, "{}: {error}", path.display());
            String::new()
        }
    }
}

pub fn matches(text: &str, pattern: &str) -> bool {
    match Regex::new(pattern) {
        Ok(re) => re.is_match(text),
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            false
        }
    }
}

pub fn require_match(text: &str, pattern: &str, label: &str) {
    assert!(matches(text, pattern), "{label}: missing /{pattern}/");
}

pub fn require_source(rel: &str, patterns: &[(&str, &str)]) -> String {
    let text = read(rel);
    for (label, pattern) in patterns {
        require_match(&text, pattern, &format!("{rel} {label}"));
    }
    text
}

pub fn gbt(map: &[(&str, &str)], key: &str, fallback: &str, params: &[(&str, &str)]) -> String {
    let mut text = map
        .iter()
        .find(|(name, _)| *name == key)
        .map_or(fallback.to_string(), |(_, value)| (*value).to_string());
    for (name, value) in params {
        let pattern = format!(r"\{{\s*\$?\s*{}\s*\}}", regex::escape(name));
        if let Ok(re) = Regex::new(&pattern) {
            text = re.replace_all(&text, *value).into_owned();
        }
    }
    text
}

pub fn check(condition: bool, label: &str) {
    assert!(condition, "{label}");
}
