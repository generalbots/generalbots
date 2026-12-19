use regex::Regex;
use std::fs;
use std::path::PathBuf;

pub const DRIVE_LOCALES: &[&str] = &[
    "en", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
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

pub fn suite_exists(rel: &str) -> bool {
    exists(&format!("botui/ui/suite/{rel}"))
}

/// Mirrors the GB7 harness `readFile` fallback for feature files split into
/// `_a`, `_b` and `_c` parts.
pub fn split_rel_paths(rel: &str) -> Vec<String> {
    if suite_exists(rel) {
        return vec![format!("botui/ui/suite/{rel}")];
    }
    let (stem, ext) = match rel.rfind('.') {
        Some(at) if at > 0 => (&rel[..at], &rel[at..]),
        _ => (rel, ""),
    };
    let mut paths = Vec::new();
    for suffix in ["a", "b", "c"] {
        let candidate = format!("{stem}_{suffix}{ext}");
        if suite_exists(&candidate) {
            paths.push(format!("botui/ui/suite/{candidate}"));
        }
    }
    paths
}

pub fn harness_file_exists(rel: &str) -> bool {
    !split_rel_paths(rel).is_empty()
}

pub fn harness_read(rel: &str) -> String {
    let paths = split_rel_paths(rel);
    if paths.is_empty() {
        return read(&format!("botui/ui/suite/{rel}"));
    }
    let mut parts = Vec::new();
    for path in paths {
        parts.push(read(&path));
    }
    parts.join("\n")
}

pub fn require_text(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

pub fn forbid_text(text: &str, needle: &str, label: &str) {
    assert!(!text.contains(needle), "{label}: forbidden {needle:?}");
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

pub fn line_count(text: &str) -> usize {
    text.split('\n').count()
}

pub fn locale_all(locale: &str) -> String {
    let dir = repo_root().join("botlib/locales").join(locale);
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) => {
            assert!(false, "{}: {error}", dir.display());
            return String::new();
        }
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|entry| match entry {
            Ok(value) => Some(value.path()),
            Err(_) => None,
        })
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("ftl"))
        .collect();
    files.sort();
    let mut parts = Vec::new();
    for path in files {
        match fs::read_to_string(&path) {
            Ok(text) => parts.push(text),
            Err(error) => assert!(false, "{}: {error}", path.display()),
        }
    }
    parts.join("\n")
}

pub fn key_value(text: &str, key: &str) -> Option<String> {
    let pattern = format!(r"(?m)^{}\s*=\s*(.+)$", regex::escape(key));
    let rx = match Regex::new(&pattern) {
        Ok(rx) => rx,
        Err(_) => return None,
    };
    rx.captures(text)
        .and_then(|caps| caps.get(1))
        .map(|value| value.as_str().trim().to_string())
}
