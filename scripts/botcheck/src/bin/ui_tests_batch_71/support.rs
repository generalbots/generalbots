use regex::Regex;
use std::fs;
use std::path::PathBuf;

pub const LOCALES: [&str; 10] = [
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
        Err(_) => return PathBuf::from("."),
    };
    loop {
        if current.join("botui/ui/suite").is_dir() {
            return current;
        }
        match current.parent() {
            Some(parent) => current = parent.to_path_buf(),
            None => return PathBuf::from("."),
        }
    }
}

pub fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) => format!("__READ_ERROR__ {}: {err}", path.display()),
    }
}

pub fn suite(rel: &str) -> String {
    read(&format!("botui/ui/suite/{rel}"))
}

pub fn matches(text: &str, pattern: &str) -> bool {
    match Regex::new(pattern) {
        Ok(re) => re.is_match(text),
        Err(_) => false,
    }
}

pub fn require_text(text: &str, needle: &str, label: &str) {
    assert!(
        !text.starts_with("__READ_ERROR__"),
        "{label}: {text}"
    );
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

pub fn require_match(text: &str, pattern: &str, label: &str) {
    assert!(
        !text.starts_with("__READ_ERROR__"),
        "{label}: {text}"
    );
    assert!(matches(text, pattern), "{label}: missing /{pattern}/");
}

pub fn require_absent(text: &str, pattern: &str, label: &str) {
    assert!(
        !text.starts_with("__READ_ERROR__"),
        "{label}: {text}"
    );
    assert!(!matches(text, pattern), "{label}: forbidden /{pattern}/");
}

pub fn require_locale_key(rel_template: &str, key: &str) {
    for locale in LOCALES {
        let path = rel_template.replace("{locale}", locale);
        let catalog = read(&path);
        assert!(
            !catalog.starts_with("__READ_ERROR__"),
            "{locale}: {catalog}"
        );
        assert!(
            catalog.contains(&format!("{key} =")),
            "{locale} misses {key} in {path}"
        );
    }
}

pub fn require_locale_key_line(rel_template: &str, key: &str) {
    for locale in LOCALES {
        let path = rel_template.replace("{locale}", locale);
        let catalog = read(&path);
        assert!(
            !catalog.starts_with("__READ_ERROR__"),
            "{locale}: {catalog}"
        );
        let prefix = format!("{key} =");
        let found = catalog.lines().any(|line| line.starts_with(&prefix));
        assert!(found, "{locale} misses {key} in {path}");
    }
}

pub fn require_locale_line_contains(rel_template: &str, key: &str, needle: &str) {
    for locale in LOCALES {
        let path = rel_template.replace("{locale}", locale);
        let catalog = read(&path);
        let prefix = format!("{key} = ");
        let line = match catalog.lines().find(|entry| entry.starts_with(&prefix)) {
            Some(entry) => entry.to_string(),
            None => String::new(),
        };
        assert!(
            !line.is_empty(),
            "{locale} is missing {key} in {path}"
        );
        assert!(
            line.contains(needle),
            "{locale} {key} must contain {needle}"
        );
    }
}

pub fn json_i64(value: Option<&serde_json::Value>) -> i64 {
    match value {
        Some(item) => match item.as_i64() {
            Some(number) => number,
            None => match item.as_f64() {
                Some(number) => number as i64,
                None => 0,
            },
        },
        None => 0,
    }
}
