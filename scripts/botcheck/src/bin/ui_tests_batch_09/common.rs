use regex::Regex;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// Locate the repository root without spawning any external process.
pub fn find_root() -> PathBuf {
    if let Ok(root) = env::var("GB_ROOT") {
        if !root.is_empty() {
            return PathBuf::from(root);
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = env::current_dir() {
        candidates.push(cwd);
    }
    if let Ok(exe) = env::current_exe() {
        let mut parent = exe.parent().map(Path::to_path_buf);
        while let Some(path) = parent {
            candidates.push(path.clone());
            parent = path.parent().map(Path::to_path_buf);
        }
    }
    for candidate in candidates {
        let mut cursor: Option<&Path> = Some(candidate.as_path());
        while let Some(dir) = cursor {
            if dir.join("botui/ui/suite").is_dir() && dir.join("botui/tests").is_dir() {
                return dir.to_path_buf();
            }
            cursor = dir.parent();
        }
    }
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn root_path(rel: &str) -> PathBuf {
    find_root().join(rel)
}

pub fn read_rel(rel: &str) -> Result<String, String> {
    let path = root_path(rel);
    fs::read_to_string(&path).map_err(|error| format!("cannot read {}: {error}", path.display()))
}

pub fn path_exists(rel: &str) -> bool {
    root_path(rel).exists()
}

pub fn regex(pattern: &str) -> Result<Regex, String> {
    Regex::new(pattern).map_err(|error| format!("invalid regex {pattern}: {error}"))
}

/// Collects assertion failures like the JS harnesses' `passed`/`failed`.
pub struct Checks {
    passed: usize,
    failed: usize,
    failures: Vec<String>,
}

impl Checks {
    pub fn new() -> Self {
        Self {
            passed: 0,
            failed: 0,
            failures: Vec::new(),
        }
    }

    pub fn check(&mut self, condition: bool, label: impl Into<String>) {
        if condition {
            self.passed += 1;
        } else {
            self.failed += 1;
            self.failures.push(label.into());
        }
    }

    pub fn check_eq<T: PartialEq + std::fmt::Debug>(
        &mut self,
        actual: T,
        expected: T,
        label: &str,
    ) {
        if actual == expected {
            self.passed += 1;
        } else {
            self.failed += 1;
            self.failures
                .push(format!("{label}: expected {expected:?}, got {actual:?}"));
        }
    }

    pub fn finish(self, suite: &str) -> Result<(), String> {
        if self.failed == 0 {
            return Ok(());
        }
        let detail = self
            .failures
            .iter()
            .take(30)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n  ");
        Err(format!(
            "{suite}: {} failed, {} passed\n  {detail}",
            self.failed, self.passed
        ))
    }
}
