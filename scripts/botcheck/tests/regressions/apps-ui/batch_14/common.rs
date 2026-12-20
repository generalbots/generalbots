use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// Collects assertion failures like the JS harnesses' `passed`/`failed`.
pub struct Checks {
    passed: usize,
    failed: Vec<String>,
}

impl Checks {
    pub fn new() -> Self {
        Self {
            passed: 0,
            failed: Vec::new(),
        }
    }

    pub fn check(&mut self, condition: bool, label: &str) {
        if condition {
            self.passed += 1;
        } else {
            self.failed.push(label.to_string());
        }
    }

    pub fn check_eq<T: PartialEq + std::fmt::Debug>(&mut self, actual: T, expected: T, label: &str) {
        if actual == expected {
            self.passed += 1;
        } else {
            self.failed.push(format!("{label}: expected {expected:?}, got {actual:?}"));
        }
    }

    pub fn finish(self, suite: &str) {
        assert!(
            self.failed.is_empty(),
            "{suite}: {} failed, {} passed\nFAILS:\n{}",
            self.failed.len(),
            self.passed,
            self.failed.join("\n")
        );
    }
}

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
            if dir.join("botui/ui/suite").is_dir() && dir.join("botlib/locales").is_dir() {
                return dir.to_path_buf();
            }
            cursor = dir.parent();
        }
    }
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn read_rel(rel: &str) -> String {
    let path = find_root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "read {}: {error}", path.display());
            String::new()
        }
    }
}
