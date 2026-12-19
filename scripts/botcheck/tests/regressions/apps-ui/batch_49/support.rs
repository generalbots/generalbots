//! Shared path and text helpers for the batch-49 UI test port.

use regex::Regex;
use std::path::{Path, PathBuf};

pub fn repo_root() -> PathBuf {
    if let Ok(root) = std::env::var("GB_ROOT") {
        if !root.trim().is_empty() {
            return PathBuf::from(root);
        }
    }
    if let Some(manifest) = option_env!("CARGO_MANIFEST_DIR") {
        let candidate = Path::new(manifest).join("..").join("..");
        if candidate.join("botui/ui/suite").is_dir() {
            return candidate;
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        let mut cursor: Option<&Path> = Some(cwd.as_path());
        while let Some(dir) = cursor {
            if dir.join("botui/ui/suite").is_dir() {
                return dir.to_path_buf();
            }
            cursor = dir.parent();
        }
    }
    PathBuf::from(".")
}

pub fn suite_path(rel: &str) -> PathBuf {
    repo_root().join("botui/ui/suite").join(rel)
}

pub fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => { assert!(false, "failed to read {}: {error}", path.display()); loop {} },
    }
}

pub fn read_suite(rel: &str) -> String {
    let path = suite_path(rel);
    match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => { assert!(false, "failed to read {}: {error}", path.display()); loop {} },
    }
}

pub fn regex(pattern: &str) -> Regex {
    match Regex::new(pattern) {
        Ok(value) => value,
        Err(error) => { assert!(false, "invalid regex {pattern:?}: {error}"); loop {} },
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
    assert!(
        !matches(text, pattern),
        "{label}: unexpected /{pattern}/"
    );
}
