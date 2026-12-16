//! Shared helpers for `ui-tests-batch-72`.
//!
//! The JavaScript regressions were standalone Node scripts reading repository
//! files and exercising shipped modules in a VM. These helpers locate the repo
//! root, read files and evaluate static source/locale contracts without
//! spawning Node or Python.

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

pub fn read(rel: &str) -> Result<String, String> {
    let path = repo_root().join(rel);
    fs::read_to_string(&path).map_err(|error| format!("cannot read {}: {error}", path.display()))
}

pub fn suite(rel: &str) -> Result<String, String> {
    read(&format!("botui/ui/suite/{rel}"))
}

pub fn require_text(text: &str, needle: &str, label: &str) -> Result<(), String> {
    assert!(
        text.contains(needle),
        "{label}: missing literal {needle:?}"
    );
    Ok(())
}

pub fn require_match(text: &str, pattern: &str, label: &str) -> Result<(), String> {
    let re = Regex::new(pattern).map_err(|error| format!("bad regex {pattern}: {error}"))?;
    assert!(re.is_match(text), "{label}: missing /{pattern}/");
    Ok(())
}

pub fn require_absent(text: &str, pattern: &str, label: &str) -> Result<(), String> {
    let re = Regex::new(pattern).map_err(|error| format!("bad regex {pattern}: {error}"))?;
    assert!(!re.is_match(text), "{label}: unexpected /{pattern}/");
    Ok(())
}

pub fn require_locale_key(rel_template: &str, key: &str) -> Result<(), String> {
    for locale in LOCALES {
        let path = rel_template.replace("{locale}", locale);
        let catalog = read(&path)?;
        assert!(
            catalog.contains(&format!("{key} =")),
            "{locale} misses {key} in {path}"
        );
    }
    Ok(())
}

pub fn occurrences(text: &str, needle: &str) -> usize {
    text.matches(needle).count()
}
