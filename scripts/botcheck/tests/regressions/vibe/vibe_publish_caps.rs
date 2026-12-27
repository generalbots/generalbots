//! Offline Rust botcheck regression for #4517: Vibe static-site publish
//! budgets must cover the existing generalbots.org sites, separate the
//! source/app ceiling from the static-asset ceiling, keep hard upper bounds,
//! and report actionable size diagnostics.
//!
//! These checks read the shipped Rust sources only; they do not run a server,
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

fn const_value(source: &str, name: &str) -> u64 {
    let marker = format!("const {name}:");
    let start = source
        .find(&marker)
        .unwrap_or_else(|| panic!("missing constant {name}"));
    let rest = &source[start..];
    let value = rest
        .split_once("= ")
        .unwrap_or_else(|| panic!("constant {name} has no initializer"))
        .1
        .split(';')
        .next()
        .unwrap_or_else(|| panic!("constant {name} has no semicolon"));
    value
        .split('*')
        .map(|part| {
            part.trim()
                .replace('_', "")
                .parse::<u64>()
                .unwrap_or_else(|error| panic!("constant {name}: {error} in {part:?}"))
        })
        .product()
}

#[test]
fn static_site_budget_covers_first_party_sites_with_hard_bounds() {
    let budget = read("botserver/crates/botvibe/src/publish/budget.rs");

    let source_max = const_value(&budget, "PUBLISH_MAX_BYTES");
    let site_max = const_value(&budget, "STATIC_SITE_MAX_BYTES");
    let site_files = const_value(&budget, "STATIC_SITE_MAX_FILES");
    let site_single = const_value(&budget, "STATIC_SITE_MAX_SINGLE_FILE_BYTES");

    assert_eq!(source_max, 20 * 1024 * 1024, "source/app ceiling stays separate");
    assert_eq!(site_max, 256 * 1024 * 1024, "static site total ceiling");
    assert_eq!(site_files, 4_000, "static site file-count ceiling");
    assert_eq!(site_single, 25 * 1024 * 1024, "static site per-file ceiling");

    // First-party fixtures from the issue: generalbots/website (~122.76 MiB,
    // 397 files) and standard.generalbots.org (~52.17 MiB, 1,072 files), with
    // zero files over 10 MiB.
    let website_bytes: u64 = 123 * 1024 * 1024;
    let standard_bytes: u64 = 53 * 1024 * 1024;
    assert!(site_max >= website_bytes, "website fixture must fit total cap");
    assert!(site_max >= standard_bytes, "standard fixture must fit total cap");
    assert!(site_files >= 1_072, "standard fixture file count must fit");
    assert!(site_files >= 397, "website fixture file count must fit");
    assert!(
        site_single >= 10 * 1024 * 1024,
        "existing assets up to 10 MiB must fit per-file cap"
    );

    // Hard upper bounds stay bounded for DoS protection.
    assert!(site_max <= 512 * 1024 * 1024, "total cap must stay a hard bound");
    assert!(site_files <= 10_000, "file count cap must stay a hard bound");
    assert!(site_single <= 64 * 1024 * 1024, "per-file cap must stay a hard bound");

    contains(&budget, "PUBLISH_SOURCE_BUDGET", "source/app budget");
    contains(&budget, "STATIC_SITE_BUDGET", "static site budget");
    contains(&budget, "if files.len() > budget.max_files", "file-count boundary is strict >");
    contains(
        &budget,
        "largest.bytes > budget.max_single_file_bytes",
        "per-file boundary is strict >",
    );
    contains(&budget, "total > budget.max_total_bytes", "total boundary is strict >");
}

