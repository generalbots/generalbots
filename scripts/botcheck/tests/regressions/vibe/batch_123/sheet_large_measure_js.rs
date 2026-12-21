use super::support::{
    count_matches, count_regex, line_count, read, regex_is_match, require_text, sheet_js_files,
};

const PANELS: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/22_panels.js";
const GEOMETRY: &str = "botui/ui/suite/sheet/js/constants/02_grid_geometry.js";
const BOOT: &str = "botui/ui/suite/sheet/sheet-inline/02_boot.js";

const ABORT_ETAG: &str = r"(?i)\bETag\b|If-None-Match|AbortController|\.abort\(";
const PROGRESS: &str = r"(?i)progress";
const I18N_WRAPPER: &str = r"\bwindow\.gbT\([A-Za-z_$][\w$]*\s*,";

fn count_whole_load(text: &str) -> usize {
    let all = count_matches(text, "/api/sheet/load");
    let drive = count_matches(text, "/api/sheet/load-from-drive");
    all.saturating_sub(drive)
}

fn files_matching(files: &[String], pattern: &str) -> Vec<String> {
    files
        .iter()
        .filter(|rel| regex_is_match(&read(rel.as_str()), pattern, rel.as_str()))
        .cloned()
        .collect()
}

fn total_regex(files: &[String], pattern: &str) -> usize {
    files
        .iter()
        .map(|rel| count_regex(&read(rel.as_str()), pattern, rel.as_str()))
        .sum()
}

#[test]
fn sheet_large_baseline_observes_shipped_sheet_js_module_count() {
    let files = sheet_js_files();
    assert_eq!(files.len(), 155, "sheet JS module count");
    assert!(
        files.iter().all(|rel| !rel.contains("/tests/")),
        "tests/ leaked into the scan set"
    );
}

#[test]
fn sheet_large_baseline_observes_sheet_js_tree_line_count() {
    let files = sheet_js_files();
    let lines: usize = files
        .iter()
        .map(|rel| line_count(&read(rel)))
        .sum();
    assert_eq!(lines, 40569, "shipped sheet JS line count");
}

#[test]
fn sheet_large_baseline_observes_loaded_sheet_references() {
    let files = sheet_js_files();
    let occurrences = files
        .iter()
        .map(|rel| count_matches(&read(rel), "__LOADED_SHEET"))
        .sum::<usize>();
    assert_eq!(occurrences, 150, "__LOADED_SHEET occurrences");
    let matching = files
        .iter()
        .filter(|rel| read(rel).contains("__LOADED_SHEET"))
        .count();
    assert_eq!(matching, 50, "modules retaining the global");
}

#[test]
fn sheet_large_baseline_observes_whole_workbook_load_call_sites() {
    let files = sheet_js_files();
    let occurrences: usize = files
        .iter()
        .map(|rel| count_whole_load(&read(rel)))
        .sum();
    assert_eq!(occurrences, 8, "whole-workbook load call sites");
    let matching = files
        .iter()
        .filter(|rel| count_whole_load(&read(rel)) > 0)
        .count();
    assert_eq!(matching, 7, "modules calling whole-workbook load");
}

#[test]
fn sheet_large_baseline_observes_load_from_drive_call_sites() {
    let files = sheet_js_files();
    let occurrences = files
        .iter()
        .map(|rel| count_matches(&read(rel), "/api/sheet/load-from-drive"))
        .sum::<usize>();
    assert_eq!(occurrences, 3, "load-from-drive call sites");
    let matching = files_matching(&files, "/api/sheet/load-from-drive");
    assert_eq!(matching.len(), 3, "modules using load-from-drive");
}

