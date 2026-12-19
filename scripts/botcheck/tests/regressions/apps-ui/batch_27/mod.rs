//! Shared test support for batch 27.

use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};

pub use super::folder_impl_src::batch::issue_3476;
pub use super::folder_impl_src::batch::issue_3477;
pub use super::folder_impl_src::batch::issue_3477_source;
pub use super::folder_impl_src::batch::issue_3480;
pub use super::folder_impl_src::batch::issue_3483;
pub use super::folder_impl_src::batch::issue_3487;
pub use super::folder_impl_src::batch::issue_3488;
pub use super::folder_impl_src::batch::issue_3489;
pub use super::folder_impl_src::batch::issue_3490;

pub use super::folder_impl_src::batch::brush_history;
pub use super::folder_impl_src::batch::brush_model;
pub use super::folder_impl_src::batch::brush_render;
pub use super::folder_impl_src::batch::chat_model;
pub use super::folder_impl_src::batch::chips_model;
pub use super::folder_impl_src::batch::preview_model;
pub use super::folder_impl_src::batch::timeline_model;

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
