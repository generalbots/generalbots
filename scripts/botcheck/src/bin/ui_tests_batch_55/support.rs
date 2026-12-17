use regex::Regex;
use serde_json::Value;
use std::collections::BTreeMap;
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
    fs::read_to_string(&path).unwrap_or_else(|error| { assert!(false, "{}: {error}", path.display()); unreachable!() })
}

pub fn suite(rel: &str) -> String {
    read(&format!("botui/ui/suite/{rel}"))
}

pub fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|error| { assert!(false, "bad regex {pattern}: {error}"); unreachable!() })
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

pub fn require_before(text: &str, first: &str, second: &str, label: &str) {
    let left = text.find(first).unwrap_or_else(|| { assert!(false, "{label}: missing {first:?}"); unreachable!() });
    let right = text.find(second).unwrap_or_else(|| { assert!(false, "{label}: missing {second:?}"); unreachable!() });
    assert!(left < right, "{label}: expected {first:?} before {second:?}");
}

pub fn locale_catalog(locale: &str) -> BTreeMap<String, String> {
    let dir = repo_root().join("botlib/locales").join(locale);
    assert!(dir.is_dir(), "{locale}: locale directory exists");
    let entry_re = regex(r"^\s*([a-z0-9-]+)\s*=\s*(.*)$");
    let mut catalog = BTreeMap::new();
    let entries = fs::read_dir(&dir)
        .unwrap_or_else(|error| { assert!(false, "{}: {error}", dir.display()); unreachable!() });
    for entry in entries {
        let path = entry.unwrap_or_else(|error| { assert!(false, "locale entry: {error:?}"); unreachable!() }).path();
        if path.extension().and_then(|value| value.to_str()) != Some("ftl") {
            continue;
        }
        let text = fs::read_to_string(&path)
            .unwrap_or_else(|error| { assert!(false, "{}: {error}", path.display()); unreachable!() });
        for line in text.lines() {
            let Some(capture) = entry_re.captures(line) else {
                continue;
            };
            let key = capture.get(1).unwrap_or_else(|| { assert!(false, "key"); unreachable!() }).as_str().to_string();
            let value = capture.get(2).unwrap_or_else(|| { assert!(false, "value"); unreachable!() }).as_str().trim().to_string();
            assert!(
                !catalog.contains_key(&key),
                "{locale}: {key} is defined twice"
            );
            catalog.insert(key, value);
        }
    }
    catalog
}

pub fn json_str<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

pub fn json_bool(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}
