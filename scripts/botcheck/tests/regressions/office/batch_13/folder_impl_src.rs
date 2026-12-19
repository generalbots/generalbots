//! Converted feature test module (was `ui-tests-batch-13` / `src/bin/ui_tests_batch_13/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports of offline UI tests batch 13 (#3571, #3743, #3767, #4138).
//!
//! Mapped JavaScript tests (`scripts/botcheck/pending.txt` lines 97-104):
//!   - botui/tests/shared_link_timer.test.js
//!   - botui/tests/sheet_boot_resilience.test.js
//!   - botui/tests/sheet_modules.test.js
//!   - botui/tests/sheet_sort.test.js
//!   - botui/tests/sheet_sort_selection_scope.test.js
//!   - botui/tests/sheet_sort_ui.test.js
//!   - botui/tests/suggestion_authority.test.js
//!   - botui/tests/test_entry_paths.test.js
//!
//! The original assertions and fixtures live in these tests. DOM, timer,
//! fetch and spreadsheet module behavior are reimplemented in Rust instead of
//! spawning Node or Python.

use std::path::{Path, PathBuf};

pub mod mini_dom;
pub mod shared_link_timer;
pub mod sheet_boot;
pub mod sheet_modules;
pub mod sheet_sort;
pub mod sheet_sort_ui;
pub mod suggestion_authority;

/// Locate the repository root without relying on the process working dir.
pub fn repo_root() -> PathBuf {
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let start = PathBuf::from(manifest);
        if let Some(root) = find_root(&start) {
            return root;
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        if let Some(root) = find_root(&cwd) {
            return root;
        }
        return cwd;
    }
    PathBuf::from(".")
}

fn find_root(start: &Path) -> Option<PathBuf> {
    let mut cursor = Some(start);
    while let Some(dir) = cursor {
        if dir.join("botui").join("package.json").is_file() {
            return Some(dir.to_path_buf());
        }
        cursor = dir.parent();
    }
    None
}

pub fn read_repo(rel: &str) -> Result<String, String> {
    let path = repo_root().join(rel);
    std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

pub fn read_bytes_repo(rel: &str) -> Result<Vec<u8>, String> {
    let path = repo_root().join(rel);
    std::fs::read(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}
