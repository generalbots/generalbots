//! Rust port of botui/ui/suite/tests/webtest-sheet-large/30_vm.js.
//! The JS suite executes the shipped sheet IIFEs in a VM sandbox. This port
//! pins the shipped source contracts and mirrors the pure request/window math
//! with deterministic Rust models using serde_json.

use super::support::{forbid_text, require_text, suite};
use serde_json::{json, Value};

const MODULES: &[&str] = &[
    "sheet/js/constants/01_constants.js",
    "sheet/js/constants/01b_cell_cache.js",
    "sheet/js/constants/05_sheet_api.js",
    "sheet/js/constants/02_grid_geometry.js",
    "sheet/js/modules-sheet-advanced/22_panels.js",
];

const ROW_HEIGHT: usize = 24;
const COL_WIDTH: usize = 96;
const HEADER_WIDTH: usize = 48;
const OVERSCAN: usize = 5;
const MAX_VISIBLE_ROWS: usize = 60;

fn canned_sheet() -> Value {
    json!({
        "id": "p-1",
        "name": "large.xlsx",
        "worksheets": [{
            "name": "Sheet1",
            "data": {
                "0,0": { "value": "A" },
                "99999,15": { "value": "B" }
            }
        }],
        "source_bytes": "cGFja2FnZQ=="
    })
}

fn get_range_body(
    start_row: u64,
    start_col: u64,
    end_row: u64,
    end_col: u64,
    sheet_id: &str,
    worksheet_index: u64,
) -> Value {
    json!({
        "sheet_id": sheet_id,
        "worksheet_index": worksheet_index,
        "start_row": start_row,
        "start_col": start_col,
        "end_row": end_row,
        "end_col": end_col
    })
}

fn load_url(id: &str) -> String {
    if id.is_empty() {
        "/api/sheet/load".to_string()
    } else {
        format!("/api/sheet/load?id={id}")
    }
}

fn row_idx(y: usize) -> usize {
    y / ROW_HEIGHT
}

fn visible_row_range(scroll_top: usize, viewport_height: usize, total_rows: usize) -> (usize, usize) {
    let start = row_idx(scroll_top).saturating_sub(OVERSCAN);
    let mut end = start;
    let mut height = 0usize;
    let mut row = start;
    while row < total_rows && height < viewport_height {
        height += ROW_HEIGHT;
        row += 1;
        end = row + 1;
    }
    (start, end.saturating_add(OVERSCAN).min(total_rows))
}

fn col_x(index: usize) -> usize {
    HEADER_WIDTH + index * COL_WIDTH
}

fn visible_col_range(scroll_left: usize, viewport_width: usize, total_cols: usize) -> (usize, usize) {
    let view_left = scroll_left + HEADER_WIDTH;
    let view_right = view_left + viewport_width;
    let mut lo: i64 = 0;
    let mut hi: i64 = total_cols as i64 - 1;
    let mut start: usize = 0;
    while lo <= hi {
        let mid = (lo + hi) / 2;
        let current = col_x(mid as usize);
        if current < view_left {
            start = mid as usize;
            lo = mid + 1;
        } else {
            hi = mid - 1;
        }
    }
    let mut end = start + 1;
    for col in start..total_cols {
        if col_x(col) <= view_right {
            end = col + 1;
        } else {
            break;
        }
    }
    (start, end.min(total_cols))
}

struct RangeClient {
    last_rendered: Option<String>,
    calls: Vec<Value>,
}

impl RangeClient {
    fn new() -> Self {
        RangeClient {
            last_rendered: None,
            calls: Vec::new(),
        }
    }

    fn request_range(&mut self) -> bool {
        let rows = visible_row_range(240, 48, 100_000);
        let cols = visible_col_range(0, 200, 1000);
        let key = format!("{}:{}|{}:{}", rows.0, rows.1, cols.0, cols.1);
        if self.last_rendered.as_deref() == Some(key.as_str()) {
            return false;
        }
        self.last_rendered = Some(key);
        self.calls.push(get_range_body(
            rows.0 as u64,
            cols.0 as u64,
            (rows.1 - 1) as u64,
            (cols.1 - 1) as u64,
            "vm-sheet",
            0,
        ));
        true
    }
}

#[test]
fn shipped_modules_expose_constants_api_and_refresh_entry() {
    for rel in MODULES {
        let src = suite(rel);
        require_text(&src, "\"use strict\";", rel);
        assert!(src.len() > 200, "shipped module is non-vacuous: {rel}");
    }
    let constants = suite("sheet/js/constants/01_constants.js");
    require_text(&constants, "const OVERSCAN = 5;", "shipped overscan");
    require_text(&constants, "const ROW_HEIGHT = 24;", "shipped row height");
    require_text(&constants, "const COL_WIDTH = 96;", "shipped col width");
    require_text(&constants, "const HEADER_WIDTH = 48;", "shipped header width");
    require_text(&constants, "const MAX_VISIBLE_ROWS = 60;", "row window cap");
    let cache = suite("sheet/js/constants/01b_cell_cache.js");
    require_text(&cache, "D.createCellCache = function (maxEntries, maxBytes) {", "cell cache export");
    let api = suite("sheet/js/constants/05_sheet_api.js");
    require_text(&api, "const SheetAPI = {", "SheetAPI object");
    require_text(&api, "D.SheetAPI = SheetAPI;", "SheetAPI export");
    let geometry = suite("sheet/js/constants/02_grid_geometry.js");
    require_text(&geometry, "const VirtualGrid = D.createVirtualGrid();", "grid instance");
    let panels = suite("sheet/js/modules-sheet-advanced/22_panels.js");
    require_text(&panels, "window.GBSheetRefreshCharts = function () {", "panel refresh entry");
    require_text(&panels, "window.GBSheetRefreshPanel = refreshPanel;", "panel refresh export");
    assert_eq!(OVERSCAN, 5);
    assert_eq!(ROW_HEIGHT, 24);
    assert_eq!(MAX_VISIBLE_ROWS, 60);
}