#[test]
fn budget_errors_report_actual_counts_bytes_and_largest_paths() {
    let budget = read("botserver/crates/botvibe/src/publish/budget.rs");
    contains(
        &budget,
        "actual: {} file(s), {total} bytes; largest directories: {}; largest files: {}",
        "diagnostics report actual files/bytes and largest directories/files",
    );
    contains(&budget, "fn top_directories", "directory aggregation");
    contains(&budget, "format!(\"{dir}/ ({count} files, {bytes} bytes)\")", "directory line");
    contains(&budget, "format!(\"{} ({} bytes)\", file.path, file.bytes)", "file line");
    contains(&budget, "fn top_files", "largest-file ranking");

    let deploy = read("botserver/crates/botvibe/src/deploy_source.rs");
    contains(
        &deploy,
        "deploy payload exceeds size budget ({limit} bytes); {diagnostics}",
        "deploy total error reports actual usage and largest paths",
    );
    contains(
        &deploy,
        "deploy payload file '{path}' is {bytes} bytes; the per-file limit is {limit}; {diagnostics}",
        "deploy per-file error reports actual usage and largest paths",
    );
    contains(
        &deploy,
        "deploy payload has {count} files; the limit is {limit}; {diagnostics}",
        "deploy file-count error reports actual usage and largest paths",
    );

    let sites = read("botserver/crates/botvibe/src/proxy_sites/sites.rs");
    contains(
        &sites,
        "payload is {total_bytes} bytes; the per-site limit is {limit} — publish to a VM instead; {diagnostics}",
        "proxy total error keeps existing string and appends diagnostics",
    );
    contains(
        &sites,
        "file '{path}' is {bytes} bytes; the per-file limit is {limit}; {diagnostics}",
        "proxy per-file error appends diagnostics",
    );
    contains(
        &sites,
        "payload has {count} files; the limit is {limit} — trim the workspace or publish to a VM; {diagnostics}",
        "proxy file-count error appends diagnostics",
    );
}

#[test]
fn proxy_limits_use_shared_site_budget_and_raw_payload_files() {
    let caddy = read("botserver/crates/botvibe/src/proxy_sites/caddy.rs");
    let sites = read("botserver/crates/botvibe/src/proxy_sites/sites.rs");
    let caddy_deploy = read("botserver/crates/botvibe/src/proxy_sites/caddy_deploy.rs");

    contains(
        &caddy,
        "pub(crate) const MAX_TOTAL_BYTES: usize = crate::publish::STATIC_SITE_MAX_BYTES as usize;",
        "proxy total cap shares the static-site budget",
    );
    contains(
        &sites,
        "pub(crate) const MAX_FILES: usize = STATIC_SITE_MAX_FILES;",
        "proxy file cap shares the static-site budget",
    );
    contains(
        &sites,
        "pub(crate) const MAX_SINGLE_FILE_BYTES: usize = STATIC_SITE_MAX_SINGLE_FILE_BYTES as usize;",
        "proxy per-file cap shares the static-site budget",
    );
    contains(
        &sites,
        "pub(crate) fn check_payload_limits<T: PayloadLimitEntry>(files: &[T]) -> Result<(), String>",
        "payload limits accept raw and JSON payloads",
    );
    contains(
        &sites,
        "impl PayloadLimitEntry for PayloadFile",
        "raw materialized payload entries are validated without JSON byte arrays",
    );
    contains(
        &sites,
        "pub(crate) fn check_serveability<T: PayloadLimitEntry>",
        "serveability uses raw payload paths",
    );
    contains(
        &caddy,
        "files: &[crate::publish::PayloadFile],",
        "stage_payload consumes the already materialized payload",
    );
    contains(&caddy, "check_payload_limits(files)?;", "stage_payload checks shared limits");
    contains(
        &caddy,
        "preserve_well_known(site_dir, &new_dir)?;",
        "#4519 well-known preservation stays in staging",
    );
    contains(
        &caddy_deploy,
        "let files = crate::deploy_source::materialize_files(project, deploy_rev)?;",
        "deploy materializes once",
    );
    contains(
        &caddy_deploy,
        "check_serveability(&files, python)?;",
        "serveability runs on materialized files",
    );
    contains(
        &caddy_deploy,
        "stage_payload(project, &site_dir, &files)?;",
        "staging receives the same materialized files (no second archive)",
    );
    contains(
        &caddy_deploy,
        "let site_config = site_config_from_payload(&project.payload)?;",
        "#4519 site_config validation stays before proxy mutation",
    );
}