#[test]
fn sheet_large_baseline_observes_range_client_and_get_range_caller() {
    let files = sheet_js_files();
    let range_files = files_matching(&files, "/api/sheet/range");
    let caller_files = files_matching(&files, r"\.getRange\(");
    assert_eq!(range_files.len(), 2, "range endpoint client modules");
    assert_eq!(caller_files.len(), 2, "getRange caller modules");
    assert!(
        range_files[0].contains("05_sheet_api.js"),
        "range client moved: {}",
        range_files[0]
    );
    assert!(
        range_files.iter().any(|rel| rel.contains("46_window_cache.js")),
        "window cache range reference should be observed"
    );
    assert!(
        caller_files[0].contains("02_grid_geometry.js"),
        "range caller moved: {}",
        caller_files[0]
    );
    assert!(
        caller_files.iter().any(|rel| rel.contains("37b_charting_refresh.js")),
        "chart refresh range caller should be observed"
    );
    require_text(
        &read("botui/ui/suite/sheet/js/constants/05_sheet_api.js"),
        "fetch(\"/api/sheet/range\"",
        "single range fetch client remains in 05_sheet_api.js",
    );
}

#[test]
fn sheet_large_grid_viewport_windowing_is_shipped() {
    let geometry = read(GEOMETRY);
    for needle in [
        "VirtualGrid.visibleRowRange = function ()",
        "VirtualGrid.visibleColRange = function ()",
        "VirtualGrid.requestRange = function (afterApply, options)",
        "D.SheetAPI.getRange(range.start, cols.start, range.end - 1, cols.end - 1",
        "if (this.lastSuccessRange === rangeKey) { this.lastRenderedRange = rangeKey; return; }",
    ] {
        require_text(&geometry, needle, "grid geometry windowing contract");
    }
    assert!(
        count_regex(&geometry, "OVERSCAN", "geometry overscan") >= 1,
        "overscan constant missing"
    );
}

#[test]
fn sheet_large_boot_retains_the_whole_workbook_in_per_window_and_global_state() {
    let boot = read(BOOT);
    for needle in [
        "fetch('/api/sheet/load?id=' + encodeURIComponent(sheetRef)",
        "setState({ loadedSheet: sheet, sheetId: sheet.id, loadError: null, openState: 'loaded' });",
        "window.__LOADED_SHEET = obj.loadedSheet;",
        "fetch('/api/sheet/load-from-drive'",
    ] {
        require_text(&boot, needle, "boot load contract");
    }
}

#[test]
fn sheet_large_panel_refresh_redownloads_the_workbook_for_fragment_body() {
    let panels = read(PANELS);
    for needle in [
        "fetch(\"/api/sheet/load?id=\" + encodeURIComponent(id)",
        "window.__LOADED_SHEET = sheet;",
        "fetch(\"/suite/sheet/fragments/\" + name",
        "body: JSON.stringify(sheet)",
        "return refreshPanel(\"charts\")",
    ] {
        require_text(&panels, needle, "panel refresh contract");
    }
}

#[test]
fn sheet_large_observes_etag_conditional_request_and_abort_knobs() {
    let files = sheet_js_files();
    let occurrences = total_regex(&files, ABORT_ETAG);
    assert_eq!(
        occurrences, 26,
        "etag/if-none-match/abort occurrences (baseline drifted from zero)"
    );
    let matching = files_matching(&files, ABORT_ETAG);
    assert_eq!(matching.len(), 3, "modules using ETag/abort knobs");
}

#[test]
fn sheet_large_observes_progress_signals() {
    let files = sheet_js_files();
    let occurrences = total_regex(&files, PROGRESS);
    assert_eq!(
        occurrences, 37,
        "progress occurrences (baseline drifted from zero)"
    );
    let matching = files_matching(&files, PROGRESS);
    assert_eq!(matching.len(), 4, "modules with progress signals");
}

#[test]
fn sheet_large_observes_gbt_wrapper_modules_and_panel_label_helper() {
    let files = sheet_js_files();
    let matching = files_matching(&files, I18N_WRAPPER);
    assert_eq!(matching.len(), 37, "gbT wrapper modules (baseline drifted from 12)");
    assert_eq!(total_regex(&files, I18N_WRAPPER), 39, "gbT wrapper call sites");
    require_text(
        &read(PANELS),
        "function label(",
        "panel localisation helper missing",
    );
}
