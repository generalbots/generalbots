//! Shared helpers for `ui-tests-batch-51`.
//!
//! The original JavaScript suites in `botui/ui/suite/tests/` either read the
//! shipped source files or drive the shipped modules over a tiny DOM/VM. These
//! helpers locate the repository, read source files and collect every failed
//! assertion so one Rust test reports all broken contracts at once.

use regex::Regex;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

pub fn repo_root() -> PathBuf {
    if let Some(manifest) = option_env!("CARGO_MANIFEST_DIR") {
        let base = Path::new(manifest).join("../..");
        if base.join("botui").is_dir() {
            return base;
        }
    }
    if let Ok(root) = env::var("GB_ROOT") {
        if !root.is_empty() && Path::new(&root).join("botui").is_dir() {
            return PathBuf::from(root);
        }
    }
    if let Ok(cwd) = env::current_dir() {
        let mut cursor: Option<&Path> = Some(cwd.as_path());
        while let Some(dir) = cursor {
            if dir.join("botui").is_dir() && dir.join("botserver").is_dir() {
                return dir.to_path_buf();
            }
            cursor = dir.parent();
        }
    }
    PathBuf::from(".")
}

pub fn read_repo(relative: &str) -> Result<String, String> {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).map_err(|error| format!("cannot read {}: {error}", path.display()))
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
            Err(error) => self.check(false, format!("{label}: invalid regex {pattern:?}: {error}")),
        }
    }

    pub fn rejects(&mut self, text: &str, pattern: &str, label: impl Into<String>) {
        let label = label.into();
        match Regex::new(pattern) {
            Ok(re) => self.check(!re.is_match(text), format!("{label}: forbidden regex {pattern:?} matched")),
            Err(error) => self.check(false, format!("{label}: invalid regex {pattern:?}: {error}")),
        }
    }

    pub fn finish(self, suite: &str) -> Result<(), String> {
        if self.failures.is_empty() {
            return Ok(());
        }
        let mut message = format!("{suite}: {} failed, {} passed", self.failures.len(), self.passed);
        for failure in &self.failures {
            message.push_str("\nFAIL ");
            message.push_str(failure);
        }
        Err(message)
    }
}

pub fn strip_tags(html: &str) -> String {
    match Regex::new(r"<[^>]*>") {
        Ok(re) => re.replace_all(html, " ").into_owned(),
        Err(_) => html.to_string(),
    }
}
