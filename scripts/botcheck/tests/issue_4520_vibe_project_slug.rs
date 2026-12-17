//! Offline Rust botcheck regression for issue #4520: Vibe import of a dotted
//! or uppercase project name (e.g. `standard.generalbots.org`) must clone into
//! the SAME canonical workspace directory that the editor/explorer, agent
//! tools and publish collect read.
//!
//! These checks read the shipped Rust sources; they do not run a server,
//! browser, Node, Python or a nested Cargo build.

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

fn section<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let begin = source
        .find(start)
        .unwrap_or_else(|| panic!("missing section start: {start}"));
    let rest = &source[begin..];
    let finish = rest
        .find(end)
        .unwrap_or_else(|| panic!("missing section end: {end}"));
    &rest[..finish]
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(
        source.contains(needle),
        "missing {label}: expected to find {needle:?}"
    );
}

fn absent(source: &str, needle: &str, label: &str) {
    assert!(
        !source.contains(needle),
        "unexpected {label}: must not contain {needle:?}"
    );
}

#[test]
fn canonical_project_slug_normalizes_dots_and_uppercase_once() {
    let lifecycle = read("botserver/crates/botvibe/src/vm_lifecycle/lifecycle.rs");
    let slug = section(
        &lifecycle,
        "pub fn project_slug(project_name: &str) -> String",
        "/// ALM repo name",
    );

    // Dotted uppercase names like `standard.generalbots.org` normalize to
    // lowercase alphanumerics with dots dropped and whitespace/underscore as a
    // single dash; the cap keeps DNS/Incus labels valid.
    contains(&slug, "project_name.trim().chars().take(32)", "trimmed 32-char scan");
    contains(&slug, "ch.is_ascii_alphanumeric()", "ASCII alphanumeric allowlist");
    contains(&slug, "out.push(ch.to_ascii_lowercase())", "lowercase normalization");
    contains(
        &slug,
        "(ch == '-' || ch == '_' || ch.is_whitespace()) && !out.is_empty() && !last_dash",
        "separator collapse",
    );
    contains(&slug, "\"app\".to_string()", "empty-slug fallback");
    absent(&slug, "ch == '.'", "dots must not be preserved in the directory slug");

    let alm_repo = section(
        &lifecycle,
        "pub fn alm_repo(project_name: &str) -> String",
        "/// #2648",
    );
    contains(
        alm_repo,
        "Self::project_slug(project_name)",
        "ALM repo uses the canonical slug",
    );
    absent(&lifecycle, "fn sanitize_part", "no second divergent slug helper");

    let harness = read("botserver/crates/botvibe/src/harness/mod.rs");
    let sanitize = section(
        &harness,
        "pub fn sanitize_project_id(project: &str)",
        "/// Containment barrier",
    );
    contains(
        &sanitize,
        "VmLifecycle::project_slug(trimmed)",
        "agent/tool workspace resolution uses the canonical slug",
    );
    contains(&sanitize, "c == '/' || c == '\\\\' || c == '\\0'", "path/NUL guard retained");
    absent(&sanitize, "c == '.'", "dotted project names are normalized, not rejected");
    // Existing traversal contract must stay intact.
    contains(&harness, "sanitize_project_id(\"a/b\").is_err()", "traversal reject test");
    contains(&harness, "sanitize_project_id(\"..\").is_err()", "parent reject test");
    contains(&harness, "sanitize_project_id(\"\").is_err()", "empty reject test");
}

