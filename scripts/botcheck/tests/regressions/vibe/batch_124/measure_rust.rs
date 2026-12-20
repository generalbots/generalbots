//! Rust port of botui/ui/suite/tests/webtest-sheet-large/11_measure_rust.js.
//! Static source contracts for the large .xlsx import/recalc/load path.

use super::support::{
    contains_all, contains_none, count_matches, count_regex, exists, files_matching,
    forbid_text, read, rust_files, require_text, slice_after,
};

const IMPORT: &str = "botserver/crates/botsheet/src/storage/import/mod.rs";
const XLSX_PARSE: &str = "botserver/crates/botsheet/src/storage/import/xlsx.rs";
const SOURCE: &str = "botserver/crates/botsheet/src/storage/xlsx_source.rs";
const RECALC: &str = "botserver/crates/botsheet-core/src/recalc.rs";
const CRUD: &str = "botserver/crates/botsheet/src/handlers/crud.rs";
const RANGE_HANDLER: &str = "botserver/crates/botsheet/src/handlers/cell_structure.rs";
const ROUTES: &str = "botserver/crates/botsheet/src/routes.rs";
const LOAD_QUERY: &str = "botserver/crates/botsheet-core/src/types/requests/document.rs";
const RANGE_TYPE: &str = "botserver/crates/botsheet-core/src/types/requests_feature.rs";
const POLICY: &str = "botserver/crates/botsecurity-core/src/upload_policy.rs";
const TRANSPORT: &str = "botserver/crates/botsecurity-core/src/upload_transport.rs";
const LAYERS: &str = "botserver/src/main_module/server/server_layers.rs";
const CARGO: &str = "botserver/Cargo.toml";

#[test]
fn sheet_large_rust_scan_excludes_tests_and_tracks_growth() {
    let files = rust_files();
    // The original baseline observed 165 files; the tree has since grown.
    assert!(files.len() >= 165, "expected at least the 165 audited Rust files");
    assert!(files.iter().all(|rel| rel.ends_with(".rs")), "only .rs sources scanned");
    assert!(
        files.iter().all(|rel| !rel.contains("/tests/")),
        "tests/ directories excluded from scan"
    );
}

#[test]
fn import_lives_in_storage_import_module_directory() {
    assert!(exists(IMPORT), "storage/import/mod.rs missing");
    assert!(exists(XLSX_PARSE), "storage/import/xlsx.rs missing");
    assert!(
        !exists("botserver/crates/botsheet/src/storage/import.rs"),
        "stale flat import.rs must not exist"
    );
}

#[test]
fn whole_file_buffer_is_parsed_by_one_umya_read_reader_call() {
    let import = read(IMPORT);
    let parse = read(XLSX_PARSE);
    contains_all(
        &import,
        &[
            "pub fn import_spreadsheet_bytes(",
            "bytes: &[u8]",
            "parse_xlsx_to_worksheets(bytes, \"xlsx\")?",
        ],
        "import entry",
    );
    contains_all(
        &parse,
        &[
            "pub fn parse_xlsx_to_worksheets(",
            "bytes: &[u8]",
            "umya_spreadsheet::reader::xlsx::read_reader(std::io::Cursor::new(package), true)",
        ],
        "xlsx parse",
    );
    assert_eq!(count_regex(&parse, r"read_reader\("), 1, "single full reader call");
}

#[test]
fn xlsx_import_has_streaming_prepass_before_full_reader() {
    // Drift: the original audit recorded no streaming reader. The current
    // source adds a bounded streaming row pre-scan (#2530) before read_reader.
    let import = read(IMPORT);
    let parse = read(XLSX_PARSE);
    require_text(&import, "streaming pre-scan in `xlsx.rs`", "import documents pre-scan");
    let book = read("botserver/crates/botsheet/src/storage/xlsx_first_window_book.rs");
    contains_all(
        &parse,
        &[
            "check_full_grid(bytes, budget.max_rows)?;",
            "parse_xlsx_to_worksheets_after_preflight",
        ],
        "streaming row prepass",
    );
    contains_all(
        &book,
        &[
            "pub(super) fn exceeds_row_or_cell_cap(bytes: &[u8], max_rows: u64) -> Result<bool, String>",
            "MarkerCounter::new(b\"row\")",
            "MarkerCounter::new(b\"c\")",
        ],
        "streaming row and cell prepass",
    );
    assert_eq!(count_regex(&parse, r"read_reader\("), 1, "full reader still once");
}

#[test]
fn full_recalculation_runs_on_import_with_twelve_pass_cap() {
    let import = read(IMPORT);
    let parse = read(XLSX_PARSE);
    let recalc = read(RECALC);
    contains_all(
        &import,
        &[
            "botsheet_core::recalc::recalculate_if_needed(&mut worksheets)",
            "botsheet_core::chart_data::refresh_chart_data(&mut worksheets)",
        ],
        "import recalculation",
    );
    contains_all(
        &recalc,
        &[
            "pub const MAX_PASSES: usize = 12;",
            "if needs_recalculation(worksheets)",
            "pub fn recalculate_workbook(worksheets: &mut [Worksheet]) -> usize",
            "let snapshot: Vec<Worksheet> = worksheets.to_vec();",
        ],
        "recalc module",
    );
    assert_eq!(
        count_matches(&import, "recalculate_if_needed(")
            + count_matches(&parse, "recalculate_if_needed("),
        2,
        "recalculate call sites on xlsx import path"
    );
}

