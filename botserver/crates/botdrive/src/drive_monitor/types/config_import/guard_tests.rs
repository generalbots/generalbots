//! Guards for the retired `config.csv` (#3240).
//!
//! Only the importer and files in [`ALLOWED_MENTIONS`] may mention the file.
//! The retired sync entry point must stay absent. BotBook CI checks the key table.

use std::path::{Path, PathBuf};

/// Files that may name `config.csv` without reading it.
const ALLOWED_MENTIONS: [(&str, &str); 3] = [
    (
        "drive_monitor/types/classify_file.rs",
        "classifies the object so the importer can find it",
    ),
    (
        "drive_monitor/types/classify_tests.rs",
        "pins that classification",
    ),
    (
        "drive_monitor/types/mod.rs",
        "declares the importer module and names it in one comment",
    ),
];

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Every `.rs` file under `root`, as (relative path, contents).
fn rust_sources(root: &Path) -> Vec<(String, String)> {
    let mut found = Vec::new();
    collect(root, "rs", root, &mut found);
    found
}

fn collect(dir: &Path, extension: &str, root: &Path, out: &mut Vec<(String, String)>) {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) => {
            log::warn!("guard: cannot read {}: {err}", dir.display());
            return;
        }
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, extension, root, out);
            continue;
        }
        if path.extension().and_then(|ext| ext.to_str()) != Some(extension) {
            continue;
        }
        let relative = path
            .strip_prefix(root)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        match std::fs::read_to_string(&path) {
            Ok(text) => out.push((relative, text)),
            Err(err) => log::warn!("guard: cannot read {}: {err}", path.display()),
        }
    }
}

#[test]
fn config_csv_is_mentioned_only_where_the_allowlist_says() {
    for (file, text) in rust_sources(&manifest_dir().join("src")) {
        if !text.contains("config.csv") {
            continue;
        }
        let is_importer = file.starts_with("drive_monitor/types/config_import/");
        let allowed = ALLOWED_MENTIONS.iter().any(|(path, _)| *path == file);
        assert!(
            is_importer || allowed,
            "{file} mentions config.csv: either move the read into the importer or \
             add the file to ALLOWED_MENTIONS with the reason it does not read the file"
        );
    }
}

#[test]
fn the_live_sync_entry_point_is_gone_not_commented_out() {
    for (file, text) in rust_sources(&manifest_dir().join("src")) {
        // This guard is the one file allowed to spell the retired entry point:
        // the needle below is the assertion.
        if file.ends_with("guard_tests.rs") {
            continue;
        }
        assert!(
            !text.contains("sync_bot_config("),
            "{file} still defines or calls sync_bot_config; the shim replaced it (#3240)"
        );
    }
}
