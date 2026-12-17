//! Rust port of botui/ui/suite/tests/webtest-sheet-large/20_criteria.js.
//! Current-tree static criteria with drift notes where the original GAP
//! observations have since shipped (streaming pre-scan, ETag window cache,
//! progress and abort controls).

use super::support::{
    contains_all, count_in_files, count_matches, exists, files_matching, forbid_match, forbid_text,
    read, require_text, sheet_js_files, slice_after,
};

const IMPORT: &str = "botserver/crates/botsheet/src/storage/import/mod.rs";
const XLSX_PARSE: &str = "botserver/crates/botsheet/src/storage/import/xlsx.rs";
const SOURCE: &str = "botserver/crates/botsheet/src/storage/xlsx_source.rs";
const RECALC: &str = "botserver/crates/botsheet-core/src/recalc.rs";
const CRUD: &str = "botserver/crates/botsheet/src/handlers/crud.rs";
const ROUTES: &str = "botserver/crates/botsheet/src/routes.rs";
const CELL_OPS: &str = "botserver/crates/botsheet/src/handlers/cell_ops.rs";
const PANELS: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/22_panels.js";
const BOOT: &str = "botui/ui/suite/sheet/sheet-inline/02_boot.js";
const LOAD_QUERY: &str = "botserver/crates/botsheet-core/src/types/requests/document.rs";
const WINDOW_RS: &str = "botserver/crates/botsheet/src/handlers/window.rs";
const WINDOW_JS: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/46_window_cache.js";
const INCREMENTAL: &str =
    "botserver/crates/botsheet-core/src/dependency_graph/incremental.rs";

#[test]
fn baseline_table_and_large_fixture_set_are_not_repo_artifacts() {
    assert!(
        !exists("botui/ui/suite/tests/webtest-sheet-large/baseline.json"),
        "harness must not own a baseline file"
    );
    assert!(
        !exists("botserver/crates/botsheet/bench/sheet-large"),
        "no shipped 5/10/25 MB fixture set"
    );
}

#[test]
fn streaming_prepass_progress_and_abort_controls_are_present() {
    // Drift: the original R2 test pinned the absence of streaming/progress and
    // abort. The current tree ships the bounded pre-scan and UI cancel knobs.
    let import = read(IMPORT);
    let parse = read(XLSX_PARSE);
    require_text(&import, "streaming pre-scan in `xlsx.rs`", "import pre-scan note");
    assert!(
        count_in_files(&[XLSX_PARSE.to_string()], r"stream|chunk|rows\(\)|Iterator") > 0,
        "xlsx parse has bounded streaming scan helpers"
    );
    assert!(
        count_in_files(&sheet_js_files(), "(?i)progress") > 0,
        "sheet JS exposes progress state"
    );
    let pivot = read("botui/ui/suite/sheet/js/modules-sheet-advanced/22c_pivot_dialog.js");
    require_text(&pivot, "pivot-progress", "pivot progress element");
    require_text(&pivot, "aria-valuenow", "pivot progress value");
    let export = read("botui/ui/suite/sheet/js/modules-sheet-advanced/54b_reporting_export.js");
    require_text(&export, "sheet-rpt-export-progress", "export progress key");
    require_text(
        &read("botui/ui/suite/sheet/sheet-inline/01_sidebar_panel.js"),
        "new AbortController()",
        "sidebar abort controller",
    );
    require_text(&parse, "count_rows_streaming", "streaming row counter");
}

#[test]
fn source_package_copy_is_still_retained_for_normal_editing() {
    let import = read(IMPORT);
    let source = read(SOURCE);
    contains_all(&import, &["Some(bytes.to_vec())"], "import snapshots source");
    contains_all(
        &source,
        &["pub fn plan_for(sheet: &Spreadsheet) -> XlsxPlan"],
        "xlsx source planner",
    );
    forbid_text(&source, "lazy", "source helper has no lazy loader");
}

#[test]
fn full_recalculation_runs_before_import_response() {
    let import = read(IMPORT);
    let parse = read(XLSX_PARSE);
    let recalc = read(RECALC);
    contains_all(
        &import,
        &["botsheet_core::recalc::recalculate_if_needed(&mut worksheets)"],
        "import recalculation",
    );
    contains_all(
        &parse,
        &["botsheet_core::recalc::recalculate_if_needed(&mut worksheets)"],
        "xlsx parse recalculation",
    );
    require_text(&recalc, "pub const MAX_PASSES: usize = 12;", "recalc pass cap");
    forbid_text(&import, "spawn", "recalc stays on request path");
}

#[test]
fn viewport_windowing_ships_but_boot_still_loads_whole_workbook() {
    let load_query = read(LOAD_QUERY);
    let boot = read(BOOT);
    let routes = read(ROUTES);
    contains_all(
        &load_query,
        &["pub struct LoadQuery {", "pub id: Option<String>,"],
        "load query shape",
    );
    contains_all(
        &boot,
        &["fetch('/api/sheet/load?id=' + encodeURIComponent(sheetRef)"],
        "boot loads whole workbook",
    );
    require_text(
        &routes,
        ".route(\"/api/sheet/range\", post(handle_get_range))",
        "range route",
    );
}