#[test]
fn source_package_copy_is_retained_in_the_in_memory_model() {
    let import = read(IMPORT);
    let source = read(SOURCE);
    contains_all(
        &import,
        &[
            "source_bytes: if super::xlsx_source::retains_snapshot(detected) {",
            "Some(bytes.to_vec())",
        ],
        "source snapshot retention",
    );
    contains_all(
        &source,
        &[
            "pub fn retains_snapshot(detected_format: &str) -> bool",
            "matches!(detected_format, \"xlsx\" | \"xlsm\" | \"xls\" | \"xlsb\" | \"ods\")",
            "pub fn plan_for(sheet: &Spreadsheet) -> XlsxPlan",
            "source_bytes.as_deref()",
        ],
        "xlsx source helper",
    );
}

#[test]
fn sheet_load_clones_full_spreadsheet_and_etag_is_window_scoped() {
    let crud = read(CRUD);
    let load_query = read(LOAD_QUERY);
    let routes = read(ROUTES);
    contains_all(
        &crud,
        &[
            "pub async fn handle_load_sheet(",
            "let mut sheet = session.sheet.read().await.clone();",
            "Ok(Json(sheet))",
        ],
        "load handler",
    );
    contains_all(
        &load_query,
        &["pub struct LoadQuery {", "pub id: Option<String>,"],
        "load query",
    );
    require_text(
        &routes,
        ".route(\"/api/sheet/load\", get(handle_load_sheet))",
        "load route",
    );
    forbid_text(&load_query, "range", "LoadQuery has no range field");
    forbid_text(&load_query, "etag", "LoadQuery has no etag field");
    let etag_files = files_matching(&rust_files(), r"(?i)etag|if-none-match");
    assert_eq!(
        etag_files,
        vec!["botserver/crates/botsheet/src/handlers/window.rs".to_string()],
        "ETag/If-None-Match is scoped to the windowed endpoint"
    );
}

#[test]
fn windowed_range_response_is_narrow_cells_and_dimensions() {
    let handler = read(RANGE_HANDLER);
    let range_type = read(RANGE_TYPE);
    let routes = read(ROUTES);
    contains_all(
        &handler,
        &[
            "pub async fn handle_get_range(",
            "for row in range.start_row..=range.end_row {",
            "for col in range.start_col..=range.end_col {",
            "Ok(Json(RangeResponse {",
        ],
        "range handler",
    );
    contains_all(
        &range_type,
        &[
            "pub struct RangeResponse {",
            "pub cells: std::collections::HashMap<String, super::core::CellData>,",
            "pub total_rows: u32,",
            "pub total_cols: u32,",
            "pub range_start: String,",
            "pub range_end: String,",
        ],
        "range response type",
    );
    require_text(
        &routes,
        ".route(\"/api/sheet/range\", post(handle_get_range))",
        "range route",
    );
}

#[test]
fn spreadsheet_import_cap_is_twenty_five_megabytes() {
    let policy = read(POLICY);
    let transport = read(TRANSPORT);
    contains_all(
        &policy,
        &[
            "static SHEET_IMPORT_LIMITS: UploadLimits = UploadLimits {",
            "max_bytes: 25 * 1024 * 1024,",
            "extensions: &[\"xlsx\", \"xls\", \"ods\", \"csv\", \"tsv\", \"txt\"]",
            "UploadClass::SpreadsheetImport => &SHEET_IMPORT_LIMITS,",
        ],
        "sheet import policy",
    );
    contains_all(
        &transport,
        &[
            "pub fn body_limit(class: UploadClass) -> DefaultBodyLimit {",
            "DefaultBodyLimit::max(max_bytes(class))",
        ],
        "body limit transport",
    );
}

#[test]
fn save_route_carries_the_same_twenty_five_megabyte_limit() {
    let routes = read(ROUTES);
    assert_eq!(
        count_matches(&routes, "\"/api/sheet/save\""),
        1,
        "single save route registration"
    );
    let block = slice_after(&routes, "\"/api/sheet/save\"", 300, "save route");
    require_text(block, "body_limit(", "save route explicit body limit");
    require_text(
        block,
        "UploadClass::SpreadsheetImport",
        "save route spreadsheet upload class",
    );
}

#[test]
fn no_http_compression_layer_or_feature_is_registered() {
    let layers = read(LAYERS);
    let cargo = read(CARGO);
    forbid_text(&layers, "CompressionLayer", "server layers");
    forbid_text(&cargo, "compression", "botserver Cargo.toml");
    require_text(
        &cargo,
        "tower-http = { workspace = true, features = [\"cors\", \"fs\", \"trace\"] }",
        "tower-http features",
    );
    let compression = files_matching(&rust_files(), r"CompressionLayer");
    assert!(compression.is_empty(), "no botsheet crate registers CompressionLayer");
    contains_none(&layers, &["CompressionLayer"], "compression layer absent");
}
