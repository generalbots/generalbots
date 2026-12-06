//! Contract tests for [`super`] — the Vibe policy that used to be `VIBE_*`
//! environment variables (#3246).
//!
//! The setting (or the derived path) wins, the code default applies when
//! nothing is stored, and the environment is ignored. The workspace override is
//! thread-local, so no test serialization is needed.

use super::{
    backup_dir, clear_workspace_root, default_workspace_root, probe_url, probe_url_for_ip,
    set_workspace_root, workspace_root, APP_PORT, API_URL_FALLBACK, MAX_PROJECTS_PER_KIND,
    RUN_TIMEOUT_SECS, VM_IMAGE, WORKSPACES_DIR,
};
use std::path::PathBuf;

#[test]
fn the_in_process_override_wins_over_a_stale_variable() {
    std::env::set_var("VIBE_WORKSPACE_ROOT", "/tmp/from-the-environment");
    let previous = set_workspace_root(std::path::Path::new("/tmp/private-root"));
    let root = workspace_root();
    clear_workspace_root(previous);
    std::env::remove_var("VIBE_WORKSPACE_ROOT");
    assert_eq!(root, PathBuf::from("/tmp/private-root"));
}

#[test]
fn the_environment_alone_cannot_move_the_workspace() {
    std::env::set_var("VIBE_WORKSPACE_ROOT", "/tmp/from-the-environment");
    let root = workspace_root();
    std::env::remove_var("VIBE_WORKSPACE_ROOT");
    assert_ne!(root, PathBuf::from("/tmp/from-the-environment"));
    assert_eq!(root, default_workspace_root());
}

#[test]
fn the_default_workspace_root_lives_under_the_stack_data_dir() {
    let root = default_workspace_root();
    assert!(root.ends_with(PathBuf::from("data").join(WORKSPACES_DIR)));
}

#[test]
fn policy_constants_are_the_old_defaults() {
    assert_eq!(VM_IMAGE, "images:debian/13");
    assert_eq!(MAX_PROJECTS_PER_KIND, 2);
    assert_eq!(RUN_TIMEOUT_SECS, 600);
    assert_eq!(API_URL_FALLBACK, "http://localhost:8080");
}

#[test]
fn probe_urls_come_from_the_template_constants() {
    std::env::set_var("VIBE_PROBE_URL_TEMPLATE", "http://{container}.gb.solutions");
    let by_name = probe_url("my-app-prod");
    std::env::remove_var("VIBE_PROBE_URL_TEMPLATE");
    assert_eq!(by_name, "http://my-app-prod.incus");
    assert_eq!(
        probe_url_for_ip("10.0.0.5"),
        format!("http://10.0.0.5:{APP_PORT}")
    );
}

#[test]
fn the_backup_directory_is_derived_from_the_stack() {
    std::env::set_var("VIBE_BACKUP_DIR", "/tmp/from-the-environment");
    let dir = backup_dir();
    std::env::remove_var("VIBE_BACKUP_DIR");
    assert!(dir.ends_with("backups"));
    assert!(!dir.contains("from-the-environment"));
}