#[test]
fn conditional_window_requests_are_scoped_to_window_endpoint() {
    // Drift: the original R5 test asserted no ETag/If-None-Match anywhere.
    // Current tree adds them only to the window cache and window handler.
    let load_query = read(LOAD_QUERY);
    let crud = read(CRUD);
    let window = read(WINDOW_RS);
    forbid_text(&load_query, "etag", "LoadQuery has no etag");
    forbid_text(&load_query, "range", "LoadQuery has no range");
    forbid_match(&crud, r"(?i)if-none-match|\bETag\b", "whole-workbook load handler");
    contains_all(
        &window,
        &[
            "fn window_etag(updated_at_millis: i64, version: u64) -> Result<(String, HeaderValue), SheetError>",
            "headers.get(header::IF_NONE_MATCH)",
            "StatusCode::NOT_MODIFIED",
            "response.headers_mut().insert(header::ETAG, etag_value);",
        ],
        "window ETag handler",
    );
    let rust_matches = files_matching(
        &super::support::rust_files(),
        r"(?i)etag|if-none-match",
    );
    assert_eq!(rust_matches, vec![WINDOW_RS.to_string()], "Rust ETag only in window handler");
    let sheet_files = sheet_js_files();
    let js_matches = files_matching(&sheet_files, r"(?i)if-none-match|\bETag\b");
    assert_eq!(js_matches, vec![WINDOW_JS.to_string()], "sheet JS ETag only in window cache");
}

#[test]
fn side_panel_refresh_downloads_and_posts_whole_workbook() {
    let panels = read(PANELS);
    contains_all(
        &panels,
        &[
            "fetch(\"/api/sheet/load?id=\" + encodeURIComponent(id)",
            "body: JSON.stringify(sheet)",
            "fetch(\"/suite/sheet/fragments/\" + name",
        ],
        "panel refresh",
    );
    require_text(&panels, "fetch(\"/api/sheet/load?id=\"", "panel whole-workbook GET");
    forbid_text(
        &panels,
        "body: JSON.stringify({ sheet_id:",
        "panel payload is not narrowed",
    );
}

#[test]
fn save_limit_ships_and_transport_compression_stays_absent() {
    let routes = read(ROUTES);
    let block = slice_after(&routes, "\"/api/sheet/save\"", 300, "save route");
    require_text(block, "body_limit(", "save route explicit limit");
    require_text(
        block,
        "UploadClass::SpreadsheetImport",
        "save route upload class",
    );
    forbid_text(&read("botserver/Cargo.toml"), "compression", "compression feature absent");
    let compression = files_matching(&super::support::rust_files(), "CompressionLayer");
    assert!(compression.is_empty(), "no crate registers compression layer");
}

#[test]
fn full_workbook_json_remains_in_client_global_and_window_state() {
    let boot = read(BOOT);
    let panels = read(PANELS);
    contains_all(
        &boot,
        &[
            "if ('loadedSheet' in obj) window.__LOADED_SHEET = obj.loadedSheet;",
            "if (nextLoaded !== undefined) inst.loadedSheet = nextLoaded || null;",
        ],
        "boot mirrors whole workbook state",
    );
    contains_all(&panels, &["window.__LOADED_SHEET = sheet;"], "panel mirrors workbook");
}

#[test]
fn no_large_file_size_threshold_or_degraded_mode_gate() {
    let files = sheet_js_files();
    let threshold = files_matching(&files, r"25\s*\*\s*1024|26214400|sizeThreshold|previewOnly");
    assert!(threshold.is_empty(), "no large-file threshold gate: {threshold:?}");
    let degraded = files_matching(
        &files,
        r"(?i)slow[- ]device|degraded[- ]mode|read[- ]only[- ]preview",
    );
    assert!(degraded.is_empty(), "no slow-device degradation gate: {degraded:?}");
}

#[test]
fn one_cell_edits_use_cached_incremental_dependency_graph() {
    let cell_ops = read(CELL_OPS);
    let incremental = read(INCREMENTAL);
    contains_all(
        &cell_ops,
        &[
            "session.lock_workbook_graph(&sheet.worksheets)",
            "recalc_after_edit(",
            "max_recalc_cells()",
        ],
        "incremental edit recalc",
    );
    contains_all(
        &incremental,
        &["pub fn on_edit", "pub fn recalc_cascade_typed_many"],
        "dependency graph incremental API",
    );
}

#[test]
fn workbook_json_is_not_compressed_on_the_sheet_routes() {
    let routes = read(ROUTES);
    let crud = read(CRUD);
    assert_eq!(
        count_matches(&routes, "\"/api/sheet/load\""),
        1,
        "single load route path in routes"
    );
    forbid_match(&routes, r"(?i)compression|gzip|brotli", "sheet routes");
    require_text(&crud, "Json<Spreadsheet>", "load response remains JSON spreadsheet");
}
