use regex::Regex;
use serde_json::Value;
use std::fs;
use std::path::PathBuf;

pub fn repo_root() -> PathBuf {
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let root = PathBuf::from(manifest).join("../..");
        if root.join("botui/ui/suite").is_dir() {
            return root;
        }
    }
    let mut current = match std::env::current_dir() {
        Ok(path) => path,
        Err(_) => PathBuf::from("."),
    };
    loop {
        if current.join("botui/ui/suite").is_dir() {
            return current;
        }
        let parent = current.parent().map(|p| p.to_path_buf());
        match parent {
            Some(path) => current = path,
            None => return PathBuf::from("."),
        }
    }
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

pub fn suite(rel: &str) -> String {
    read(&format!("botui/ui/suite/{rel}"))
}

pub fn suite_exists(rel: &str) -> bool {
    repo_root().join("botui/ui/suite").join(rel).is_file()
}

pub fn require_text(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

pub fn require_match(text: &str, pattern: &str, label: &str) {
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            return;
        }
    };
    assert!(rx.is_match(text), "{label}: missing /{pattern}/");
}

pub fn forbid_match(text: &str, pattern: &str, label: &str) {
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            return;
        }
    };
    assert!(!rx.is_match(text), "{label}: forbidden /{pattern}/");
}

pub fn require_json(rel: &str) -> Value {
    let text = read(rel);
    match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "{rel}: invalid JSON: {error}");
            Value::Null
        }
    }
}

pub fn array_of<'a>(value: &'a Value, key: &str, label: &str) -> &'a [Value] {
    match value.get(key).and_then(Value::as_array) {
        Some(items) => items.as_slice(),
        None => {
            assert!(false, "{label}: missing array {key:?}");
            &[]
        }
    }
}

pub fn string_of(value: &Value, key: &str, label: &str) -> String {
    match value.get(key).and_then(Value::as_str) {
        Some(text) => text.to_string(),
        None => {
            assert!(false, "{label}: missing string {key:?}");
            String::new()
        }
    }
}

pub fn bool_of(value: &Value, key: &str, label: &str) -> bool {
    match value.get(key).and_then(Value::as_bool) {
        Some(flag) => flag,
        None => {
            assert!(false, "{label}: missing bool {key:?}");
            false
        }
    }
}
