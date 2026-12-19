#![cfg(test)]

use std::fs;
use std::path::{Path, PathBuf};

pub fn repo_root() -> PathBuf {
    if let Ok(root) = std::env::var("GB_ROOT") {
        if !root.is_empty() {
            return PathBuf::from(root);
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd);
    }
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."));
    for candidate in candidates {
        let mut cursor: Option<&Path> = Some(candidate.as_path());
        while let Some(dir) = cursor {
            if dir.join("botui/ui/suite").is_dir() {
                return fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
            }
            cursor = dir.parent();
        }
    }
    PathBuf::from(".")
}

pub fn read_rel(relative: &str) -> Result<String, String> {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))
}

pub fn count_occurrences(source: &str, needle: &str) -> usize {
    if needle.is_empty() {
        return 0;
    }
    source.matches(needle).count()
}

pub fn line_count(source: &str) -> usize {
    source.lines().count()
}

pub fn require(condition: bool, message: impl Into<String>) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(message.into())
    }
}
