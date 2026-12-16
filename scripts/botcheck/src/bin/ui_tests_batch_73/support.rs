use regex::Regex;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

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
    let mut current = match std::env::current_dir() {
        Ok(path) => path,
        Err(_) => PathBuf::from("."),
    };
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

pub fn read_path(path: &Path) -> String {
    match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "cannot read {}: {error}", path.display());
            String::new()
        }
    }
}

pub fn read(rel: &str) -> String {
    read_path(&repo_root().join(rel))
}

pub fn suite(rel: &str) -> String {
    read(&format!("botui/ui/suite/{rel}"))
}

pub fn matches(text: &str, pattern: &str) -> bool {
    match Regex::new(pattern) {
        Ok(re) => re.is_match(text),
        Err(error) => {
            assert!(false, "invalid regex {pattern}: {error}");
            false
        }
    }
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

pub fn first_capture(text: &str, pattern: &str, group: usize) -> Option<String> {
    let re = match Regex::new(pattern) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "invalid regex {pattern}: {error}");
            return None;
        }
    };
    let captures = re.captures(text)?;
    captures.get(group).map(|item| item.as_str().to_string())
}

pub fn all_captures(text: &str, pattern: &str, group: usize) -> Vec<String> {
    let re = match Regex::new(pattern) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "invalid regex {pattern}: {error}");
            return Vec::new();
        }
    };
    let mut values = Vec::new();
    for captures in re.captures_iter(text) {
        if let Some(item) = captures.get(group) {
            values.push(item.as_str().to_string());
        }
    }
    values
}

pub fn parse_ftl(source: &str) -> BTreeMap<String, String> {
    let mut entries = BTreeMap::new();
    let re = match Regex::new(r"^([A-Za-z][\w-]*)\s*=\s*(.+)$") {
        Ok(value) => value,
        Err(_) => return entries,
    };
    for line in source.split('\n') {
        let line = match line.strip_suffix('\r') {
            Some(stripped) => stripped,
            None => line,
        };
        if let Some(captures) = re.captures(line) {
            if let (Some(key), Some(value)) = (captures.get(1), captures.get(2)) {
                entries.insert(key.as_str().to_string(), value.as_str().trim().to_string());
            }
        }
    }
    entries
}

pub fn catalog_file(locale: &str, file: &str) -> String {
    read(&format!("botlib/locales/{locale}/{file}"))
}

pub fn catalog(locale: &str) -> String {
    let dir = repo_root().join(format!("botlib/locales/{locale}"));
    let mut files = Vec::new();
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|value| value.to_str()) == Some("ftl") {
                files.push(path);
            }
        }
    }
    files.sort();
    let mut parts = Vec::new();
    for path in files {
        parts.push(read_path(&path));
    }
    parts.join("\n")
}

pub fn html_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn interpolate(text: &str, params: &[(&str, String)]) -> String {
    let mut value = text.to_string();
    for (name, replacement) in params {
        value = value.replace(&format!("{{{name}}}"), replacement);
    }
    value
}
