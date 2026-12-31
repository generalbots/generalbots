//! Deterministic, idempotent Editor fixture for the dedicated sample branch.
//!
//! The fixture creates a two-file sample workspace committed to a local git
//! repository with one uncommitted working-tree change, plus the branch-scoped
//! path -> Drive mapping rows in `editor_files`. It runs only for the sample
//! tenant branch and never touches a real tenant workspace.

use botcore::shared::utils::DbPool;
use std::fs;
use std::path::Path;
use uuid::Uuid;

use crate::git;
use crate::storage;
use crate::workspace::content_revision;

pub const SAMPLE_ORG_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0002);
pub const SAMPLE_BRANCH_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
pub const SAMPLE_PROJECT_NAME: &str = "Sample Workspace";
pub const SAMPLE_README_PATH: &str = "README.md";
pub const SAMPLE_CONFIG_PATH: &str = "config.json";

pub const SAMPLE_README: &str = "# Sample Workspace\n\nThis deterministic sample project belongs to the dedicated sample\ntenant branch. Open README.md or config.json, edit, search, format and\nsave, then inspect the uncommitted change in Source Control.\n";

pub const SAMPLE_CONFIG_BASE: &str = "{\n  \"name\": \"Sample Workspace\",\n  \"version\": 1,\n  \"features\": [\n    \"open\",\n    \"edit\",\n    \"format\",\n    \"save\",\n    \"git\"\n  ]\n}\n";

pub const SAMPLE_CONFIG_WORKING: &str = "{\"name\":\"Sample Workspace\",\"version\":2,\"features\":[\"open\",\"edit\",\"format\",\"save\",\"git\"],\"theme\":\"light\"}\n";

pub struct SampleFile {
    pub path: &'static str,
    pub content: &'static str,
    pub drive_path: &'static str,
}

pub const SAMPLE_FILES: &[SampleFile] = &[
    SampleFile {
        path: SAMPLE_README_PATH,
        content: SAMPLE_README,
        drive_path: "editor/README.md",
    },
    SampleFile {
        path: SAMPLE_CONFIG_PATH,
        content: SAMPLE_CONFIG_WORKING,
        drive_path: "editor/config.json",
    },
];

fn write_file(root: &Path, relative: &str, content: &str) -> Result<(), String> {
    let full = root.join(relative);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    fs::write(&full, content).map_err(|e| format!("write {relative}: {e}"))
}

