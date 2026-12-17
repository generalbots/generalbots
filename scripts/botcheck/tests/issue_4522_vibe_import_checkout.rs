//! Offline Rust botcheck regression for issue #4522:
//! large-repository Vibe imports must not fail on a hard 180s clone timeout or
//! delete the project on a failed clone. Checkout deadlines are configurable
//! and longer, shallow clone is opt-in, failures are explicit (elapsed time,
//! bytes/files) and retryable, and interrupted temp/partial checkouts are
//! safely resumed or replaced under the #3927 adoption rule.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

const NEW_LOCALE_KEYS: [&str; 5] = [
    "vibe-projects-checkout-failed",
    "vibe-projects-checkout-error",
    "vibe-projects-retry-checkout",
    "vibe-np-checkout-failed-kept",
    "vibe-np-shallow-label",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle:?}");
}

fn excludes(haystack: &str, needle: &str, label: &str) {
    assert!(!haystack.contains(needle), "unexpected {label}: {needle:?}");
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

#[test]
fn clone_and_push_deadlines_are_longer_configurable_and_shallow_capable() {
    let policy = read("botserver/crates/botvibe/src/git_mode_checkout.rs");
    contains(&policy, "DEFAULT_CLONE_TIMEOUT_SECS: u64 = 1800", "clone timeout raised from 180s");
    contains(
        &policy,
        "DEFAULT_IMPORT_PUSH_TIMEOUT_SECS: u64 = 1800",
        "import push timeout raised from 600s",
    );
    contains(&policy, "get(\"clone_timeout_secs\")", "per-project clone timeout override");
    contains(&policy, "get(\"import_push_timeout_secs\")", "per-project push timeout override");
    contains(&policy, "get(\"clone_depth\")", "per-project shallow clone depth");
    contains(&policy, "format!(\"--depth={depth}\")", "shallow clone argument");
    contains(&policy, "\"--single-branch\"", "shallow clone stays on the default branch");
    contains(&policy, "fn clone_args(", "clone argv builder");
    contains(&policy, "fn resume_partial_clone(", "interrupted clone resume path");
    contains(&policy, "fn temp_has_matching_origin(", "partial clone origin check");
    contains(&policy, "fn dir_stats(", "partial checkout size accounting");

    let git_mode = read("botserver/crates/botvibe/src/git_mode.rs");
    excludes(&git_mode, "run(\"git\", &owned, parent, 180)", "hard 180s clone timeout");
    contains(&git_mode, "checkout_policy::CheckoutOptions::from_project(project)", "clone uses project policy");
    contains(&git_mode, "checkout_policy::clone_args(&clone_url, &tmp, options)", "clone argv uses policy");
    contains(&git_mode, "options.clone_timeout_secs", "clone call uses configured timeout");
    contains(&git_mode, "checkout_policy::resume_partial_clone(&tmp, &clone_url, options)", "retry resumes partial clone");
    contains(&git_mode, "clone_helpers::clear_temp_clone(&tmp, parent)?", "unusable temp clone cleared safely");
    contains(&git_mode, "clone_helpers::adopt_clone(&tmp, &cwd)?;", "#3927 adoption preserved");
    contains(&git_mode, "ensure_contained(parent, &root)?;", "temp clone containment preserved");
    excludes(&git_mode, "ensure_contained(&tmp, &root)", "temp clone is not canonicalized before it exists");

    // Preserve the adjacent helper contract used by #4520 and #4516.
    let clone_section = section(
        &git_mode,
        "pub async fn ensure_github_clone",
        "async fn import_into_internal",
    );
    contains(&clone_section, "VmLifecycle::project_slug(&project.name)", "canonical workspace slug");
    contains(&clone_section, "let cwd = ensure_workspace(&safe_name)?;", "workspace dir");
    contains(&clone_section, "if project.source_control == \"import\" {", "import branch");
    contains(&clone_section, "import_into_internal(project, &cwd).await?;", "import publish call");

    let import = read("botserver/crates/botvibe/src/git_mode_import.rs");
    contains(&import, "CheckoutOptions::from_project(project)", "import uses project policy");
    contains(&import, "options.import_push_timeout_secs", "import push uses configured timeout");
    contains(&import, "import_push_timeout_error", "import timeout has explicit error");
    excludes(&import, "\n        600,", "hard 600s import push timeout");
    contains(&import, "finish_existing_import", "import can resume internal publish");

    let clone_helpers = read("botserver/crates/botvibe/src/git_mode_clone.rs");
    contains(&clone_helpers, "pub(super) fn clear_temp_clone", "safe temp clone cleanup");
    contains(&clone_helpers, "symlink_metadata(tmp)", "temp clone symlink is not followed");
    contains(&clone_helpers, "ensure_contained(tmp, parent)?", "temp clone removal is contained");
}

#[test]
fn timeout_errors_report_elapsed_time_and_checkout_size() {
    let policy = read("botserver/crates/botvibe/src/git_mode_checkout.rs");
    contains(
        &policy,
        "timed out after {timeout_secs}s (elapsed {elapsed_secs}s, partial checkout {} bytes in {} files)",
        "clone timeout error includes timeout, elapsed time and partial size",
    );
    contains(&policy, "workspace kept — retry the import to resume", "clone timeout is retryable");
    contains(
        &policy,
        "import push --all {repo} timed out after {timeout_secs}s (elapsed {elapsed_secs}s, checkout {} bytes in {} files)",
        "import push timeout error includes elapsed time and repo size",
    );
    contains(&policy, "failed after {elapsed_secs}s (timeout {timeout_secs}s", "exit errors include elapsed/timeout");
    contains(&policy, "dir_stats", "errors inspect bytes/files");
    contains(&policy, "is_symlink()", "partial size walk does not follow symlink loops");
}

#[test]
fn failed_checkout_keeps_project_and_exposes_retry_api_and_ui() {
    let workspace = read("botserver/crates/botvibe/src/projects_api/workspace.rs");
    contains(&workspace, "super::checkout::run_source_checkout(&registry, &p)", "create uses tracked checkout");
    contains(
        &workspace,
        "super::checkout::retained_checkout_failure(&registry, &p, &e)",
        "create keeps failed project",
    );
    excludes(
        &workspace,
        "compensating delete for failed checkout",
        "failed checkout must not delete the project row",
    );
    contains(
        &workspace,
        ".route(\n            \"/api/vibe/projects/:project_id/checkout/retry\",",
        "retry route registered",
    );
    contains(&workspace, "post(super::checkout::retry_project_checkout)", "retry handler wired");
    let checkout_branch = section(
        &workspace,
        "if p.source_control == \"github\" || p.source_control == \"import\"",
        "} else if p.source_control == \"git\"",
    );
    excludes(&checkout_branch, "registry.delete", "checkout failure keeps the row and workspace");
    contains(&checkout_branch, "retained_checkout_failure", "retryable failure response");

    let checkout = read("botserver/crates/botvibe/src/projects_api/checkout.rs");
    contains(&checkout, "CHECKOUT_STATUS_FAILED: &str = \"checkout_failed\"", "failed checkout status");
    contains(&checkout, "update_checkout_state", "checkout state persisted");
    contains(&checkout, "\"checkout_state\": \"checkout_failed\"", "payload checkout state");
    contains(&checkout, "\"checkout_failure\"", "payload failure detail");
    contains(&checkout, "\"retryable\": true", "failure marked retryable");
    contains(&checkout, "code: Some(\"checkout_failed\".to_string())", "machine-readable error code");
    contains(&checkout, "source checkout failed: {error}", "existing checkout error prefix preserved");
    contains(&checkout, "pub(crate) async fn retry_project_checkout", "retry handler");
    contains(&checkout, "crate::git_mode::ensure_github_clone(project)", "retry reuses checkout path");
    excludes(&checkout, "registry.delete", "failed checkout never deletes project");

    let registry = read("botserver/crates/botvibe/src/projects/registry.rs");
    contains(&registry, "pub fn update_checkout_state", "registry checkout state method");
    contains(
        &registry,
        "payload = (payload - 'checkout_failure') || $3::jsonb",
        "checkout state merges payload without clobbering fields",
    );
    contains(&registry, "clone_timeout_secs must be between 60 and 86400", "clone timeout validation");
    contains(&registry, "import_push_timeout_secs must be between 60 and 86400", "push timeout validation");
    contains(&registry, "payload[\"clone_depth\"]", "clone depth persisted");
    contains(&registry, "payload[\"clone_timeout_secs\"]", "clone timeout persisted");
    contains(&registry, "payload[\"import_push_timeout_secs\"]", "push timeout persisted");

    let schema = read("botserver/crates/botvibe/src/projects/schema.rs");
    for field in [
        "pub clone_depth: Option<u32>",
        "pub shallow_clone: Option<bool>",
        "pub clone_timeout_secs: Option<u64>",
        "pub import_push_timeout_secs: Option<u64>",
    ] {
        contains(&schema, field, "create-project checkout request field");
    }

    let new_project = read("botui/ui/suite/vibe/vibe-new-project.js");
    contains(&new_project, "shallowClone: false", "shallow clone state");
    contains(&new_project, "id=\"vnpShallow\"", "shallow clone checkbox");
    contains(&new_project, "vibe-np-shallow-label", "shallow clone label localized");
    contains(&new_project, "shallow_clone:", "shallow clone submitted");
    contains(&new_project, "data.code === \"checkout_failed\"", "checkout failure recognized");
    contains(&new_project, "vibe-np-checkout-failed-kept", "kept-project failure message localized");
    contains(&new_project, "loadVibeProjects()", "project list refreshes for Retry");

    let projects = read("botui/ui/suite/vibe/agents/02_projects.js");
    contains(&projects, "vibe-projects-checkout-failed", "failed checkout chip localized");
    contains(&projects, "vibe-projects-retry-checkout", "retry button localized");
    contains(&projects, "payload.checkout_failure", "failure detail surfaced");
    contains(&projects, "data-retry=", "retry action present");
    contains(&projects, "/checkout/retry", "retry endpoint called");
    contains(&projects, "function retryProjectCheckout", "retry action handler");
    contains(&projects, "aria-busy", "retry reports busy state");

    let info = read("botui/ui/suite/vibe/agents/03_project_info.js");
    contains(&info, "vibe-projects-checkout-error", "project info shows checkout error");
    contains(&info, "payload.checkout_failure.message", "project info reads failure detail");
}

#[test]
fn checkout_locale_catalogs_cover_all_ten_locales() {
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/suite-vibe.ftl"));
        for key in NEW_LOCALE_KEYS {
            let marker = format!("\n{key} = ");
            let occurrences = catalog.matches(marker.as_str()).count();
            assert!(
                occurrences >= 1,
                "locale {locale} is missing checkout key {key}"
            );
            assert_eq!(
                occurrences, 1,
                "locale {locale} defines checkout key {key} more than once"
            );
        }
    }
}
