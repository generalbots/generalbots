//! Shared helpers for `ui-tests-batch-01`.
//!
//! The original JavaScript checks were standalone Node scripts that read files
//! relative to `botui/tests/`. These helpers locate the repository root from
//! `CARGO_MANIFEST_DIR` (`scripts/botcheck`) and collect failures so one
//! `#[test]` can report every broken contract at once.

use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};

pub const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

pub fn repo_root() -> PathBuf {
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let path = PathBuf::from(manifest);
        if let Some(root) = path.parent().and_then(|p| p.parent()) {
            if root.join("botui").is_dir() || root.join("botserver").is_dir() {
                return root.to_path_buf();
            }
        }
    }
    let mut dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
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
    let path = root.join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) => {
            assert!(false, "cannot read {}: {err}", path.display());
            String::new()
        }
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
        let re = match Regex::new(pattern) {
            Ok(re) => re,
            Err(err) => {
                assert!(false, "invalid regex {pattern:?}: {err}");
                return;
            }
        };
        self.check(re.is_match(text), format!("{label}: missing regex {pattern:?}"));
    }

    pub fn rejects_in(&mut self, text: &str, pattern: &str, label: impl Into<String>) {
        let label = label.into();
        let re = match Regex::new(pattern) {
            Ok(re) => re,
            Err(err) => {
                assert!(false, "invalid regex {pattern:?}: {err}");
                return;
            }
        };
        self.check(
            !re.is_match(text),
            format!("{label}: forbidden regex {pattern:?} matched"),
        );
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
        if !self.failures.is_empty() {
            let mut message = format!(
                "{suite}: {} failed, {} passed",
                self.failures.len(),
                self.passed
            );
            for failure in &self.failures {
                message.push_str("\nFAIL ");
                message.push_str(failure);
            }
            assert!(false, "{message}");
        }
    }
}
