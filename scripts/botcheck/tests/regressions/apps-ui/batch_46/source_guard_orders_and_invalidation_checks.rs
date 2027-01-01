use super::support::OrAssert;
use super::drive_listing_key::{
    row, DriveApp, DriveRow, BUCKET, EVENTS_SOURCE, FILES_SOURCE, GUARD_SOURCE, LOADER_SOURCE,
    MY_FILES_PATH, RENDER_SOURCE, ROOT_PATH, TABS_SOURCE,
};
use super::support::{require_match, require_text, suite, url_encode};

#[test]
fn source_guard_orders_and_invalidation_checks() {
    let loader = suite(LOADER_SOURCE);
    let guard = suite(GUARD_SOURCE);
    let files = suite(FILES_SOURCE);
    let events = suite(EVENTS_SOURCE);
    let render = suite(RENDER_SOURCE);
    require_text(&suite(TABS_SOURCE), "async function loadMyFilesTab()", "my files tab loader");

    require_text(&loader, "05a_listing_guard.js", "fresh start loads listing guard");
    let guard_pos = loader.find("05a_listing_guard.js").or_assert("guard in loader");
    let files_pos = loader.find("05_files.js").or_assert("files in loader");
    assert!(guard_pos < files_pos, "guard loads before search code");

    require_text(&guard, "let driveSearchGeneration = 0;", "search generation");
    require_text(&guard, "let driveSearchState = null;", "search state");
    require_text(&guard, "driveSearchGeneration += 1;", "new search bumps generation");
    require_text(&guard, "if (!request || request.generation !== driveSearchGeneration) return false;", "generation check");
    require_text(&guard, "if (request.listingGeneration !== driveListingGeneration) return false;", "listing generation check");
    require_text(&guard, "if (request.mountGeneration !== driveMountGeneration) return false;", "mount generation check");
    require_match(&guard, r"\) === driveListingKey\(request\);", "location key check");
    require_text(&guard, "driveSearchState = null;", "tab switch clears search state");

    require_text(&files, "const request = beginDriveSearchRequest(query, everywhere);", "search starts guarded request");
    let current_checks = files.matches("if (!isDriveSearchCurrent(request)) return;").count();
    assert!(current_checks >= 2, "search success/empty and failure branches check guard");
    require_text(&files, "if (!isDriveListingCurrent(target)) return;", "listing checks guard");
    require_text(&files, "selectedFiles.clear();", "navigation clears selection");
    require_text(&files, "function showDriveListingLoading(content) {", "listing loading state");
    require_text(&files, "if (generation === driveListingGeneration) content.removeAttribute(\"aria-busy\");", "only newest clears busy");
    require_text(&files, "noteDriveUploadFolderSwitch();", "listing notes upload folder switch");
    require_text(&events, "var tab = document.querySelector('.top-tab[data-tab=\"' + tabName + '\"]');", "switchTab clicks top tab");
    require_text(&events, "if (typeof clearDriveSearchState === \"function\") clearDriveSearchState();", "tab switch clears search");
    require_text(&events, "selectedFiles.clear();", "tab switch clears selection");
    require_text(&events, "case TAB_MYFILES:", "my files tab case");
    require_text(&render, "function toggleSelection(path) {", "toggle selection helper");
    require_text(&render, "bar.style.display = selectedFiles.size > 0 ? \"flex\" : \"none\";", "selection bar visibility");
    require_text(&render, "countEl.textContent = selectedFiles.size;", "selection count text");
}

#[test]
fn late_root_search_cannot_replace_my_files_listing() {
    let mut app = DriveApp::boot();
    let root_search = app.search_files("root-marker", true);
    assert_eq!(app.request_count(), 1, "Root search issues one request");
    assert!(app.last_endpoint().starts_with("/search?"), "first request is search endpoint");
    assert!(app.last_endpoint().contains("query=root-marker"), "search carries Root query");
    assert!(app.content_text.contains("Searching"), "pending search status visible");

    app.switch_to_my_files();
    assert_eq!(app.current_tab, "myfiles", "tab switch activates My Files");
    assert!(app.search_state.is_none(), "tab switch clears pending search state");
    assert_eq!(app.request_count(), 2, "My Files issues its own listing request");
    assert!(app.last_endpoint().starts_with("/list?"), "tab switch requests listing");
    assert!(
        app.last_endpoint()
            .contains(&format!("path={}", url_encode(MY_FILES_PATH))),
        "listing belongs to My Files path: {}",
        app.last_endpoint()
    );

    let my_files_request = app
        .request_log
        .last()
        .map(|meta| meta.id)
        .or_assert("my files request");
    app.resolve(my_files_request, vec![row("myfile.txt", MY_FILES_PATH)]);
    assert!(app.content_text.contains("myfile.txt"), "My Files rows paint before old search resolves");
    assert!(app.breadcrumb_text.contains("ana"), "breadcrumb belongs to My Files");

    app.resolve(root_search, vec![row("root-marker.txt", ROOT_PATH)]);
    assert!(!app.content_text.contains("root-marker.txt"), "late Root search cannot paint under My Files");
    assert!(app.content_text.contains("myfile.txt"), "My Files rows survive stale search");
    assert_eq!(app.current_tab, "myfiles", "active tab stays My Files");
    assert_eq!(app.current_path, MY_FILES_PATH, "current folder stays My Files");
    assert!(app.breadcrumb_text.contains("ana"), "breadcrumb stays on My Files");
    assert!(app.notifications.is_empty(), "stale search announces nothing");
}

