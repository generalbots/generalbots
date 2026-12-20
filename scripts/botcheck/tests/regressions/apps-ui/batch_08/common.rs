use regex::Regex;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// Locate the repository root from GB_ROOT, the current directory or the
/// executable path, without relying on any external process.
pub fn root() -> PathBuf {
    if let Ok(value) = env::var("GB_ROOT") {
        if !value.is_empty() {
            return PathBuf::from(value);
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
            if dir.join("botui/ui/suite").is_dir() || dir.join("issues/app-contracts").is_dir() {
                return dir.to_path_buf();
            }
            cursor = dir.parent();
        }
    }
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn read_abs(path: &Path) -> Result<String, String> {
    fs::read_to_string(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))
}

pub fn read_repo(relative: &str) -> Result<String, String> {
    read_abs(&root().join(relative))
}

pub fn regex(pattern: &str) -> Result<Regex, String> {
    Regex::new(pattern).map_err(|error| format!("invalid regex {pattern}: {error}"))
}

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

    pub fn finish(self, name: &str) -> Result<(), String> {
        if self.failed == 0 {
            return Ok(());
        }
        let detail = self
            .failures
            .iter()
            .take(20)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n  ");
        Err(format!(
            "{name}: {} passed, {} failed\n  {detail}",
            self.passed, self.failed
        ))
    }
}
