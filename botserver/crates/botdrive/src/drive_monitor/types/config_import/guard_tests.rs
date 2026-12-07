//! Guards for the retired `config.csv` (#3240).
//!
//! Two invariants, both checked against the real trees so a future edit cannot
//! quietly bring the file back:
//!
//! 1. `config.csv` is read in exactly one place — this importer. A new file that
//!    mentions it fails here until it is added to [`ALLOWED_MENTIONS`] with a
//!    reason, and no code may reintroduce the `sync_bot_config` entry point.
//! 2. BotBook advertises no key without an owner: every key in the
//!    `config-keys` table must exist in [`KEY_ROWS`].

use std::path::{Path, PathBuf};

use super::mapping::key_mapping;

/// Files that may name `config.csv` without reading it.
const ALLOWED_MENTIONS: [(&str, &str); 4] = [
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
    (
        "drive_handlers/move_file.rs",
        "bot creation seeds an empty legacy file; removing the seed is a follow-up",
    ),
];

const DOCS_BEGIN: &str = "<!-- config-keys:begin -->";
const DOCS_END: &str = "<!-- config-keys:end -->";

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn repo_root() -> PathBuf {
    manifest_dir()
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_else(|| manifest_dir())
}

/// Every `.rs` file under `root`, as (relative path, contents).
fn rust_sources(root: &Path) -> Vec<(String, String)> {
    let mut found = Vec::new();
    collect(root, "rs", root, &mut found);
    found
}

/// Every `.md` file under `root`, as (path, contents).
fn markdown_sources(root: &Path) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    collect_md(root, &mut found);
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

fn collect_md(dir: &Path, out: &mut Vec<(PathBuf, String)>) {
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
            collect_md(&path, out);
            continue;
        }
        if path.extension().and_then(|ext| ext.to_str()) != Some("md") {
            continue;
        }
        match std::fs::read_to_string(&path) {
            Ok(text) => out.push((path, text)),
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

#[test]
fn botbook_advertises_no_key_without_an_owner() {
    let docs = repo_root().join("botbook").join("src");
    let mut blocks = 0;
    let mut seen = 0;
    for (path, text) in markdown_sources(&docs) {
        if !text.contains(DOCS_BEGIN) {
            continue;
        }
        blocks += 1;
        for key in keys_in_block(&text) {
            seen += 1;
            assert!(
                key_mapping(&key).is_some(),
                "{} advertises '{key}', which the importer has no owner for",
                path.display()
            );
        }
    }
    assert_eq!(blocks, 1, "exactly one BotBook page carries the key table");
    assert!(
        seen > 80,
        "the table must list the documented keys, saw {seen}"
    );
}

/// Keys of the `| `key` | owner | ...` rows between the markers.
fn keys_in_block(text: &str) -> Vec<String> {
    let start = text.find(DOCS_BEGIN).map(|index| index + DOCS_BEGIN.len());
    let end = text.find(DOCS_END);
    let (start, end) = match (start, end) {
        (Some(start), Some(end)) if end > start => (start, end),
        _ => return Vec::new(),
    };
    text[start..end]
        .lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("| `")?;
            let key = rest.split('`').next()?;
            Some(key.trim().to_string())
        })
        .collect()
}
