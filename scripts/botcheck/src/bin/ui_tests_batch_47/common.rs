//! Shared repository helpers for batch 47.

use std::fs;
use std::path::{Path, PathBuf};
pub trait OrAssert<T> {
    fn or_assert(self, message: &str) -> T;
}

impl<T> OrAssert<T> for Option<T> {
    fn or_assert(self, message: &str) -> T {
        match self {
            Some(value) => value,
            None => {
                assert!(false, "{message}");
                loop {}
            }
        }
    }
}

impl<T, E: std::fmt::Display> OrAssert<T> for Result<T, E> {
    fn or_assert(self, message: &str) -> T {
        match self {
            Ok(value) => value,
            Err(error) => {
                assert!(false, "{message}: {error}");
                loop {}
            }
        }
    }
}

pub const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

pub fn repo_root() -> PathBuf {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::canonicalize(&base).unwrap_or(base)
}

pub fn read_repo(rel: &str) -> String {
    let path = repo_root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => { assert!(false, "cannot read {}: {error}", path.display()); loop {} },
    }
}

pub fn repo_file_exists(rel: &str) -> bool {
    repo_root().join(rel).is_file()
}