#[test]
fn deploy_source_streams_git_archive_and_keeps_publish_root_and_git_backed_modes() {
    let deploy = read("botserver/crates/botvibe/src/deploy_source.rs");

    // #4516 / #4518 behavior must stay intact.
    contains(
        &deploy,
        "matches!(source_control, \"git\" | \"github\" | \"import\")",
        "github/import remain git-backed",
    );
    contains(&deploy, "pub fn project_publish_root", "publish_root reader");
    contains(&deploy, "pub fn strip_publish_root", "publish_root stripper");
    contains(
        &deploy,
        "let safe = crate::vm_lifecycle::VmLifecycle::project_slug(&project.name);",
        "#4520 canonical checkout slug",
    );
    absent(&deploy, "sanitize_project_id", "legacy sanitizer removed by #4520");
    contains(
        &deploy,
        "publish_root '{root}' contains a symlink entry: {path}",
        "publish_root symlink guard",
    );

    // #4517: no more 20 MiB shared archive cap and no bounded stdout pipe.
    absent(&deploy, "publish_max_bytes_budget", "old shared 20 MiB budget");
    contains(
        &deploy,
        "let budget = site_workspace_budget();",
        "git archive uses the static-site budget",
    );
    contains(
        &deploy,
        "check_payload_budget(&metas, budget)",
        "git archive validates all three limits before reading contents",
    );
    contains(
        &deploy,
        "\"--output={}\"",
        "git archive writes to a private temp file",
    );
    absent(
        &deploy,
        "git_run(&cwd, &[\"archive\", \"--format=tar\", &revision])",
        "no bounded-stdout git archive pipe",
    );
    contains(&deploy, "fn read_archive_metadata", "tar metadata pass");
    contains(&deploy, "fn read_archive_contents", "tar content pass");
    contains(&deploy, "PayloadFile", "raw payload file transport");
}

#[test]
fn workspace_collection_preserves_publish_root_slug_and_website_probe() {
    let collect = read("botserver/crates/botvibe/src/publish/collect.rs");
    let site = read("botserver/crates/botvibe/src/publish/site.rs");
    let run_tier = read("botserver/crates/botvibe/src/projects_api/workspace_run_tier.rs");
    let workspace_files = read("botserver/crates/botvibe/src/projects_api/workspace_files.rs");

    // #4518 publish_root is enforced in both workspace and archive collectors.
    contains(
        &collect,
        "publish_root: Option<&str>,",
        "walk_workspace keeps publish_root parameter",
    );
    contains(
        &collect,
        "publish_root '{root_dir}' contains a symlink entry: {rel_native}",
        "workspace publish_root symlink rejection",
    );
    contains(
        &collect,
        "crate::deploy_source::strip_publish_root(&rel_native, publish_root)",
        "workspace paths are stripped to the publish root",
    );
    contains(
        &collect,
        "validate_publish_root_dir(&dir, root, &key)?",
        "workspace publish_root directory validation",
    );
    contains(
        &collect,
        "crate::deploy_source::project_publish_root(project)?",
        "payload collection reads project publish_root",
    );

    // #4520 canonical workspace slug.
    contains(
        &collect,
        "VmLifecycle::project_slug(&project.name)",
        "collect uses canonical project slug",
    );
    contains(
        &site,
        "VmLifecycle::project_slug(&project.name)",
        "site collector uses canonical project slug",
    );

    // #4517 static site collection checks the shared budget and diagnostics.
    contains(
        &collect,
        "pub(crate) fn collect_workspace_payload",
        "raw workspace payload collector exists",
    );
    contains(
        &collect,
        "check_payload_budget(&metas, budget)",
        "workspace payload validates budget before reading contents",
    );
    contains(
        &collect,
        "\"workspace exceeds publish size budget ({limit} bytes); {diagnostics}\"",
        "workspace total error keeps existing prefix and appends diagnostics",
    );

    // Website Run probes paths only; the real materialization happens through
    // the proxy site budget in do_publish/deploy_source.
    contains(
        &run_tier,
        "if project.project_type == \"website\" {",
        "Run probes website workspaces directly",
    );
    contains(
        &run_tier,
        "return crate::publish::probe_workspace_files(project);",
        "website Run avoids collecting payload contents",
    );
    contains(
        &run_tier,
        "crate::publish::collect_workspace_files(project)",
        "non-website Run still collects files behind lock",
    );
    contains(
        &run_tier,
        "collect_workspace_locked",
        "#4462 scaffold-locked collection helper remains",
    );
    let website_at = workspace_files
        .find("if project.project_type == \"website\" {")
        .expect("website branch");
    let second_collect_at = workspace_files
        .rfind("collect_workspace_locked(&project).await")
        .expect("VM collection");
    assert!(
        website_at < second_collect_at,
        "website Run must branch to the proxy before the VM payload collection"
    );
    contains(
        &workspace_files,
        "files.is_empty() && crate::scaffold::vibe_owns_workspace",
        "#3927 seed ownership guard remains intact",
    );
}

