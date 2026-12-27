//! Offline Rust botcheck regression for issue #4516: Website Run/Deploy must
//! work for `import` and `github` projects whose workspace is a real git
//! checkout, shipping the committed HEAD (never uncommitted workspace edits),
//! while Run stays on the test twin and production requires the Deploy stamp.

use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read_repo(relative: &str) -> String {
    let path = repo_root().join(relative);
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

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(
        haystack.contains(needle),
        "{label}: expected to find {needle:?}"
    );
}

#[test]
fn deploy_source_treats_import_and_github_checkouts_as_git_backed() {
    let source = read_repo("botserver/crates/botvibe/src/deploy_source.rs");

    contains(
        &source,
        "pub fn is_git_backed(source_control: &str) -> bool",
        "git-backed source classification is shared",
    );
    contains(
        &source,
        "matches!(source_control, \"git\" | \"github\" | \"import\")",
        "git, github and import are all git-backed",
    );
    assert!(
        !source.contains("source_control != \"git\"")
            && !source.contains("source_control == \"git\""),
        "deploy_source must not classify git backing with raw git-only comparisons"
    );

    let checkout = section(&source, "fn git_checkout(", "pub fn deploy_revision(");
    contains(
        checkout,
        "if !is_git_backed(&project.source_control)",
        "git_checkout accepts git-backed modes",
    );
    contains(
        checkout,
        "is not git-controlled",
        "native/non-git projects still get the descriptive refusal",
    );
    contains(
        checkout,
        "has no git checkout yet",
        "a missing checkout is reported instead of shipping workspace state",
    );

    let materialize = section(
        &source,
        "pub fn materialize_files(",
        "/// Legacy source:",
    );
    contains(
        materialize,
        "if !is_git_backed(&project.source_control)",
        "materialize_files only falls back to the workspace for native mode",
    );
    contains(
        materialize,
        "return fallback_files(project, \"native mode\");",
        "native-mode fallback stays intact",
    );
    contains(
        materialize,
        "deploy_revision(project, rev)?",
        "explicit deploy_rev still resolves through deploy_revision",
    );
    contains(
        materialize,
        "has no commits to deploy",
        "git-backed projects with an unborn HEAD fail instead of shipping the workspace",
    );
    contains(
        materialize,
        "has an empty committed tree",
        "git-backed projects with an empty committed tree fail instead of shipping the workspace",
    );
    assert!(
        !materialize.contains("fallback_files(project, \"no commits yet\")")
            && !materialize.contains("fallback_files(project, \"empty tree\")"),
        "git-backed deploys must never fall back to uncommitted workspace files"
    );
    contains(
        materialize,
        "[\"archive\", \"--format=tar\", &revision]",
        "payload is materialized from the git revision (committed HEAD)",
    );
}

#[test]
fn website_run_and_deploy_keep_test_twin_and_production_stamp() {
    let entry = read_repo("botserver/crates/botvibe/src/publish/publish_entry.rs");
    let flow = read_repo("botserver/crates/botvibe/src/publish/publish_flow.rs");
    let preview = read_repo("botserver/crates/botvibe/src/projects_api/workspace_preview.rs");

    contains(
        &entry,
        "let site_env = if !wants_site {",
        "site projects resolve an env through the approval guard",
    );
    contains(
        &entry,
        "Some(crate::site_env::SiteEnv::Test)",
        "unapproved production requests still target the test twin",
    );
    contains(
        &entry,
        "requested_production && approved",
        "production is gated by the server-side Deploy stamp",
    );
    contains(
        &entry,
        "let approved = production_approved(&args);",
        "approval is read from the server-side stamp",
    );
    contains(
        &entry,
        "if crate::deploy_source::is_git_backed(&project.source_control)",
        "publish provenance resolves revisions for import/github too",
    );
    contains(
        &entry,
        "deploy_revision(&project, deploy_rev.as_deref())",
        "publish_entry keeps the deploy_revision provenance call",
    );

    let run = section(
        &flow,
        "pub(crate) async fn run(",
        "// Start the published app always-on",
    );
    contains(
        &run,
        "if crate::deploy_source::is_git_backed(&project.source_control)",
        "site publish resolves a revision for git/import/github",
    );
    contains(
        &run,
        "deploy_revision(project, deploy_rev.as_deref())?",
        "site publish keeps explicit deploy_rev support",
    );
    contains(
        &run,
        "site_env == crate::site_env::SiteEnv::Production",
        "production site deploy stages the test twin before promotion",
    );
    contains(
        &run,
        "deploy_site_to_proxy_env(",
        "site deploy stages payload through the proxy env target",
    );
    contains(
        &run,
        "SiteEnv::Test",
        "production staging still targets the test twin first",
    );
    contains(
        &run,
        "promote_site_test_to_prod(",
        "production is promoted only from the staged test release",
    );
    contains(
        &run,
        "deploy_rev.clone()",
        "the resolved revision is carried through staging/promotion",
    );

    contains(
        &preview,
        "let args = serde_json::json!({ \"project_id\": project.id.to_string(), \"env\": \"test\" });",
        "Website Run always asks publish for the test twin",
    );
    contains(
        &preview,
        "crate::publish::do_publish(args, registry.pool().clone()).await",
        "Website Run reuses the website publish path",
    );
    assert!(
        !preview.contains("PUBLISH_PRODUCTION_STAMP")
            && !preview.contains("_deploy_approved"),
        "Website Run must never stamp production approval"
    );
}

#[test]
fn git_backed_website_run_ignores_dirty_worktree_probe_and_skips_seeding() {
    let collect = read_repo("botserver/crates/botvibe/src/publish/collect.rs");
    let probe = section(
        &collect,
        "pub(crate) fn probe_workspace_files(",
        "pub(crate) fn site_workspace_budget(",
    );
    contains(
        probe,
        "if crate::deploy_source::is_git_backed(&project.source_control)",
        "git-backed website Run skips worktree probing",
    );
    contains(
        probe,
        "return Ok(Vec::new());",
        "git-backed probe returns no seed marker",
    );
    let guard_at = probe
        .find("is_git_backed(&project.source_control)")
        .expect("probe git-backed guard");
    let scan_at = probe
        .find("let publish_root = crate::deploy_source::project_publish_root(project)?;")
        .expect("probe worktree scan");
    assert!(
        guard_at < scan_at,
        "git-backed guard must run before any dirty worktree scan"
    );

    let workspace_files = read_repo("botserver/crates/botvibe/src/projects_api/workspace_files.rs");
    let seed = section(
        &workspace_files,
        "if files.is_empty() && crate::scaffold::vibe_owns_workspace(&project.source_control)",
        "let key = workspace_key(&project);",
    );
    contains(
        seed,
        "!crate::deploy_source::is_git_backed(&project.source_control)",
        "git-backed websites must not be seeded from an empty dirty worktree",
    );
}

#[test]
fn imported_and_github_clones_produce_the_git_checkout_deploy_reads() {
    let git_mode = read_repo("botserver/crates/botvibe/src/git_mode.rs");

    contains(
        &git_mode,
        "if project.source_control != \"github\" && project.source_control != \"import\"",
        "ensure_github_clone handles both external and imported sources",
    );
    contains(
        &git_mode,
        "clone_helpers::adopt_clone(&tmp, &cwd)?;",
        "both sources materialize a real .git checkout in the workspace",
    );
    contains(
        &git_mode,
        "if project.source_control == \"import\" {",
        "imported checkouts are pushed to internal ALM",
    );
    contains(
        &git_mode,
        "import_into_internal(project, &cwd).await?;",
        "import publishes the cloned checkout before Run/Deploy",
    );
}