#[test]
fn dotted_uppercase_import_shares_one_workspace_across_clone_editor_agent_and_publish() {
    // Clone / import: the checkout directory and temp clone dir must come from
    // the canonical slug, not the raw display name.
    let git_mode = read("botserver/crates/botvibe/src/git_mode.rs");
    let github_clone = section(
        &git_mode,
        "pub async fn ensure_github_clone",
        "async fn import_into_internal",
    );
    contains(
        github_clone,
        "let safe_name = VmLifecycle::project_slug(&project.name);",
        "import clone key",
    );
    contains(github_clone, "let cwd = ensure_workspace(&safe_name)?;", "clone workspace dir");
    contains(
        github_clone,
        "parent.join(format!(\".clone-{safe_name}\"))",
        "clone temp dir key",
    );
    let git_repo = section(
        &git_mode,
        "pub async fn ensure_git_repo",
        "pub async fn ensure_github_clone",
    );
    contains(
        git_repo,
        "let safe_name = VmLifecycle::project_slug(&project.name);",
        "git-mode workspace key",
    );
    absent(&git_mode, "sanitize_project_id(&project.name)", "raw-name sanitizer");
    absent(&git_mode, "sanitize_project_id", "legacy project-name sanitizer in git_mode");

    // Editor / explorer files API uses workspace_key(project).
    let editor_workspace = read("botserver/crates/botvibe/src/projects_api/workspace.rs");
    let workspace_key_fn = section(
        &editor_workspace,
        "pub(crate) fn workspace_key(project: &Project) -> String",
        "pub(crate) fn ws_ok",
    );
    contains(
        workspace_key_fn,
        "VmLifecycle::project_slug(&project.name)",
        "editor workspace key",
    );
    absent(workspace_key_fn, "alm_repo", "editor must use the canonical slug function");
    contains(
        &editor_workspace,
        "if let Err(e) = harness::sanitize_project_id(&req.name)",
        "create validates against the same slug rules",
    );
    contains(
        &editor_workspace,
        "let key = workspace_key(&p);",
        "create seeds the canonical key",
    );
    let files_api = read("botserver/crates/botvibe/src/projects_api/workspace_files.rs");
    contains(
        &files_api,
        "let key = workspace_key(&project);",
        "editor listing reads the canonical key",
    );

    // Publish collection, deploy source, proxy site slug and cleanup all use
    // the same canonical slug.
    let site = read("botserver/crates/botvibe/src/publish/site.rs");
    let collect = section(
        &site,
        "pub(crate) fn collect_workspace_files(project: &Project)",
        "let dir = harness::workspace_root().join(&key);",
    );
    contains(
        collect,
        "VmLifecycle::project_slug(&project.name)",
        "publish collect key",
    );
    let deploy = read("botserver/crates/botvibe/src/deploy_source.rs");
    contains(
        &deploy,
        "let safe = crate::vm_lifecycle::VmLifecycle::project_slug(&project.name);",
        "deploy source checkout key",
    );
    absent(&deploy, "sanitize_project_id", "deploy source must not use legacy sanitizer");
    let sites = read("botserver/crates/botvibe/src/proxy_sites/sites.rs");
    contains(
        &sites,
        "crate::vm_lifecycle::VmLifecycle::project_slug(project_name)",
        "proxy site slug base",
    );
    let eviction = read("botserver/crates/botvibe/src/eviction.rs");
    contains(
        &eviction,
        "VmLifecycle::project_slug(&p.name)",
        "workspace cleanup key",
    );

    // Agent/run and MCP project keys are canonical too.
    let run = read("botserver/crates/botvibe/src/api/run.rs");
    contains(
        &run,
        "crate::vm_lifecycle::VmLifecycle::project_slug(&p.name)",
        "auto-created project returns canonical workspace key",
    );
    absent(
        &run,
        "(Some(p.id.to_string()), Some(p.name))",
        "auto-created run must not return the raw display name as workspace key",
    );
    let mcp = read("botserver/crates/botvibe/src/api/mcp.rs");
    contains(
        &mcp,
        "VmLifecycle::project_slug(&project.name)",
        "MCP injected project argument is canonical",
    );

    // Seed/scaffold and the git monitor route through the same canonical key.
    let templates = read("botserver/crates/botvibe/src/templates.rs");
    contains(
        &templates,
        "let key = crate::harness::sanitize_project_id(key)?;",
        "template seed normalizes its key",
    );
    let scaffold = read("botserver/crates/botvibe/src/scaffold.rs");
    contains(
        &scaffold,
        "let key = crate::harness::sanitize_project_id(key)?;",
        "scaffold emptiness check normalizes its key",
    );
    let monitor = read("botserver/src/main_module/git_bot_monitor/core.rs");
    contains(
        &monitor,
        "botvibe::vm_lifecycle::VmLifecycle::project_slug(name)",
        "git monitor repo/workspace key is canonical",
    );

    // Documentation guard: the canonical function names the regression input.
    let lifecycle = read("botserver/crates/botvibe/src/vm_lifecycle/lifecycle.rs");
    contains(
        &lifecycle,
        "standard.generalbots.org",
        "canonical slug docs mention the dotted/uppercase repro",
    );
}
