//! Offline Rust botcheck regressions for issue #4518.
//!
//! Imported sites may keep `index.html` under a subdirectory (e.g. `site/`).
//! The publish root is stored as `payload.publish_root` and must be applied in
//! both deploy payload materializers, validated against traversal and symlink
//! escapes, and editable from New Project / Project Info. These checks read the
//! shipped Rust, UI and locale sources only.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(relative: &str) -> String {
    let path = root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "missing {label}: {needle}");
}

#[test]
fn deploy_source_validates_and_strips_publish_root() {
    let source = read("botserver/crates/botvibe/src/deploy_source.rs");

    contains(&source, "pub const PUBLISH_ROOT_KEY: &str = \"publish_root\";", "payload key");
    contains(&source, "pub fn validate_publish_root(raw: &str)", "root validator");
    contains(&source, "pub fn project_publish_root(project: &Project)", "project payload reader");
    contains(&source, "pub fn strip_publish_root(", "prefix stripper");
    // Traversal and absolute roots are rejected before any workspace access.
    contains(&source, "trimmed.contains('\\0') || trimmed.contains('\\\\')", "backslash/NUL rejection");
    contains(&source, "if trimmed.starts_with('/')", "absolute root rejection");
    contains(&source, "part.is_empty() || part == \".\" || part == \"..\"", "dot/traversal segment rejection");
    // Archive paths outside the root are filtered; traversal paths are
    // rejected by the stripper; symlink/hardlink entries inside the root fail
    // the deploy before the stripped payload is produced.
    contains(&source, "let publish_root = project_publish_root(project)?;", "materialize validates root");
    contains(&source, "strip_publish_root(&path, publish_root)", "archive strip uses publish_root");
    contains(&source, "under_root && (entry_type.is_symlink() || entry_type.is_hard_link())", "symlink entries rejected");
    contains(&source, "publish_root '{root}' contains a symlink entry: {path}", "symlink rejection message");
    contains(&source, "invalid archive path '{path}': {e}", "archive traversal rejection");
    contains(&source, "publish_root '{root}' has no files in revision", "empty selected root rejected");
    contains(&source, "let files = materialize_git_archive(&cwd, &revision, project, publish_root.as_deref())?;", "archive materializer receives root");
}

#[test]
fn native_workspace_walk_applies_publish_root_consistently() {
    let site = read("botserver/crates/botvibe/src/publish/site.rs");
    let collect = read("botserver/crates/botvibe/src/publish/collect.rs");

    contains(&site, "let publish_root = crate::deploy_source::project_publish_root(project)?;", "native collector reads root");
    contains(&site, "super::collect::validate_publish_root_dir(&dir, root, &key)?", "native collector validates root");
    contains(&site, "walk_workspace(", "native collector uses walk_workspace");
    contains(&site, "publish_root.as_deref(),", "walk receives publish_root");

    contains(&collect, "let publish_root = crate::deploy_source::project_publish_root(project)?;", "payload collector reads root");
    contains(&collect, "fn scan_payload_tree(", "workspace tree scanner");
    contains(&collect, "publish_root: Option<&str>,", "scan carries publish_root");
    contains(&collect, "crate::deploy_source::strip_publish_root(&rel_native, publish_root)", "scanner strips prefix");
    contains(&collect, "publish_root '{root_dir}' contains a symlink entry: {rel_native}", "symlink entry rejected in workspace");
    contains(&collect, "validate_publish_root_dir(&dir, root, &key)?", "workspace root directory validated");
    contains(&collect, "std::fs::symlink_metadata(&selected)", "root components checked without following");
    contains(&collect, "publish_root '{root}' must be a directory, not a symlink", "workspace symlink root rejected");
    contains(&collect, "scan_workspace_candidates(project, publish_root.as_deref())", "candidates scan with root");
    contains(&collect, "probe_workspace_files", "probe uses same workspace selector");
}

#[test]
fn serveability_runs_on_the_stripped_payload() {
    let caddy_deploy = read("botserver/crates/botvibe/src/proxy_sites/caddy_deploy.rs");
    let sites = read("botserver/crates/botvibe/src/proxy_sites/sites.rs");

    contains(&caddy_deploy, "let files = crate::deploy_source::materialize_files(project, deploy_rev)?;", "deploy materializes");
    contains(&caddy_deploy, "check_serveability(&files, python)?;", "serveability checks materialized files");
    contains(&sites, "pub(crate) fn check_serveability", "serveability precheck");
    contains(&sites, "payload_path()", "serveability reads stripped payload paths");
    contains(&sites, "\"static publish requires an index.html at the workspace root (the proxy serves it at /)\"", "existing error preserved");
}

#[test]
fn project_create_and_update_persist_validated_publish_root() {
    let schema = read("botserver/crates/botvibe/src/projects/schema.rs");
    let registry = read("botserver/crates/botvibe/src/projects/registry.rs");

    contains(&schema, "pub payload: Option<serde_json::Value>,", "create accepts payload");
    contains(&schema, "pub publish_root: Option<String>,", "create/update accept publish_root");
    contains(&registry, "validate_payload_publish_root(&mut payload)?;", "create/update validates payload root");
    contains(&registry, "set_payload_publish_root(&mut payload, root)?;", "create stores payload root");
    contains(&registry, "let normalized = crate::deploy_source::validate_publish_root(root)?;", "update validates root");
    contains(&registry, "COALESCE(payload, '{}'::jsonb) - 'publish_root'", "update clears root without clobbering payload");
    contains(&registry, "crate::deploy_source::PUBLISH_ROOT_KEY.to_string(),", "update merges root without clobbering payload");
}

#[test]
fn new_project_and_project_info_edit_publish_root_with_locale_keys() {
    let new_project = read("botui/ui/suite/vibe/vibe-new-project.js");
    let info = read("botui/ui/suite/vibe/agents/03_project_info.js");

    contains(&new_project, "publishRoot: \"\"", "new project draft state");
    contains(&new_project, "id=\"vnpPublishRoot\"", "new project input");
    contains(&new_project, "vibe-publish-root-label", "new project localized label");
    contains(&new_project, "publish_root: publishRoot || null,", "new project submits payload.publish_root");
    contains(&info, "id=\"vibe-publish-root\"", "project info input");
    contains(&info, "vibe-publish-root-label", "project info localized label");
    contains(&info, "data-pi-save-publish-root", "project info save action");
    contains(&info, "body: JSON.stringify({ publish_root: value })", "project info merges publish_root");
    contains(&info, "vibe-publish-root-save-failed", "project info failure state localized");

    let keys = [
        "vibe-publish-root-label",
        "vibe-publish-root-placeholder",
        "vibe-publish-root-hint",
        "vibe-publish-root-save",
        "vibe-publish-root-saved",
        "vibe-publish-root-save-failed",
    ];
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = read(&format!("botlib/locales/{locale}/suite-vibe.ftl"));
        for key in keys {
            let needle = format!("\n{key} = ");
            assert!(
                catalog.contains(&needle),
                "{locale} is missing publish-root key {key}"
            );
        }
    }
}
