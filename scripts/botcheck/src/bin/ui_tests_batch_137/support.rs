use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};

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

pub fn exists(rel: &str) -> bool {
    repo_root().join(rel).exists()
}

pub fn suite(rel: &str) -> String {
    read(&format!("botui/ui/suite/{rel}"))
}

pub fn require_text(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

pub fn forbid_text(text: &str, needle: &str, label: &str) {
    assert!(!text.contains(needle), "{label}: forbidden {needle:?}");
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

pub fn find_index(text: &str, needle: &str, label: &str) -> usize {
    match text.find(needle) {
        Some(at) => at,
        None => {
            assert!(false, "{label}: missing {needle:?}");
            0
        }
    }
}

pub fn count_matches(text: &str, needle: &str) -> usize {
    text.match_indices(needle).count()
}

pub fn count_regex(text: &str, pattern: &str, label: &str) -> usize {
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "{label}: bad regex {pattern}: {error}");
            return 0;
        }
    };
    rx.find_iter(text).count()
}

pub fn line_of(text: &str, index: usize) -> usize {
    let prefix = match text.get(..index) {
        Some(value) => value,
        None => "",
    };
    1 + prefix.bytes().filter(|byte| *byte == b'\n').count()
}

pub fn quoted(text: &str, declaration: &str) -> String {
    let pattern = format!(
        r#"\b{}\s*=\s*"([^"]*)""#,
        regex::escape(declaration)
    );
    let rx = match Regex::new(&pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad quoted regex {pattern}: {error}");
            return String::new();
        }
    };
    match rx.captures(text).and_then(|caps| caps.get(1)) {
        Some(value) => value.as_str().to_string(),
        None => String::new(),
    }
}

pub fn rust_mentions(root: &Path, needle: &str) -> usize {
    if !root.exists() {
        return 0;
    }
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(_) => return 0,
    };
    let mut total = 0usize;
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => continue,
        };
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(_) => continue,
        };
        let path = entry.path();
        if file_type.is_dir() {
            total += rust_mentions(&path, needle);
        } else if file_type.is_file() {
            if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
                continue;
            }
            if let Ok(text) = fs::read_to_string(&path) {
                if text.contains(needle) {
                    total += 1;
                }
            }
        }
    }
    total
}

pub fn ftl_has_key(locale: &str, key: &str) -> bool {
    let dir = repo_root()
        .join("botlib")
        .join("locales")
        .join(locale);
    let pattern = format!("(?m)^{}\\s*=", regex::escape(key));
    let rx = match Regex::new(&pattern) {
        Ok(rx) => rx,
        Err(_) => return false,
    };
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(_) => return false,
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => continue,
        };
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("ftl") {
            continue;
        }
        if let Ok(text) = fs::read_to_string(&path) {
            if rx.is_match(&text) {
                return true;
            }
        }
    }
    false
}
