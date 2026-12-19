use super::support::OrAssert;
use super::issue_3728_drive::DriveModel;
use super::issue_3728_loader::{query_params, Loader};
use super::support::{regex, require_text, suite};
use serde_json::json;

#[test]
fn classic_modules_load_as_one_ordered_wave_and_retry_on_failure() {
    let loader_source = super::support::read("botui/ui/suite/drive/drive-module-loader.js");
    let mut run = Loader::new(&loader_source);
    run.start();
    let core_len = run.scripts.len();
    let names: Vec<String> = run.scripts.iter().map(|script| script.src.clone()).collect();
    assert!(
        names.iter().any(|src| src.contains("06_render.js")),
        "renderer starts in core wave"
    );
    let excluded = regex(r"08_preview|09_ai|14_quick_open|99_init");
    assert!(
        names.iter().all(|src| !excluded.is_match(src)),
        "preview, AI, Quick Open and initialization stay out of core wave"
    );
    assert!(
        run.scripts.iter().all(|script| !script.async_flag),
        "classic scripts execute in insertion order"
    );
    assert!(
        names
            .iter()
            .all(|src| !query_params(src).contains_key("_")),
        "no timestamp cache keys"
    );
    let list_asset = names
        .iter()
        .find(|src| src.contains("05_files.js"))
        .or_assert("05_files module");
    let list_params = query_params(list_asset);
    assert_eq!(list_params.get("v").map(String::as_str), Some("2"));
    assert_eq!(list_params.get("rev").map(String::as_str), Some("7.7.7"));
    assert_eq!(
        query_params(&names[0]).get("v").map(String::as_str),
        Some("7.7.7"),
        "core uses a stable revision"
    );

    let before_reentry = run.scripts.len();
    run.start();
    assert_eq!(run.scripts.len(), before_reentry, "reentry while loading does not duplicate core");
    run.finish_core(false);
    let init = run.scripts.last().or_assert("init script");
    assert!(
        init.src.contains("99_init.js"),
        "initialization follows every essential dependency"
    );
    run.init_loaded();
    assert!(run.loaded, "successful initialization sets loaded guard");

    let added = run.load_feature("preview");
    let preview_len = run.scripts.len() - (core_len + 1);
    assert_eq!(preview_len, 3, "preview starts its own ordered wave");
    assert!(
        run.scripts[core_len + 1..]
            .iter()
            .all(|script| !script.async_flag)
    );
    assert_eq!(added, 3);
    let before_reopen = run.scripts.len();
    run.start();
    assert_eq!(
        run.scripts.len(),
        before_reopen,
        "reopening with preview pending does not repeat initialization"
    );

    let mut failure = Loader::new(&loader_source);
    failure.start();
    failure.finish_core(true);
    assert_eq!(failure.button_text, "Retry", "essential failure exposes Retry");
    assert!(
        failure.content_html.contains("role=\"status\""),
        "failure has a live status"
    );
    assert!(
        !failure.scripts.iter().any(|script| script.src.contains("99_init.js")),
        "partial core wave cannot start initialization"
    );
}

fn folder_item() -> serde_json::Value {
    json!({
        "name": "Reports",
        "path": "acme.gbai/acme.gbdrive/Reports",
        "is_dir": true
    })
}

