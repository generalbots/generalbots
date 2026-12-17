use super::*;

#[test]
pub(crate) fn integrations_drive_search_fixtures_and_source_contracts() {
    let mut c = Checker::new();

    let mut files = DriveFilesState {
        query: "Q&A report".to_string(),
        next_page_token: "next/page".to_string(),
        ..DriveFilesState::default()
    };
    let mut node = DriveNode {
        provider: "gdrive".to_string(),
        folder_id: "nested".to_string(),
        drive_id: "drive-9".to_string(),
        ..DriveNode::default()
    };
    let params_for = |files: &DriveFilesState, node: &DriveNode| {
        parse_url_params(&files_browse_url(files, node))
    };
    c.check(
        params_for(&files, &node).get("drive_wide").map(String::as_str) == Some("true"),
        "Google Drive search opts into drive-wide search",
    );
    c.check(
        params_for(&files, &node).get("drive_id").map(String::as_str) == Some("drive-9"),
        "Google Drive search retains selected drive",
    );
    c.check(
        params_for(&files, &node).get("q").map(String::as_str) == Some("Q&A report"),
        "Google Drive search encodes current query",
    );
    c.check(
        params_for(&files, &node).get("page_token").map(String::as_str) == Some("next/page"),
        "Google Drive search retains page token",
    );

    node.drive_id.clear();
    c.check(
        params_for(&files, &node).get("drive_wide").map(String::as_str) == Some("true"),
        "Google Drive search remains drive-wide without a drive id",
    );
    c.check(
        !params_for(&files, &node).contains_key("drive_id"),
        "empty drive id is omitted",
    );

    files.query.clear();
    c.check(
        !params_for(&files, &node).contains_key("drive_wide"),
        "folder browsing is not marked drive-wide",
    );
    c.check(
        params_for(&files, &node).get("folder_id").map(String::as_str) == Some("nested"),
        "folder browsing keeps selected folder",
    );

    node.provider = "onedrive".to_string();
    files.query = "report".to_string();
    c.check(
        !params_for(&files, &node).contains_key("drive_wide"),
        "OneDrive search never opts into drive_wide",
    );
    c.check(
        params_for(&files, &node).get("folder_id").map(String::as_str) == Some("nested"),
        "OneDrive search keeps folder scope",
    );

    let mut state = DriveFilesState {
        node: Some(DriveNode {
            provider: "gdrive".to_string(),
            drive_id: "drive-9".to_string(),
            ..DriveNode::default()
        }),
        query: "report".to_string(),
        crumbs: vec![DriveNode {
            folder_id: "unrelated".to_string(),
            ..DriveNode::default()
        }],
        ..DriveFilesState::default()
    };
    let mut search_value = "report".to_string();
    let opened = files_open_entry(
        &mut state,
        &DriveEntry {
            id: "result-folder".to_string(),
            name: "Report".to_string(),
            is_folder: true,
            provider: "gdrive".to_string(),
        },
        &mut search_value,
    );
    c.check(opened.is_some(), "opening a Google Drive folder triggers browse");
    if let Some((node, crumbs)) = opened {
        c.check(state.query.is_empty(), "opening a search result clears the query");
        c.check(search_value.is_empty(), "opening a search result clears the search field");
        c.check(
            node.folder_id == "result-folder",
            "opened node targets the result folder",
        );
        c.check(node.drive_id == "drive-9", "opened node keeps the drive id");
        c.check(
            crumbs.len() == 1,
            "drive-wide result crumbs restart at the opened folder",
        );
    }

    let mut state = DriveFilesState {
        query: "report".to_string(),
        request: 0,
        ..DriveFilesState::default()
    };
    let node = DriveNode {
        provider: "gdrive".to_string(),
        folder_id: "nested".to_string(),
        drive_id: "drive-9".to_string(),
        ..DriveNode::default()
    };
    let mut requests: Vec<BTreeMap<String, String>> = Vec::new();
    {
        let mut fetch = |url: &str| -> Value {
            let parsed = parse_url_params(url);
            requests.push(parsed);
            if requests.len() == 1 {
                json!({"items": [], "next_page_token": "next/page"})
            } else {
                json!({"items": [], "next_page_token": ""})
            }
        };
        files_browse(&mut state, &node, false, &mut fetch);
        files_browse(&mut state, &node, true, &mut fetch);
    }
    c.check(
        state.status == "empty",
        "second empty Google Drive page finishes empty",
    );
    c.check(
        requests.len() == 2,
        "two paginated requests are made",
    );
    if requests.len() == 2 {
        c.check(
            requests[0].get("drive_wide").map(String::as_str) == Some("true"),
            "first Google Drive search page is drive-wide",
        );
        c.check(
            requests[1].get("page_token").map(String::as_str) == Some("next/page"),
            "continuation sends next page token",
        );
        c.check(
            requests[1].get("drive_id").map(String::as_str) == Some("drive-9"),
            "continuation keeps selected drive",
        );
        c.check(
            requests[1].get("drive_wide").map(String::as_str) == Some("true"),
            "continuation stays drive-wide",
        );
    }
    // The first page is ready while a continuation exists (checked separately).
    let mut state2 = DriveFilesState {
        query: "report".to_string(),
        ..DriveFilesState::default()
    };
    let mut first_status = None;
    {
        let mut fetch = |_url: &str| -> Value {
            json!({"items": [], "next_page_token": "next/page"})
        };
        files_browse(&mut state2, &node, false, &mut fetch);
        first_status = Some(state2.status.clone());
        c.check(state2.has_more, "empty search page with continuation has more");
    }
    c.check(
        first_status.as_deref() == Some("ready"),
        "empty search page with a continuation stays ready for paging",
    );

    let files_state_src =
        read_repo("botui/ui/suite/integrations/modules/10_files_state.js");
    let files_list_src =
        read_repo("botui/ui/suite/integrations/modules/10c_files_list.js");
    for marker in [
        "namespace.filesQuery = function",
        "value !== undefined && value !== null && String(value) !== \"\"",
        "namespace.filesEntry = function",
        "namespace.filesEntries = function",
        "namespace.filesUrls",
    ] {
        c.contains(&files_state_src, marker, &format!("10_files_state.js keeps {marker}"));
    }
    for marker in [
        "namespace.filesBrowseUrl = function",
        "drive_id: node.driveId || \"\"",
        "q: search",
        "drive_wide: search ? true : \"\"",
        "page_token: files.nextPageToken",
        "namespace.filesBrowse = async function",
        "files.nextPageToken = config.append ? files.nextPageToken : \"\"",
        "files.items = config.append ? files.items.concat(entries) : entries",
        "var moreSearchResults = node.provider === \"gdrive\" && files.query && files.hasMore",
        "files.status = files.items.length || moreSearchResults ? \"ready\" : \"empty\"",
        "namespace.filesOpenEntry = function",
        "if (node.provider === \"gdrive\" && files.query)",
        "files.query = \"\"",
        "crumbs = []",
        "crumbs: crumbs.concat([node])",
    ] {
        c.contains(&files_list_src, marker, &format!("10c_files_list.js keeps {marker}"));
    }

    c.finish();
}

