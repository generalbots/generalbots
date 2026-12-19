//! Shared helpers for `ui-tests-batch-67`.
//!
//! These mirror the small harness used by the offline botui regression scripts:
//! locate the repository root and collect every failed assertion so one
//! `#[test]` reports all broken contracts at once.

use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};

pub const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

pub fn repo_root() -> PathBuf {
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let path = PathBuf::from(manifest);
        if let Some(root) = path.parent().and_then(|parent| parent.parent()) {
            if root.join("botui").is_dir() || root.join("botserver").is_dir() {
                return root.to_path_buf();
            }
        }
    }
    let mut dir = match std::env::current_dir() {
        Ok(path) => path,
        Err(_) => PathBuf::from("."),
    };
    loop {
        if dir.join("botui").is_dir() && dir.join("botserver").is_dir() {
            return dir;
        }
        if !dir.pop() {
            break;
        }
    }
    PathBuf::from(".")
}

pub fn read_text(root: &Path, rel: &str) -> String {
    match fs::read_to_string(root.join(rel)) {
        Ok(text) => text,
        Err(_) => String::new(),
    }
}

pub fn path_exists(root: &Path, rel: &str) -> bool {
    root.join(rel).exists()
}

pub struct Checks {
    passed: usize,
    failures: Vec<String>,
}

impl Checks {
    pub fn new() -> Self {
        Self {
            passed: 0,
            failures: Vec::new(),
        }
    }

    pub fn check(&mut self, condition: bool, label: impl Into<String>) {
        if condition {
            self.passed += 1;
        } else {
            self.failures.push(label.into());
        }
    }

    pub fn contains_in(&mut self, text: &str, needle: &str, label: impl Into<String>) {
        let label = label.into();
        self.check(
            text.contains(needle),
            format!("{label}: missing literal {needle:?}"),
        );
    }

    pub fn matches_in(&mut self, text: &str, pattern: &str, label: impl Into<String>) {
        let label = label.into();
        match Regex::new(pattern) {
            Ok(re) => self.check(re.is_match(text), format!("{label}: missing regex {pattern:?}")),
            Err(err) => self.check(false, format!("{label}: invalid regex {pattern:?}: {err}")),
        }
    }

    pub fn rejects_in(&mut self, text: &str, pattern: &str, label: impl Into<String>) {
        let label = label.into();
        match Regex::new(pattern) {
            Ok(re) => self.check(
                !re.is_match(text),
                format!("{label}: forbidden regex {pattern:?} matched"),
            ),
            Err(err) => self.check(false, format!("{label}: invalid regex {pattern:?}: {err}")),
        }
    }

    pub fn file_contains(
        &mut self,
        root: &Path,
        rel: &str,
        needle: &str,
        label: impl Into<String>,
    ) {
        let text = read_text(root, rel);
        self.contains_in(&text, needle, label);
    }

    pub fn file_matches(
        &mut self,
        root: &Path,
        rel: &str,
        pattern: &str,
        label: impl Into<String>,
    ) {
        let text = read_text(root, rel);
        self.matches_in(&text, pattern, label);
    }

    pub fn file_rejects(
        &mut self,
        root: &Path,
        rel: &str,
        pattern: &str,
        label: impl Into<String>,
    ) {
        let text = read_text(root, rel);
        self.rejects_in(&text, pattern, label);
    }

    pub fn finish(self, suite: &str) {
        if self.failures.is_empty() {
            return;
        }
        let mut message = format!(
            "{suite}: {} failed, {} passed",
            self.failures.len(),
            self.passed
        );
        for failure in &self.failures {
            message.push_str("\nFAIL ");
            message.push_str(failure);
        }
        assert!(self.failures.is_empty(), "{message}");
    }
}