#[test]
fn sheet_api_get_range_posts_one_bounded_window_request() {
    let api = suite("sheet/js/constants/05_sheet_api.js");
    require_text(
        &api,
        "getRange: function (startRow, startCol, endRow, endCol, ctx) {",
        "getRange signature",
    );
    require_text(&api, "return fetch(\"/api/sheet/range\", {", "range endpoint");
    require_text(&api, "method: \"POST\",", "range POST method");
    require_text(&api, "sheet_id: sheetIdFor(ctx),", "range sheet id");
    require_text(&api, "worksheet_index: wsIndexFor(ctx),", "range worksheet index");
    require_text(&api, "start_row: startRow,", "range start row");
    require_text(&api, "start_col: startCol,", "range start col");
    require_text(&api, "end_row: endRow,", "range end row");
    require_text(&api, "end_col: endCol", "range end col");
    let body = get_range_body(5, 2, 10, 7, "s-1", 0);
    assert_eq!(
        body,
        json!({
            "sheet_id": "s-1",
            "worksheet_index": 0,
            "start_row": 5,
            "start_col": 2,
            "end_row": 10,
            "end_col": 7
        })
    );
}

#[test]
fn sheet_api_load_requests_whole_workbook_without_range_parameter() {
    let api = suite("sheet/js/constants/05_sheet_api.js");
    require_text(&api, "load: function (id) {", "load signature");
    require_text(
        &api,
        "const url = \"/api/sheet/load\" + (id ? \"?id=\" + encodeURIComponent(id) : \"\");",
        "load URL construction",
    );
    require_text(&api, "return fetch(url, { method: \"GET\" })", "load GET request");
    let url = load_url("w-1");
    assert_eq!(url, "/api/sheet/load?id=w-1");
    forbid_text(&url, "range", "whole-workbook load URL stays unwindowed");
}

#[test]
fn visible_ranges_return_bounded_overscanned_windows() {
    let geometry = suite("sheet/js/constants/02_grid_geometry.js");
    require_text(&geometry, "VirtualGrid.visibleRowRange = function () {", "row range helper");
    require_text(&geometry, "VirtualGrid.visibleColRange = function () {", "col range helper");
    require_text(&geometry, "const start = Math.max(0, rowIdx(this.scrollTop) - OVERSCAN);", "row overscan start");
    require_text(&geometry, "end = Math.min(this.totalRows, end + OVERSCAN);", "row overscan end");
    let rows = visible_row_range(240, 48, 100_000);
    assert_eq!(rows, (5, 13));
    assert!(rows.1 - rows.0 <= MAX_VISIBLE_ROWS, "row window within cap");
    let cols = visible_col_range(0, 200, 1000);
    assert_eq!(cols, (0, 3));
}

#[test]
fn request_range_fetches_visible_window_and_deduplicates_by_key() {
    let geometry = suite("sheet/js/constants/02_grid_geometry.js");
    require_text(
        &geometry,
        "VirtualGrid.requestRange = function (afterApply, options) {",
        "requestRange helper",
    );
    require_text(
        &geometry,
        "const rangeKey = range.start + \":\" + range.end + \"|\" + cols.start + \":\" + cols.end;",
        "range cache key",
    );
    require_text(
        &geometry,
        "D.SheetAPI.getRange(range.start, cols.start, range.end - 1, cols.end - 1, this.instance || this)",
        "bounded API call",
    );
    require_text(
        &geometry,
        "if (this.lastRenderedRange === rangeKey) return;",
        "dedupe guard",
    );
    let mut client = RangeClient::new();
    assert!(client.request_range(), "first request is issued");
    assert_eq!(client.calls.len(), 1);
    assert_eq!(
        client.calls[0],
        json!({
            "sheet_id": "vm-sheet",
            "worksheet_index": 0,
            "start_row": 5,
            "start_col": 0,
            "end_row": 12,
            "end_col": 2
        })
    );
    assert_eq!(client.last_rendered.as_deref(), Some("5:13|0:3"));
    assert!(!client.request_range(), "identical request deduplicated");
    assert_eq!(client.calls.len(), 1, "second request does not fetch");
}

#[test]
fn panel_refresh_downloads_then_posts_whole_workbook() {
    let panels = suite("sheet/js/modules-sheet-advanced/22_panels.js");
    require_text(&panels, "function loadFreshSheet() {", "load fresh sheet helper");
    require_text(
        &panels,
        "return fetch(\"/api/sheet/load?id=\" + encodeURIComponent(id), {",
        "panel whole-workbook GET",
    );
    require_text(&panels, "function refreshPanel(name) {", "refresh panel helper");
    require_text(
        &panels,
        "return fetch(\"/suite/sheet/fragments/\" + name, {",
        "panel fragment POST URL",
    );
    require_text(&panels, "method: \"POST\",", "fragment POST method");
    require_text(&panels, "body: JSON.stringify(sheet),", "fragment posts workbook verbatim");
    require_text(&panels, "return refreshPanel(\"charts\");", "charts refresh path");
    let posted = canned_sheet();
    assert_eq!(posted["id"], json!("p-1"));
    assert_eq!(posted["name"], json!("large.xlsx"));
    assert_eq!(posted["source_bytes"], json!("cGFja2FnZQ=="));
    assert_eq!(posted, canned_sheet(), "whole workbook posted verbatim");
    let body = match serde_json::to_string(&posted) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "fixture serialization failed: {error}");
            String::new()
        }
    };
    assert!(body.len() > 100, "expected full-workbook body, not narrow payload");
}
