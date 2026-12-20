use super::common::{read_repo, Checks};
use super::drive_harness::{name_of, query_params, DriveHarness};
use serde_json::json;

pub fn check() -> Result<(), String> {
    let guard = read_repo("botui/ui/suite/drive/modules/05a_listing_guard.js")?;
    let files = read_repo("botui/ui/suite/drive/modules/05_files.js")?;
    let render = read_repo("botui/ui/suite/drive/modules/06_render.js")?;
    let mut checks = Checks::new();
    checks.check(
        guard.contains("const DRIVE_PAGE_LIMIT = 200;")
            && guard.contains("function driveListPageParams(options)")
            && guard.contains("function loadMoreFiles()"),
        "listing guard declares the bounded page contract",
    );
    checks.check(
        files.contains("const params = driveListPageParams({")
            && files.contains("await apiRequest(\"/list?\" + params.toString())")
            && files.contains("drivePageState.items = files.slice();"),
        "loadFiles requests and stores one bounded page",
    );
    checks.check(
        render.contains("list.insertAdjacentHTML(\"beforeend\""),
        "renderFiles appends next-page rows without replacing the first page",
    );
    checks.check(
        !guard.contains("recursive") && !files.contains("recursive") && !render.contains("recursive"),
        "listing modules never request recursive descendants",
    );

    let first_page = vec![
        json!({"name": "Archive", "path": "Reports/Archive", "is_dir": true, "size": 0}),
        json!({"name": "Q1.pdf", "path": "Reports/Q1.pdf", "is_dir": false, "size": 42}),
    ];
    let second_page = vec![json!({
        "name": "Deep.pdf",
        "path": "Reports/Archive/Deep.pdf",
        "is_dir": false,
        "size": 7
    })];
    let mut harness = DriveHarness::new(json!({
        "items": first_page,
        "next_cursor": "cursor-2"
    }));
    harness.load_files("Reports", "bot.gbai")?;
    checks.check(
        harness.requests.len() == 1,
        format!(
            "first fold issues one listing request (requests={})",
            harness.requests.len()
        ),
    );
    let url = harness.requests.first().cloned().unwrap_or_default();
    checks.check(
        url.starts_with("/list?"),
        format!("request targets the listing route ({url})"),
    );
    let params = query_params(&url);
    checks.check(
        params.get("path").map(String::as_str) == Some("Reports"),
        "request asks for the open folder only",
    );
    checks.check(
        params.get("bucket").map(String::as_str) == Some("bot.gbai"),
        "request keeps the bucket",
    );
    checks.check(
        params.get("scope").map(String::as_str) == Some("bot"),
        "request keeps the scope",
    );
    checks.check(
        params.get("limit").map(String::as_str) == Some("200"),
        "request asks for one bounded page",
    );
    checks.check(
        !params.contains_key("continuation"),
        "first page has no continuation cursor",
    );
    checks.check(
        !params.contains_key("recursive"),
        "request does not ask for descendants",
    );
    checks.check(
        !url.contains("Archive/Deep"),
        "request does not name a descendant path",
    );

    checks.check(
        harness.content_html.contains("Q1.pdf"),
        "first page renders its file row",
    );
    checks.check(
        harness.content_html.contains("Archive"),
        "first page renders its folder row",
    );
    checks.check(
        !harness.content_html.contains("Deep.pdf"),
        "descendant from page two is not painted",
    );
    checks.check(
        harness.page_state.next_cursor.as_deref() == Some("cursor-2"),
        "page cursor is kept for Load more",
    );
    let stored_names: Vec<String> = harness.page_state.items.iter().map(name_of).collect();
    checks.check(
        stored_names == vec!["Archive".to_string(), "Q1.pdf".to_string()],
        "only page one is stored",
    );

    harness.response = json!({"items": second_page, "next_cursor": null});
    harness.load_more_files()?;
    checks.check(
        harness.requests.len() == 2,
        format!(
            "Load more issues exactly one next-page request (requests={})",
            harness.requests.len()
        ),
    );
    let next = query_params(harness.requests.get(1).map(String::as_str).unwrap_or(""));
    checks.check(
        next.get("limit").map(String::as_str) == Some("200"),
        "next page keeps the page size",
    );
    checks.check(
        next.get("continuation").map(String::as_str) == Some("cursor-2"),
        "next page carries the continuation cursor",
    );
    checks.check(
        next.get("path").map(String::as_str) == Some("Reports"),
        "next page stays on the same folder",
    );
    checks.check(
        harness.list_appended.contains("Deep.pdf"),
        "next page appends its row",
    );
    checks.check(
        harness.content_html.contains("Q1.pdf"),
        "first page rows survive the append",
    );
    checks.check(
        harness.page_state.items.len() == 3,
        "both pages are kept in order",
    );
    checks.check(
        harness.page_state.next_cursor.is_none(),
        "last page clears the cursor",
    );

    checks.finish("issue_3730_drive_first_page")
}
