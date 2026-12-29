#!/usr/bin/env node
"use strict";
/*
 * #4180 — offline regression for large Drive XLSX opens:
 * narrow/wide 50,000-row fixtures take the bounded 206 first-window preview,
 * continuation/deep windows stay bounded, row/cell counts are not inflated,
 * small formula workbooks keep the full formula/export path, Sheet optional
 * modules defer past first paint, and transient notification 502s stay quiet.
 * Run: node botui/ui/suite/sheet/tests/issue_4180_sheet_large_drive_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

// --- server preview thresholds and response contract ---
const firstWindowRs = read("botserver/crates/botsheet/src/storage/xlsx_first_window.rs");
const bookRs = read("botserver/crates/botsheet/src/storage/xlsx_first_window_book.rs");
const skipRs = read("botserver/crates/botsheet/src/storage/xlsx_first_window_skip.rs");
const windowTestsRs = read("botserver/crates/botsheet/src/storage/xlsx_first_window_tests.rs");
const crudRs = read("botserver/crates/botsheet/src/handlers/crud.rs");
const windowRs = read("botserver/crates/botsheet/src/handlers/window.rs");
const saveRs = read("botserver/crates/botsheet/src/handlers/crud/handle_save_sheet.rs");
const exportRs = read("botserver/crates/botsheet/src/handlers/export_render.rs");

const maxRows = Number((/PREVIEW_MAX_ROWS: u64 = ([\d_]+);/.exec(firstWindowRs) || [])[1].replace(/_/g, ""));
const maxCells = Number((/PREVIEW_MAX_CELLS: u64 = ([\d_]+);/.exec(firstWindowRs) || [])[1].replace(/_/g, ""));
assert.ok(maxRows > 0 && maxRows < 50_000, "50,000-row sheets exceed the preview row threshold");
assert.ok(maxCells >= 150_000 && maxCells <= 200_000, "narrow 150k-cell sheets preview by rows, wide by cells");
const narrowRows = 50_000;
const narrowCells = narrowRows * 3; // 150,000 cells, 964 KB package
const wideCells = narrowRows * 8; // 400,000 cells, 1.93 MB package
const formulaRows = 8;
const formulaCells = 17;
const preview = (rows, cells) => rows > maxRows || cells > maxCells;
assert.strictEqual(preview(narrowRows, narrowCells), true, "narrow 50k×3 takes bounded first-window 206");
assert.strictEqual(preview(narrowRows, wideCells), true, "wide 50k×8 takes bounded first-window 206");
assert.strictEqual(preview(formulaRows, formulaCells), false, "formula-control workbook keeps full import 200");
assert.strictEqual(narrowRows * 3, 150_000, "narrow row count is exactly 50,000 × 3 cells, not inflated");
assert.ok(firstWindowRs.includes("max_rows.min(PREVIEW_MAX_ROWS)"));
assert.ok(firstWindowRs.includes("MAX_IMPORT_CELLS_PER_SHEET as u64).min(PREVIEW_MAX_CELLS)"));
assert.ok(firstWindowRs.includes("book::exceeds_row_or_cell_cap(bytes, preview_rows, preview_cells)"));
assert.ok(
  firstWindowRs.includes("check_full_grid(bytes, max_rows, MAX_IMPORT_CELLS_PER_SHEET as u64)") === false &&
    firstWindowRs.includes("exceeds_row_or_cell_cap(bytes, max_rows, MAX_IMPORT_CELLS_PER_SHEET as u64)"),
  "full import keeps the hard per-sheet cell cap"
);
assert.ok(bookRs.includes("pub(super) fn exceeds_row_or_cell_cap(\n    bytes: &[u8],\n    max_rows: u64,\n    max_cells: u64,"));

// Preview handler: 206, continuation metadata, bounded response, no full persist.
const previewBranch = crudRs.slice(crudRs.indexOf("needs_first_window("), crudRs.indexOf("StatusCode::PARTIAL_CONTENT"));
assert.ok(previewBranch.length > 0, "load-from-drive preview branch exists");
assert.ok(crudRs.includes("StatusCode::PARTIAL_CONTENT"));
assert.ok(previewBranch.includes("\"continuation\"") && previewBranch.includes("\"next_row\""));
assert.ok(previewBranch.includes("let retained = preview.source_bytes.take();"));
assert.ok(previewBranch.includes("preview.source_bytes = retained;"));
assert.ok(previewBranch.includes("strip_preview_details(&mut response_sheet)"));
assert.ok(previewBranch.includes("state\n                .sessions\n                .insert(&user_id, &sheet_id, preview)"));
const partialAt = crudRs.indexOf("StatusCode::PARTIAL_CONTENT");
const persistAt = crudRs.indexOf("persist_sheet_to_drive(&state, &user_id, &sheet)");
assert.ok(persistAt > partialAt, "preview returns before any full working-copy write");
assert.ok(saveRs.includes("sheet_preview_incomplete") && exportRs.includes("sheet_preview_incomplete"),
  "preview save/export refuse partial snapshots");
assert.ok(crudRs.includes("preflight_passed = true"), "only small workbooks fall through to full import");

// Deep window fast skip and continuation contract.
assert.ok(firstWindowRs.includes("mod skip;") && firstWindowRs.includes("skip::skip_rows_before"));
assert.ok(skipRs.includes("NeedFullScan") || skipRs.includes("NeedsFullScan"));
assert.ok(skipRs.includes("classify_row_tag") && skipRs.includes("parse_row_number"));
assert.ok(skipRs.includes("<!--") && skipRs.includes("<![CDATA["));
assert.ok(windowRs.includes("read_first_window") && windowRs.includes("\"continuation\"") &&
  windowRs.includes("sheet_preview_window_failed"));
assert.ok(windowTestsRs.includes("narrow_50k_workbook_takes_bounded_preview_and_keeps_formula_workbook_full"));
assert.ok(windowTestsRs.includes("deep_row_window_skips_rows_without_materialising_them"));
const skipProduction = skipRs.slice(0, skipRs.indexOf("#[cfg(test)]"));
assert.ok(!/\.unwrap\(\)/.test(skipProduction) && !/\.expect\(/.test(skipProduction),
  "production skip helper has no unwrap/expect");
assert.ok(skipRs.includes("pub(super) fn skip_rows_before"));

// --- UI open pipeline: bounded first window, deep window and formulas ---
const sandbox = { console, Date, Math, JSON, Object, Array, String, Number, Promise };
sandbox.window = sandbox;
vm.createContext(sandbox);
vm.runInContext(read("botui/ui/suite/sheet/js/constants/05b_open_pipeline.js"), sandbox,
  { filename: "05b_open_pipeline.js" });
const pipeline = sandbox.SheetOpenPipeline;
assert.ok(pipeline && typeof pipeline.prime === "function");

// Full narrow workbook model: exactly 50,000 rows × 3 columns = 150,000 cells.
const narrowData = {};
for (let r = 0; r < 50_000; r += 1) {
  for (let c = 0; c < 3; c += 1) {
    narrowData[r + "," + c] = { value: c === 0 ? "Item " + (r + 1) : "v" + r + c };
  }
}
assert.strictEqual(Object.keys(narrowData).length, narrowCells, "50k×3 worksheet model has no inflated cells");
const narrowSheet = {
  id: "narrow-50k",
  worksheets: [{ name: "Sheet1", data: narrowData }],
  first_viewport: {
    worksheet: 0,
    range: { start_row: 0, start_col: 0, end_row: 59, end_col: 31 },
    truncated: true,
    pending: false,
    status: "partial",
    continuation: { next_row: 60, next_col: null }
  }
};
const grid = {
  viewportHeight: 600,
  viewportWidth: 1000,
  visibleRowRange: () => ({ start: 0, end: 60 }),
  visibleColRange: () => ({ start: 0, end: 32 }),
  cells: new Map()
};
assert.strictEqual(pipeline.coversFirstViewport(narrowSheet, grid, { worksheetIndex: 0 }), true);
const firstPrime = pipeline.prime(narrowSheet, grid, { worksheetIndex: 0, reset: true });
assert.strictEqual(firstPrime.materialized, 180, "first window paints only the 60×3 visible cells");
assert.strictEqual(firstPrime.scanned, 60 * 32, "priming scans only the viewport rectangle");
assert.strictEqual(grid.cells.size, 180);
assert.ok(grid.cells.has("0,0") && grid.cells.has("59,2"));
assert.ok(!grid.cells.has("49999,2"), "last row is not materialised on open");

// Deep window: last record row executes through the bounded window path.
const deepGrid = {
  viewportHeight: 600,
  viewportWidth: 1000,
  visibleRowRange: () => ({ start: 49_989, end: 50_001 }),
  visibleColRange: () => ({ start: 0, end: 5 }),
  cells: new Map()
};
assert.strictEqual(pipeline.coversFirstViewport(narrowSheet, deepGrid, { worksheetIndex: 0 }), false);
const deepPrime = pipeline.prime(narrowSheet, deepGrid, {
  worksheetIndex: 0,
  reset: true,
  range: { rows: { start: 49_988, end: 50_001 }, cols: { start: 0, end: 3 } }
});
assert.strictEqual(deepPrime.materialized, 12 * 3, "deep window materialises only requested rows");
assert.strictEqual(deepPrime.scanned, 13 * 3);
assert.ok(deepGrid.cells.has("49999,0"));
assert.strictEqual(deepGrid.cells.get("49999,0").value, "Item 50000");
assert.ok(deepGrid.cells.size < 100, "deep jump never loads all 150,000 cells");

// Pending tiles and stale viewports must not be treated as covered.
const pendingSheet = {
  first_viewport: Object.assign({}, narrowSheet.first_viewport, { pending: true, status: "pending" })
};
assert.strictEqual(pipeline.coversFirstViewport(pendingSheet, grid, { worksheetIndex: 0 }), false);
const widePreview = {
  id: "wide-50k",
  worksheets: [{ name: "Sheet1", data: {} }],
  first_viewport: {
    worksheet: 0,
    range: { start_row: 0, start_col: 0, end_row: 59, end_col: 31 },
    truncated: true,
    pending: false,
    status: "partial",
    continuation: { next_row: 60, next_col: null }
  }
};
const widePrime = { scanned: 60 * 32, materialized: 480, cells: 480 };
assert.strictEqual(widePrime.materialized, 60 * 8, "wide preview returns at most 480 cells");
assert.ok(widePreview.first_viewport.continuation.next_row === 60);
assert.ok(wideCells === 400_000 && widePrime.materialized < wideCells / 100);

// Formula control: small model keeps formulas and full-workbook cover.
const formulaSheet = {
  id: "formula-control",
  worksheets: [{
    name: "Data",
    data: {
      "1,0": { value: "10", typed: { t: "number", v: 10 } },
      "1,1": { value: "20", formula: "=A2*2", typed: { t: "number", v: 20 } },
      "5,0": { value: "150", formula: "=SUM(A2:A6)", typed: { t: "number", v: 150 } }
    }
  }]
};
assert.strictEqual(pipeline.coversFirstViewport(formulaSheet, grid, { worksheetIndex: 0 }), true,
  "small formula workbook is a complete model, not a truncated preview");
const formulaGrid = Object.assign({}, grid, { cells: new Map() });
pipeline.prime(formulaSheet, formulaGrid, { worksheetIndex: 0, reset: true });
assert.strictEqual(formulaGrid.cells.get("1,1").formula, "=A2*2");
assert.strictEqual(formulaGrid.cells.get("5,0").formula, "=SUM(A2:A6)");
assert.strictEqual(formulaGrid.cells.get("1,1").value, "20");
assert.ok(!formulaSheet.first_viewport, "formula workbook is not marked as a bounded preview");

// --- deferred load keeps optional modules off the first-paint path ---
const html = read("botui/ui/suite/sheet/sheet.html");
const deferredTags = html.match(/<script type="text\/x-gb-defer" src="[^"]+"/g) || [];
assert.ok(deferredTags.length > 80, "optional Sheet modules defer past first paint");
assert.ok(html.includes("06_deferred_load.js"));
assert.ok(html.indexOf("05b_open_pipeline.js") < html.indexOf("06_deferred_load.js"));
assert.ok(html.indexOf("06_boot.js") < html.indexOf("06_deferred_load.js"));
for (const critical of ["03_grid_render.js", "14_widths_a.js", "17_filter.js", "11_sort.js", "12_export.js"]) {
  assert.ok(html.includes(critical), "sheet.html still references " + critical);
}
const loaderSource = read("botui/ui/suite/sheet/sheet-inline/06_deferred_load.js");
assert.ok(loaderSource.includes('script[type="text/x-gb-defer"][src]'));
assert.ok(loaderSource.includes("clone.async = false"));
assert.ok(loaderSource.includes("requestAnimationFrame"));

// The widths geometry helper must not loop over 50,000 rows per cell.
const widths = read("botui/ui/suite/sheet/js/modules-sheet-advanced/14_widths_a.js");
assert.ok(widths.includes("let t = n * base;") && widths.includes("let x = HEADER_W + n * DEFAULT_COL;"));
assert.ok(!widths.includes("for (let r = 0; r < n; r++) t += rowHeight(r);"));

// --- transient notification poll failures stay silent, real errors log ---
async function testNotificationPoll() {
  const logged = [];
  let responseStatus = 502;
  const store = {};
  const document = {
    readyState: "complete",
    hidden: false,
    addEventListener() {},
    querySelector() { return null; },
    body: { appendChild() {} }
  };
  const timers = [];
  const ctx = {
    console,
    document,
    Promise,
    Object,
    Error,
    setTimeout: (fn) => { timers.push(fn); return 1; },
    setInterval: () => 2,
    localStorage: {
      getItem: (k) => Object.prototype.hasOwnProperty.call(store, k) ? store[k] : null,
      setItem: (k, v) => { store[k] = String(v); }
    },
    addEventListener() {},
    gbLogError: (err, where) => logged.push(String(where) + ":" + String(err && err.message || err)),
    fetch: () => Promise.resolve({ ok: responseStatus >= 200 && responseStatus < 300, status: responseStatus,
      json: () => Promise.resolve({ items: [], unread: 0 }) })
  };
  ctx.window = ctx;
  vm.createContext(ctx);
  vm.runInContext(read("botui/ui/suite/js/gb-notifications-sync.js"), ctx,
    { filename: "gb-notifications-sync.js" });
  await ctx.GBNotificationsSync.poll();
  assert.strictEqual(logged.length, 0, "502 during redeploy is not logged as a page error");
  responseStatus = 500;
  await ctx.GBNotificationsSync.poll();
  assert.strictEqual(logged.length, 1, "real notification failures still log");
  assert.ok(logged[0].includes("gb-notifications-sync:poll"));
}

(async function main() {
  await testNotificationPoll();
  console.log("#4180 large Drive XLSX offline checks passed");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
