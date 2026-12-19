//! Shared test support for batch 27.

use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};

pub mod issue_3476;
pub mod issue_3477;
pub mod issue_3477_source;
pub mod issue_3480;
pub mod issue_3483;
pub mod issue_3487;
pub mod issue_3488;
pub mod issue_3489;
pub mod issue_3490;

pub mod brush_history;
pub mod brush_model;
pub mod brush_render;
pub mod chat_model;
pub mod chips_model;
pub mod preview_model;
pub mod timeline_model;

pub fn repo_root() -> PathBuf {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::canonicalize(&base).unwrap_or(base)
}

pub fn read_repo(rel: &str) -> String {
    let path = repo_root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "cannot read {}: {error}", path.display());
            String::new()
        }
    }
}

pub fn compile_regex(pattern: &str) -> Regex {
    match Regex::new(pattern) {
        Ok(re) => re,
        Err(error) => {
            assert!(false, "invalid regex {pattern:?}: {error}");
            match Regex::new("") {
                Ok(re) => re,
                Err(_) => loop {},
            }
        }
    }
}

pub fn count_occurrences(haystack: &str, needle: &str) -> usize {
    if needle.is_empty() {
        return 0;
    }
    haystack.matches(needle).count()
}

pub const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];
