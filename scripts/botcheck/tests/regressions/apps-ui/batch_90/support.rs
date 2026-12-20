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

pub fn file_exists(rel: &str) -> bool {
    repo_root().join(rel).is_file()
}

pub fn suite(rel: &str) -> String {
    read(&format!("botui/ui/suite/{rel}"))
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

pub fn require_not_match(text: &str, pattern: &str, label: &str) {
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            return;
        }
    };
    assert!(!rx.is_match(text), "{label}: unexpected match /{pattern}/");
}

pub fn count_matches(text: &str, needle: &str) -> usize {
    text.match_indices(needle).count()
}

pub fn line_count_js(text: &str) -> usize {
    text.split('\n').count()
}

pub fn locale_catalog(locale: &str, file: &str) -> String {
    read(&format!("botlib/locales/{locale}/{file}"))
}

pub fn locale_dir_text(locale: &str) -> String {
    let dir = repo_root().join("botlib/locales").join(locale);
    let mut entries: Vec<PathBuf> = match fs::read_dir(&dir) {
        Ok(entries) => entries
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("ftl"))
            .collect(),
        Err(error) => {
            assert!(false, "{}: {error}", dir.display());
            Vec::new()
        }
    };
    entries.sort();
    let mut out = String::new();
    for path in entries {
        match fs::read_to_string(&path) {
            Ok(text) => {
                out.push_str(&text);
                out.push('\n');
            }
            Err(error) => {
                assert!(false, "{}: {error}", path.display());
            }
        }
    }
    out
}

pub fn ftl_keys(catalog: &str) -> Vec<String> {
    let rx = match Regex::new(r"^([A-Za-z0-9_.-]+)\s*=\s*(.*)$") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad ftl regex: {error}");
            return Vec::new();
        }
    };
    let mut keys = Vec::new();
    for line in catalog.lines() {
        if let Some(captures) = rx.captures(line) {
            if let Some(key) = captures.get(1) {
                keys.push(key.as_str().to_string());
            }
        }
    }
    keys.sort();
    keys
}

pub fn ftl_has_key(catalog: &str, key: &str) -> bool {
    for line in catalog.lines() {
        if let Some((name, value)) = line.split_once('=') {
            if name.trim() == key {
                return !value.trim().is_empty();
            }
        }
    }
    false
}

pub const LOCALES: &[&str] = &[
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];