#[test]
fn newer_query_survives_late_older_result() {
    let mut app = DriveApp::boot();
    app.switch_to_my_files();
    let my_files_request = app
        .request_log
        .last()
        .map(|meta| meta.id)
        .or_assert("my files request");
    app.resolve(my_files_request, vec![row("myfile.txt", MY_FILES_PATH)]);

    let older = app.search_files("older-query", true);
    let older_endpoint = app.last_endpoint().to_string();
    let newer = app.search_files("newer-query", true);
    let newer_endpoint = app.last_endpoint().to_string();
    assert_ne!(older_endpoint, newer_endpoint, "two searches are separate requests");

    app.resolve(newer, vec![row("newer-result.txt", MY_FILES_PATH)]);
    assert!(app.content_text.contains("newer-result.txt"), "newest query paints first");

    app.resolve(older, vec![row("older-result.txt", MY_FILES_PATH)]);
    assert!(app.content_text.contains("newer-result.txt"), "newest query survives older query");
    assert!(!app.content_text.contains("older-result.txt"), "older query never paints");
    assert_eq!(app.notifications.len(), 1, "only newest query announces result");
}

#[test]
fn stale_search_failure_and_empty_result_cannot_paint_or_notify() {
    let mut app = DriveApp::boot();
    app.switch_to_my_files();
    let my_files_request = app
        .request_log
        .last()
        .map(|meta| meta.id)
        .or_assert("my files request");
    app.resolve(my_files_request, vec![row("myfile.txt", MY_FILES_PATH)]);
    let older = app.search_files("older-query", true);
    let newer = app.search_files("newer-query", true);
    app.resolve(newer, vec![row("newer-result.txt", MY_FILES_PATH)]);
    app.resolve(older, vec![row("older-result.txt", MY_FILES_PATH)]);
    assert_eq!(app.notifications.len(), 1, "baseline single notification");

    let restore = app.load_files(MY_FILES_PATH, BUCKET);
    app.resolve(restore, vec![row("myfile.txt", MY_FILES_PATH)]);
    assert!(app.content_text.contains("myfile.txt"), "list restored before stale failure");

    let failed_search = app.search_files("stale-failure", true);
    let newer_load = app.load_files(MY_FILES_PATH, BUCKET);
    app.resolve(newer_load, vec![row("fresh-after-failure.txt", MY_FILES_PATH)]);
    app.reject(failed_search, "HTTP 503: Drive unavailable");
    assert!(app.content_text.contains("fresh-after-failure.txt"), "stale failure leaves newer listing");
    assert!(!app.content_text.contains("Search unavailable"), "stale failure does not paint error");
    assert!(!app.content_text.contains("Drive unavailable"), "stale failure does not paint error text");
    assert_eq!(app.notifications.len(), 1, "stale failure announces nothing");

    let empty_search = app.search_files("stale-empty", true);
    let empty_load = app.load_files(MY_FILES_PATH, BUCKET);
    app.resolve(empty_load, vec![row("fresh-after-empty.txt", MY_FILES_PATH)]);
    app.resolve(empty_search, Vec::new());
    assert!(app.content_text.contains("fresh-after-empty.txt"), "stale empty search leaves newer listing");
    assert!(!app.content_text.contains("No matches for"), "stale empty search paints no empty state");
    assert_eq!(app.notifications.len(), 1, "stale empty search announces nothing");
}

#[test]
fn navigation_clears_parent_folder_selection_before_child_listing() {
    let mut app = DriveApp::boot();
    app.switch_to_my_files();
    let my_files_request = app
        .request_log
        .last()
        .map(|meta| meta.id)
        .or_assert("my files request");
    app.resolve(my_files_request, vec![row("myfile.txt", MY_FILES_PATH)]);

    let parent_path = MY_FILES_PATH;
    let child_path = format!("{parent_path}/qa-folder");
    let parent_load = app.load_files(parent_path, BUCKET);
    app.resolve(
        parent_load,
        vec![DriveRow {
            name: "qa-folder".to_string(),
            path: format!("{parent_path}/qa-folder"),
            is_dir: true,
        }],
    );
    app.toggle_selection(&child_path);
    assert_eq!(app.selected_count_text, "1", "parent folder selected");

    let child_load = app.load_files(&child_path, BUCKET);
    assert_eq!(app.selected_count_text, "0", "navigation clears parent selection count");
    assert_eq!(app.selection_bar_display, "none", "navigation hides parent actions");
    app.resolve(child_load, Vec::new());
    assert!(app.selected.is_empty(), "child listing has no stale selected path");
}