// ─────────────────────────────────────────────────────────────────────────────
// 5. issue_3350_research_sources.test.js
// ─────────────────────────────────────────────────────────────────────────────

#[test]
pub(crate) fn issue_3350_research_sources_contract() {
    let search = read_repo("botserver/crates/botresearch/src/handle_search.rs");
    let sources = read_repo("botserver/crates/botresearch/src/handle_export_citations.rs");
    let html = read_repo("botui/ui/suite/research/research.html");
    let inline = read_repo("botui/ui/suite/research/research-inline.js");
    let mut c = Checker::new();

    c.check(
        search.contains("id=\"sources-list\"") && search.contains("hx-swap-oob"),
        "search response carries the out-of-band #sources-list fragment",
    );
    c.contains(
        &search,
        "sources_oob(&results)",
        "both answer branches emit the sources fragment",
    );
    c.check(
        search.contains("class=\\\"citation\\\"") && search.contains("data-source="),
        "answer citations are clickable numbered buttons",
    );
    c.check(
        search.contains("source-detail-card") && search.contains("data-id="),
        "source cards carry an id and a stable data-source index",
    );
    c.check(
        search.contains("sources-empty") && search.contains("No sources"),
        "an empty result set renders an explicit No sources state",
    );

    c.check(
        regex_matches(r"params\.category\.or\(params\.q\)", &sources),
        "handle_sources reads category and falls back to q",
    );
    c.contains(
        &sources,
        "sources_query(&category, &scope)",
        "handle_sources applies the category SQL",
    );
    c.check(
        sources.contains("Html(html)")
            && !regex_matches(r#"Json\(serde_json::json!\(\{ *"sources""#, &sources),
        "handle_sources responds with HTML, never a JSON sources blob",
    );
    c.check(
        sources.contains("sources-list-inner")
            && sources.contains("format_source_item(doc, index + 1)"),
        "category results use the same source card renderer as the pane",
    );
    c.check(
        regex_matches(r#""docs" \| "documents""#, &sources)
            && sources.contains("NOT COALESCE"),
        "the Documents category lists non-web sources instead of matching collection names",
    );

    c.check(
        regex_matches(r#"<aside class="sources-panel" id="sources-panel">"#, &html),
        "the Sources pane is rendered visible, not hidden",
    );
    c.check(
        html.contains("id=\"sources-list\"")
            && html.contains("research-sources-empty-initial"),
        "the pane has a real initial empty state",
    );
    c.contains(
        &inline,
        "/api/ui/research/sources?category=",
        "category buttons request the selected category",
    );
    c.check(
        inline.contains("classList.remove(\"hidden\")") && inline.contains("revealSource"),
        "a search/citation reveals the pane and highlights the matching source",
    );
    c.check(
        inline.contains("export/citations?format=json&q=${encodeURIComponent(query)}"),
        "citation export sends the current query instead of asking again",
    );

    c.finish();
}

