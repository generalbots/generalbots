use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub mod business_areas;
pub mod close_all;
pub mod edition_precedence;
pub mod mail_compose_close;
pub mod mail_template_compose;
pub mod office_maps;
pub mod office_notice;
pub mod office_outcome;
pub mod office_tests;
pub mod edition_tests;
pub mod people_dedupe;

/// Locate the repository root from GB_ROOT, cwd or the test executable path.
pub fn repo_root() -> PathBuf {
    if let Ok(root) = env::var("GB_ROOT") {
        if !root.is_empty() {
            return PathBuf::from(root);
        }
    }
    let mut candidates = Vec::new();
    if let Ok(cwd) = env::current_dir() {
        candidates.push(cwd);
    }
    if let Ok(exe) = env::current_exe() {
        let mut cursor = exe.parent().map(Path::to_path_buf);
        while let Some(path) = cursor {
            candidates.push(path.clone());
            cursor = path.parent().map(Path::to_path_buf);
        }
    }
    for candidate in candidates {
        let mut cursor: Option<&Path> = Some(candidate.as_path());
        while let Some(dir) = cursor {
            if dir.join("botui/ui/suite").is_dir() {
                return dir.to_path_buf();
            }
            cursor = dir.parent();
        }
    }
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn read(root: &Path, rel: &str) -> String {
    match fs::read_to_string(root.join(rel)) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "could not read {rel}: {error}");
            String::new()
        }
    }
}

pub fn check(condition: bool, label: &str) {
    assert!(condition, "{label}");
}

pub fn replace_ws(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_space = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            in_space = true;
        } else {
            if in_space && !out.is_empty() {
                out.push(' ');
            }
            in_space = false;
            out.push(ch);
        }
    }
    out
}