#[test]
fn root_navigation_reuses_probe_rows_and_hits_list_once() {
    let folder = folder_item();
    let mut first = DriveModel::new(json!([folder]), 200, None);
    first.load_branch_drive_tab();
    let list_calls: Vec<&String> = first
        .calls
        .iter()
        .filter(|url| url.starts_with("/api/files/list"))
        .collect();
    assert_eq!(list_calls.len(), 1, "default Root navigation issues one /list request");
    assert_eq!(first.rendered.len(), 1, "Root folder row rendered once");
    assert_eq!(first.rendered[0], vec!["Reports"], "probe rows reach first render");
    assert_eq!(first.content.html, "rows", "first render paints content pane");
    let params = query_params(list_calls[0]);
    assert_eq!(params.get("bucket").map(String::as_str), Some("acme.gborg"));
    assert_eq!(
        params.get("path").map(String::as_str),
        Some("acme.gbai/acme.gbdrive"),
        "list targets Root page"
    );
    assert_eq!(params.get("scope").map(String::as_str), Some("bot"));

    let mut empty = DriveModel::new(json!([]), 200, None);
    empty.load_branch_drive_tab();
    let empty_calls: Vec<&String> = empty
        .calls
        .iter()
        .filter(|url| url.starts_with("/api/files/list"))
        .collect();
    assert_eq!(empty_calls.len(), 1, "empty Root still issues one /list request");
    assert_eq!(empty.rendered.len(), 1);
    assert!(empty.rendered[0].is_empty(), "empty folder renders empty state");
    assert!(
        !empty.content.attrs.contains_key("aria-busy"),
        "successful empty page clears busy"
    );

    first.refresh();
    let refresh_calls = first
        .calls
        .iter()
        .filter(|url| url.starts_with("/api/files/list?"))
        .count();
    assert_eq!(refresh_calls, 2, "Refresh reads a new first page instead of replaying discovery");

    let mut known = DriveModel::new(
        json!({"items": [folder], "next_cursor": "next"}),
        200,
        Some("acme.gborg"),
    );
    known.load_branch_drive_tab();
    assert_eq!(known.calls.len(), 1, "known org bucket lists Root directly");
    assert_eq!(known.rendered.len(), 1);
    assert_eq!(known.rendered[0], vec!["Reports"]);

    let mut failure =
        DriveModel::new(json!({"message": "Drive unavailable"}), 503, Some("acme.gborg"));
    failure.load_branch_drive_tab();
    assert!(
        failure.rendered.is_empty() && failure.content.html.contains("role=\"alert\""),
        "failed listing reports an error instead of rendering empty"
    );
    assert!(!failure.content.attrs.contains_key("aria-busy"), "error clears busy");

    let mut probe_failure = DriveModel::new(json!({"message": "Drive unavailable"}), 503, None);
    probe_failure.load_branch_drive_tab();
    assert_eq!(probe_failure.calls.len(), 1);
    assert!(probe_failure.content.html.contains("role=\"alert\""));
    assert!(
        !probe_failure.content.attrs.contains_key("aria-busy"),
        "probe error clears busy"
    );
}

#[test]
fn loader_and_listing_sources_pin_startup_contract() {
    let loader = suite("drive/drive-module-loader.js");
    let tabs = suite("drive/modules/05_files_tabs.js");
    let files = suite("drive/modules/05_files.js");
    require_text(&loader, "script.async = false;", "classic scripts inserted in order");
    require_text(
        &loader,
        "if (window.__GB_DRIVE_MODULES_LOADING__ || window.__GB_DRIVE_MODULES_LOADED__) return;",
        "reentry guard",
    );
    require_text(&loader, "role=\"status\"", "retry failure has live status");
    require_text(&loader, "action-retry", "retry label key");
    require_text(&loader, "function moduleUrl(src, revision)", "stable module URL builder");
    require_text(
        &loader,
        "url.searchParams.set(url.searchParams.has(\"v\") ? \"rev\" : \"v\", revision);",
        "revision query strategy",
    );
    require_text(&tabs, "const navigationId = beginDriveListingRequest();", "branch tab tracks navigation");
    require_text(
        &tabs,
        "const firstPage = currentBucket ? null : await discoverBuckets(navigationId);",
        "probe reuse",
    );
    require_text(
        &files,
        "const useFirstPage = firstPage && firstPage.navigationId === driveListingGeneration;",
        "first page reuse requires navigation match",
    );
    require_text(&files, "var target = currentDriveListingTarget(generation);", "listing target captured");
    require_text(&files, "if (!isDriveListingCurrent(target)) return;", "stale listing dropped");
    require_text(&files, "role=\"alert\"", "failure alert markup");
    require_text(&files, "content.removeAttribute(\"aria-busy\");", "busy cleared");
}