#[test]
fn proxy_boundary_test_uses_updated_constants() {
    let tests = read("botserver/crates/botvibe/src/proxy_sites/tests.rs");
    contains(
        &tests,
        "use super::sites::{check_payload_limits, MAX_FILES, MAX_SINGLE_FILE_BYTES};",
        "boundary test imports updated limits",
    );
    contains(
        &tests,
        "use super::caddy::{MAX_TOTAL_BYTES, RESERVED_SLUGS};",
        "boundary test imports updated total cap",
    );
    contains(
        &tests,
        "\"content\": \"x\".repeat(MAX_SINGLE_FILE_BYTES + 1)",
        "per-file boundary test",
    );
    contains(
        &tests,
        "(0..(MAX_FILES + 1))",
        "file-count boundary test",
    );
    contains(
        &tests,
        "let needed = (MAX_TOTAL_BYTES / (MAX_SINGLE_FILE_BYTES - 1)) + 2;",
        "total boundary test scales with updated caps",
    );
}

#[test]
fn publish_ui_states_budgets_and_exact_offload_steps() {
    let guidance = read("botui/ui/suite/vibe/vibe-publish-guidance.js");
    for (needle, label) in [
        ("var STATIC_SITE_MAX_BYTES = 256 * 1024 * 1024;", "UI total matches Rust budget"),
        ("var STATIC_SITE_MAX_FILES = 4000;", "UI file cap matches Rust budget"),
        (
            "var STATIC_SITE_MAX_SINGLE_FILE_BYTES = 25 * 1024 * 1024;",
            "UI per-file cap matches Rust budget",
        ),
        ("var PUBLISH_MAX_BYTES = 20 * 1024 * 1024;", "UI source budget matches Rust ceiling"),
        ("Static website publish limits: 256 MiB total, 4,000 files, ", "UI limits line"),
        ("25 MiB per file", "UI per-file limit"),
        ("object storage/CDN", "UI names the offload target"),
        ("Publish directory to the static root", "UI names the publish root step"),
        ("export-ignore", "UI names the git export-ignore step"),
        ("actual bytes/files and the largest directories and files", "UI diagnostics wording"),
    ] {
        contains(&guidance, needle, label);
    }

    let partial = read("botui/ui/suite/partials/vibe.html");
    contains(&partial, "/suite/vibe/vibe-publish-guidance.js", "Vibe partial loads guidance");
    let helper_at = partial
        .find("vibe-publish-guidance.js")
        .expect("guidance script tag");
    for later in [
        "vibe-new-project.js",
        "dialog-deploy/01_ui.js",
        "vibe-run-context.js",
    ] {
        let at = partial.find(later).unwrap_or_else(|| panic!("missing {later}"));
        assert!(
            helper_at < at,
            "guidance must load before {later} in partials/vibe.html"
        );
    }
    let deploy_html = read("botui/ui/suite/vibe/deploy.html");
    let deploy_helper_at = deploy_html
        .find("vibe-publish-guidance.js")
        .expect("deploy page guidance script tag");
    let deploy_ui_at = deploy_html
        .find("dialog-deploy/01_ui.js")
        .expect("deploy page dialog script tag");
    assert!(
        deploy_helper_at < deploy_ui_at,
        "guidance must load before the deploy dialog on deploy.html"
    );

    let new_project = read("botui/ui/suite/vibe/vibe-new-project.js");
    contains(
        &new_project,
        "id=\"vnpPublishGuidance\"",
        "Website New Project shows publish guidance",
    );
    contains(
        &new_project,
        "VibePublishGuidance",
        "New Project uses the shared guidance module",
    );

    let info = read("botui/ui/suite/vibe/agents/03_project_info.js");
    contains(
        &info,
        "id=\"vibePublishGuidance\"",
        "Project Info shows publish guidance",
    );
    contains(
        &info,
        "VibePublishGuidance",
        "Project Info uses the shared guidance module",
    );

    let context = read("botui/ui/suite/vibe/vibe-run-context.js");
    contains(
        &context,
        "guidance.id = \"vibeDeployGuidance\";",
        "inline Deploy confirmation shows publish guidance",
    );
    contains(
        &context,
        "row.appendChild(guidance);",
        "inline Deploy confirmation mounts the guidance",
    );

    let deploy_ui = read("botui/ui/suite/vibe/dialog-deploy/01_ui.js");
    contains(
        &deploy_ui,
        "guidance.id = \"vibeDeployPublishGuidance\";",
        "Deploy dialog shows publish guidance",
    );

    let deploy_css = read("botui/ui/suite/vibe/vibe-deploy.css");
    contains(&deploy_css, ".vibe-publish-guidance", "publish guidance styles");
    let context_css = read("botui/ui/suite/vibe/vibe-run-review.css");
    contains(&context_css, ".vibe-deploy-guidance", "deploy confirmation guidance styles");
}
