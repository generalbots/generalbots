//! Unit tests for workspace, ownership and registry derivation parsers.

use super::{parse_ownership, parse_registry_entry_ids, parse_workspace_members};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_root(prefix: &str) -> Result<PathBuf, String> {
    let base = env::temp_dir();
    for _ in 0..1000 {
        let counter = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
        let nanos = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(duration) => duration.as_nanos(),
            Err(_) => 0,
        };
        let dir = base.join(format!(
            "{prefix}-{}-{nanos}-{counter}",
            std::process::id()
        ));
        if fs::create_dir(&dir).is_ok() {
            return Ok(dir);
        }
    }
    Err("cannot create temporary directory".to_string())
}

fn write_file(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    fs::write(path, text).map_err(|error| error.to_string())
}

#[test]
fn ownership_parser_parses_rows_and_fails_closed() {
    let valid = "pub const OWNERSHIP: &[(&str, &str, AppStatus)] = &[\n\
        // comment\n\
        (\"chat\", \"chat-ai\", AppStatus::Supported),\n\
        (\"research\", \"chat-ai\", AppStatus::Hidden),\n\
        ];\n";
    match parse_ownership(valid) {
        Ok(apps) => {
            assert_eq!(apps.len(), 2);
            match apps.get("chat") {
                Some(row) => {
                    assert_eq!(row.owner, "chat-ai");
                    assert_eq!(row.status, "supported");
                }
                None => assert!(false, "chat row missing"),
            }
        }
        Err(error) => assert!(false, "valid ownership table failed: {error}"),
    }

    let unterminated = "pub const OWNERSHIP: &[(&str, &str, AppStatus)] = &[\n\
        (\"chat\", \"chat-ai\", AppStatus::Supported),\n";
    assert!(parse_ownership(unterminated).is_err());

    let unexpected = "pub const OWNERSHIP: &[(&str, &str, AppStatus)] = &[\n\
        (\"chat\", \"chat-ai\", AppStatus::Supported),\n\
        not_a_row\n\
        ];\n";
    assert!(parse_ownership(unexpected).is_err());

    let trailing = "pub const OWNERSHIP: &[(&str, &str, AppStatus)] = &[\n\
        (\"chat\", \"chat-ai\", AppStatus::Supported) junk,\n\
        ];\n";
    assert!(parse_ownership(trailing).is_err());
}

#[test]
fn workspace_package_ids_come_from_member_manifests() {
    let tmp = match temp_root("release-evidence-workspace") {
        Ok(path) => path,
        Err(error) => {
            assert!(false, "temp root failed: {error}");
            return;
        }
    };
    let setup = write_file(
        &tmp.join("Cargo.toml"),
        "[workspace]\nmembers = [\"crates/pkg-dir\", \"other\"]\n",
    )
    .and_then(|_| {
        write_file(
            &tmp.join("crates/pkg-dir/Cargo.toml"),
            "[package]\nname = \"actual-pkg\"\n",
        )
    })
    .and_then(|_| {
        write_file(
            &tmp.join("other/Cargo.toml"),
            "[package]\nname = \"other\"\n",
        )
    });
    if let Err(error) = setup {
        let _ = fs::remove_dir_all(&tmp);
        assert!(false, "fixture setup failed: {error}");
        return;
    }
    match parse_workspace_members(&tmp) {
        Ok(packages) => {
            assert!(packages.contains("actual-pkg"));
            assert!(packages.contains("other"));
            assert!(!packages.contains("pkg-dir"));
        }
        Err(error) => assert!(false, "workspace parse failed: {error}"),
    }
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn registry_parser_accepts_inline_ids_and_rejects_duplicates() {
    let tmp = match temp_root("release-evidence-registry") {
        Ok(path) => path,
        Err(error) => {
            assert!(false, "temp root failed: {error}");
            return;
        }
    };
    let registry = tmp.join("botserver/src/apps/registry");
    let setup = write_file(
        &registry.join("entries.rs"),
        "app(AppSpec { id: \"about\" }),\napp(AppSpec { id: \"chat\" }),\n",
    )
    .and_then(|_| {
        write_file(
            &registry.join("entries_extra.rs"),
            "app(AppSpec {\n    id: \"clock\",\n}),\n",
        )
    });
    if let Err(error) = setup {
        let _ = fs::remove_dir_all(&tmp);
        assert!(false, "fixture setup failed: {error}");
        return;
    }
    match parse_registry_entry_ids(&tmp) {
        Ok(ids) => {
            assert!(ids.contains("about"));
            assert!(ids.contains("chat"));
            assert!(ids.contains("clock"));
        }
        Err(error) => assert!(false, "registry parse failed: {error}"),
    }
    if let Err(error) = write_file(
        &registry.join("entries_extra.rs"),
        "app(AppSpec { id: \"about\" }),\n",
    ) {
        let _ = fs::remove_dir_all(&tmp);
        assert!(false, "fixture update failed: {error}");
        return;
    }
    assert!(parse_registry_entry_ids(&tmp).is_err());
    let _ = fs::remove_dir_all(&tmp);
}
