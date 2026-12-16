use regex::Regex;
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
    let mut current = match std::env::current_dir() {
        Ok(path) => path,
        Err(error) => {
            assert!(false, "cannot resolve current directory: {error}");
            PathBuf::from(".")
        }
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

pub fn is_match(text: &str, pattern: &str) -> bool {
    match Regex::new(pattern) {
        Ok(compiled) => compiled.is_match(text),
        Err(error) => {
            assert!(false, "invalid regex {pattern}: {error}");
            false
        }
    }
}

pub fn require_match(text: &str, pattern: &str, label: &str) {
    assert!(is_match(text, pattern), "{label}: missing /{pattern}/");
}

pub fn require_text(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

pub fn require_absent(text: &str, pattern: &str, label: &str) {
    assert!(!is_match(text, pattern), "{label}: unexpected /{pattern}/");
}

pub fn require_locale_key(rel_template: &str, key: &str) {
    for locale in LOCALES {
        let path = rel_template.replace("{locale}", locale);
        let catalog = read(&path);
        assert!(
            catalog.contains(&format!("{key} =")),
            "{locale} misses {key} in {path}"
        );
    }
}

pub fn count_matches(text: &str, pattern: &str) -> usize {
    match Regex::new(pattern) {
        Ok(compiled) => compiled.find_iter(text).count(),
        Err(error) => {
            assert!(false, "invalid regex {pattern}: {error}");
            0
        }
    }
}

pub fn dir_files(rel: &str) -> Vec<String> {
    let path = repo_root().join(rel);
    let entries = match fs::read_dir(&path) {
        Ok(iter) => iter,
        Err(error) => {
            assert!(false, "cannot list {}: {error}", path.display());
            return Vec::new();
        }
    };
    let mut names = Vec::new();
    for entry in entries {
        match entry {
            Ok(item) => names.push(item.file_name().to_string_lossy().to_string()),
            Err(error) => assert!(false, "cannot read entry in {}: {error}", path.display()),
        }
    }
    names.sort();
    names
}