fn commit_initial(root: &Path) -> Result<(), String> {
    let has_head = git::run_git(root, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok();
    if has_head {
        return Ok(());
    }
    write_file(root, SAMPLE_README_PATH, SAMPLE_README)?;
    write_file(root, SAMPLE_CONFIG_PATH, SAMPLE_CONFIG_BASE)?;
    git::commit(root, "Initial sample workspace", &[])?;
    Ok(())
}

/// Create the sample project in `root` once. Runs `git init`, commits the base
/// files and leaves `config.json` modified so Source Control shows a real diff.
/// Re-running never duplicates commits and never overwrites user edits.
pub fn ensure_sample_workspace(root: &Path) -> Result<(), String> {
    fs::create_dir_all(root)
        .map_err(|e| format!("create sample root {}: {e}", root.display()))?;
    let marker = root.join(".git").join("gb-editor-sample-v1");
    if marker.is_file() {
        return Ok(());
    }
    if !root.join(".git").exists() {
        git::run_git(root, &["init"])?;
        git::run_git(root, &["symbolic-ref", "HEAD", "refs/heads/main"])?;
    }
    commit_initial(root)?;
    let config_path = root.join(SAMPLE_CONFIG_PATH);
    let config_current = fs::read_to_string(&config_path).unwrap_or_default();
    if config_current == SAMPLE_CONFIG_BASE || config_current.is_empty() {
        write_file(root, SAMPLE_CONFIG_PATH, SAMPLE_CONFIG_WORKING)?;
    }
    if !root.join(SAMPLE_README_PATH).exists() {
        write_file(root, SAMPLE_README_PATH, SAMPLE_README)?;
    }
    fs::write(&marker, "sample workspace v1\n")
        .map_err(|e| format!("write sample marker: {e}"))?;
    Ok(())
}

/// Initialize an empty branch workspace with a git repository and the two
/// starter files. Only missing files are written, so existing tenant files are
/// never overwritten. Returns true when this call initialized the workspace.
pub fn ensure_branch_workspace(root: &Path) -> Result<bool, String> {
    fs::create_dir_all(root)
        .map_err(|e| format!("create workspace root {}: {e}", root.display()))?;
    let marker = root.join(".git").join("gb-editor-workspace-v1");
    if marker.is_file() {
        return Ok(false);
    }
    if !root.join(".git").exists() {
        git::run_git(root, &["init"])?;
        git::run_git(root, &["symbolic-ref", "HEAD", "refs/heads/main"])?;
    }
    if !root.join(SAMPLE_README_PATH).exists() {
        write_file(root, SAMPLE_README_PATH, SAMPLE_README)?;
    }
    if !root.join(SAMPLE_CONFIG_PATH).exists() {
        write_file(root, SAMPLE_CONFIG_PATH, SAMPLE_CONFIG_BASE)?;
    }
    let has_head = git::run_git(root, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok();
    if !has_head {
        git::commit(root, "Initialize workspace", &[])?;
    }
    let config_path = root.join(SAMPLE_CONFIG_PATH);
    let config_current = fs::read_to_string(&config_path).unwrap_or_default();
    if config_current == SAMPLE_CONFIG_BASE || config_current.is_empty() {
        write_file(root, SAMPLE_CONFIG_PATH, SAMPLE_CONFIG_WORKING)?;
    }
    fs::write(&marker, "workspace v1\n")
        .map_err(|e| format!("write workspace marker: {e}"))?;
    Ok(true)
}

/// Seed the branch-scoped `editor_files` rows with deterministic ids and the
/// path -> Drive mapping. Existing rows (including user-saved content) are left
/// untouched on rerun.
pub fn seed_branch_records(
    pool: &DbPool,
    org_id: Uuid,
    branch_id: Uuid,
) -> Result<(), String> {
    if let Err(e) = storage::ensure_schema_for_pool(pool) {
        return Err(format!("editor schema unavailable: {}", e.1));
    }
    for file in SAMPLE_FILES {
        let (bucket, key) = storage::branch_mapping(pool, branch_id, file.path)
            .ok_or_else(|| "workspace Drive mapping unavailable".to_string())?;
        storage::insert_fixture_file(
            pool,
            org_id,
            branch_id,
            file.path,
            file.content,
            &bucket,
            &key,
            &content_revision(file.content),
        )?;
    }
    Ok(())
}

/// Seed the sample-only workspace mapping rows. Other branches are untouched.
pub fn seed_sample_records(
    pool: &DbPool,
    org_id: Uuid,
    branch_id: Uuid,
) -> Result<(), String> {
    if branch_id != SAMPLE_BRANCH_ID {
        return Ok(());
    }
    seed_branch_records(pool, org_id, branch_id)
}

/// Explicit idempotent initialization for a signed-in tenant branch. Callers
/// must verify the branch/org scope first and should only invoke this on an
/// empty workspace.
pub fn ensure_branch_fixture(
    pool: &DbPool,
    org_id: Uuid,
    branch_id: Uuid,
    root: &Path,
) -> Result<bool, String> {
    let created = ensure_branch_workspace(root)?;
    seed_branch_records(pool, org_id, branch_id)?;
    Ok(created)
}

/// Ensure both the filesystem sample project and its DB mapping rows exist.
pub fn ensure_sample_fixture(
    pool: &DbPool,
    org_id: Uuid,
    branch_id: Uuid,
    root: &Path,
) -> Result<(), String> {
    ensure_sample_workspace(root)?;
    seed_sample_records(pool, org_id, branch_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(label: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default();
        std::env::temp_dir().join(format!(
            "boteditor-fixture-{label}-{}-{nanos}",
            std::process::id()
        ))
    }

    #[test]
    fn sample_workspace_is_deterministic_idempotent_and_has_a_diff() -> Result<(), String> {
        let root = temp_root("sample");
        ensure_sample_workspace(&root)?;
        let readme_before = fs::read_to_string(root.join(SAMPLE_README_PATH))
            .map_err(|e| format!("read README: {e}"))?;
        assert_eq!(readme_before, SAMPLE_README);
        let config = fs::read_to_string(root.join(SAMPLE_CONFIG_PATH))
            .map_err(|e| format!("read config: {e}"))?;
        assert_eq!(config, SAMPLE_CONFIG_WORKING);

        let first = git::status(&root)?;
        let changed: Vec<String> = first.files.iter().map(|item| item.file.clone()).collect();
        assert_eq!(changed, vec![SAMPLE_CONFIG_PATH.to_string()]);
        assert_eq!(first.files[0].status, "modified");
        let diff = git::diff(&root, SAMPLE_CONFIG_PATH);
        assert_eq!(diff.state, "text");
        assert!(diff.diff.contains("+{\"name\""));

        let edited = "# Edited by user\n";
        fs::write(root.join(SAMPLE_README_PATH), edited)
            .map_err(|e| format!("edit README: {e}"))?;
        ensure_sample_workspace(&root)?;
        let after = fs::read_to_string(root.join(SAMPLE_README_PATH))
            .map_err(|e| format!("read edited README: {e}"))?;
        assert_eq!(after, edited);
        let commits = git::run_git(&root, &["rev-list", "--count", "HEAD"])?;
        assert_eq!(commits.trim(), "1");

        if let Err(e) = fs::remove_dir_all(&root) {
            log::warn!("fixture test cleanup failed: {e}");
        }
        Ok(())
    }

    #[test]
    fn commit_clears_the_working_tree_diff() -> Result<(), String> {
        let root = temp_root("commit");
        ensure_sample_workspace(&root)?;
        let outcome = git::commit(&root, "Update sample config", &[])?;
        assert!(outcome.hash.is_some());
        let status = git::status(&root)?;
        assert!(status.files.is_empty());
        if let Err(e) = fs::remove_dir_all(&root) {
            log::warn!("fixture test cleanup failed: {e}");
        }
        Ok(())
    }
    #[test]
    fn branch_workspace_init_is_idempotent_and_preserves_existing_files() -> Result<(), String> {
        let root = temp_root("branch");
        write_file(&root, SAMPLE_README_PATH, "# Existing tenant README\n")?;
        let created = ensure_branch_workspace(&root)?;
        assert!(created);
        let readme = fs::read_to_string(root.join(SAMPLE_README_PATH))
            .map_err(|e| format!("read README: {e}"))?;
        assert_eq!(readme, "# Existing tenant README\n");
        let config = fs::read_to_string(root.join(SAMPLE_CONFIG_PATH))
            .map_err(|e| format!("read config: {e}"))?;
        assert_eq!(config, SAMPLE_CONFIG_WORKING);
        let again = ensure_branch_workspace(&root)?;
        assert!(!again, "second init must be a no-op");
        let commits = git::run_git(&root, &["rev-list", "--count", "HEAD"])?;
        assert_eq!(commits.trim(), "1");
        if let Err(e) = fs::remove_dir_all(&root) {
            log::warn!("fixture test cleanup failed: {e}");
        }
        Ok(())
    }
}
