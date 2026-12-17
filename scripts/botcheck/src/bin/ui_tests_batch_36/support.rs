use regex::Regex;
use std::collections::BTreeSet;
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
        Err(error) => {
            assert!(false, "{}: {error}", path.display());
            String::new()
        }
    }
}

pub fn suite(rel: &str) -> String {
    read(&format!("botui/ui/suite/{rel}"))
}

pub fn regex(pattern: &str) -> Regex {
    match Regex::new(pattern) {
        Ok(regex) => regex,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            loop {}
        }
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

pub fn locale_keys(locale: &str) -> BTreeSet<String> {
    let dir = repo_root().join("botlib/locales").join(locale);
    let re = regex(r"(?m)^([a-z0-9-]+)\s*=");
    let mut keys = BTreeSet::new();
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) => {
            assert!(false, "{}: {error}", dir.display());
            return BTreeSet::new();
        }
    };
    for entry in entries {
        let path = match entry {
            Ok(entry) => entry.path(),
            Err(error) => {
                assert!(false, "locale entry: {error}");
                continue;
            }
        };
        if path.extension().and_then(|value| value.to_str()) != Some("ftl") {
            continue;
        }
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                assert!(false, "{}: {error}", path.display());
                continue;
            }
        };
        for capture in re.captures_iter(&text) {
            if let Some(name) = capture.get(1) {
                keys.insert(name.as_str().to_string());
            }
        }
    }
    keys
}
