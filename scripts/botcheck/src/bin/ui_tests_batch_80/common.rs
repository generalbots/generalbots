//! Shared helpers for `ui-tests-batch-80`.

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
    let mut dir = match std::env::current_dir() {
        Ok(value) => value,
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

pub fn read_text(root: &Path, rel: &str) -> Result<String, String> {
    fs::read_to_string(root.join(rel)).map_err(|err| format!("cannot read {rel}: {err}"))
}

pub fn regex(pattern: &str) -> Option<Regex> {
    match Regex::new(pattern) {
        Ok(compiled) => Some(compiled),
        Err(_) => None,
    }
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
        let matched = match regex(pattern) {
            Some(re) => re.is_match(text),
            None => {
                self.failures
                    .push(format!("{label}: invalid regex {pattern:?}"));
                return;
            }
        };
        self.check(matched, format!("{label}: missing regex {pattern:?}"));
    }

    pub fn rejects_in(&mut self, text: &str, pattern: &str, label: impl Into<String>) {
        let label = label.into();
        let matched = match regex(pattern) {
            Some(re) => re.is_match(text),
            None => {
                self.failures
                    .push(format!("{label}: invalid regex {pattern:?}"));
                return;
            }
        };
        self.check(!matched, format!("{label}: forbidden regex {pattern:?} matched"));
    }

    pub fn read(&mut self, root: &Path, rel: &str) -> String {
        match read_text(root, rel) {
            Ok(text) => text,
            Err(error) => {
                self.failures.push(error);
                String::new()
            }
        }
    }

    pub fn file_contains(
        &mut self,
        root: &Path,
        rel: &str,
        needle: &str,
        label: impl Into<String>,
    ) {
        let text = self.read(root, rel);
        self.contains_in(&text, needle, label);
    }

    pub fn file_matches(
        &mut self,
        root: &Path,
        rel: &str,
        pattern: &str,
        label: impl Into<String>,
    ) {
        let text = self.read(root, rel);
        self.matches_in(&text, pattern, label);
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
            assert!(self.failures.is_empty(), "{message}");
        }
    }
}
