//! Shared helpers for `ui-tests-batch-70`.
//!
//! The original JavaScript tests were standalone Node scripts reading files
//! relative to the repository root. These helpers locate the repository from
//! `CARGO_MANIFEST_DIR` (`scripts/botcheck`) and collect failures so each
//! `#[test]` reports every broken contract at once.

use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};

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
    if let Ok(mut current) = std::env::current_dir() {
        loop {
            if current.join("botui/ui/suite").is_dir() {
                return current;
            }
            match current.parent() {
                Some(parent) => current = parent.to_path_buf(),
                None => break,
            }
        }
    }
    PathBuf::from(".")
}

pub fn read_opt(rel: &str) -> Option<String> {
    fs::read_to_string(repo_root().join(rel)).ok()
}

pub fn suite(rel: &str) -> String {
    match read_opt(&format!("botui/ui/suite/{rel}")) {
        Some(text) => text,
        None => String::new(),
    }
}

pub fn regex(pattern: &str) -> Option<Regex> {
    Regex::new(pattern).ok()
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

    pub fn contains(&mut self, text: &str, needle: &str, label: impl Into<String>) {
        let label = label.into();
        self.check(
            text.contains(needle),
            format!("{label}: missing literal {needle:?}"),
        );
    }

    pub fn matches(&mut self, text: &str, pattern: &str, label: impl Into<String>) {
        let label = label.into();
        match Regex::new(pattern) {
            Ok(re) => self.check(re.is_match(text), format!("{label}: missing regex {pattern:?}")),
            Err(error) => self
                .failures
                .push(format!("{label}: invalid regex {pattern:?}: {error}")),
        }
    }

    pub fn rejects(&mut self, text: &str, pattern: &str, label: impl Into<String>) {
        let label = label.into();
        match Regex::new(pattern) {
            Ok(re) => self.check(
                !re.is_match(text),
                format!("{label}: forbidden regex {pattern:?} matched"),
            ),
            Err(error) => self
                .failures
                .push(format!("{label}: invalid regex {pattern:?}: {error}")),
        }
    }

    pub fn file_contains(&mut self, rel: &str, needle: &str, label: impl Into<String>) {
        let text = suite(rel);
        self.contains(&text, needle, label);
    }

    pub fn file_matches(&mut self, rel: &str, pattern: &str, label: impl Into<String>) {
        let text = suite(rel);
        self.matches(&text, pattern, label);
    }

    pub fn file_rejects(&mut self, rel: &str, pattern: &str, label: impl Into<String>) {
        let text = suite(rel);
        self.rejects(&text, pattern, label);
    }

    pub fn finish(self, suite_name: &str) {
        if !self.failures.is_empty() {
            let mut message = format!(
                "{suite_name}: {} failed, {} passed",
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
}

pub fn read_repo(rel: &str) -> String {
    match read_opt(rel) {
        Some(text) => text,
        None => String::new(),
    }
}

pub fn strip_css_comments(css: &str) -> String {
    let mut out = String::new();
    let mut rest = css;
    loop {
        match rest.find("/*") {
            Some(start) => {
                out.push_str(&rest[..start]);
                match rest[start + 2..].find("*/") {
                    Some(end) => rest = &rest[start + 2 + end + 2..],
                    None => return out,
                }
            }
            None => {
                out.push_str(rest);
                return out;
            }
        }
    }
}

pub fn path_exists(rel: &str) -> bool {
    Path::new(&repo_root().join(rel)).exists()
}
