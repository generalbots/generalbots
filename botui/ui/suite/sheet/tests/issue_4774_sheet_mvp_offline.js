#!/usr/bin/env node
"use strict";
/*
 * #4774 — offline regression for the Sheet MVP gaps:
 * deterministic localized Q3 Sales fixture, filter/sort controls on any
 * workbook, grid null-body guard, honest load states and locale parity.
 * Run: node botui/ui/suite/sheet/tests/issue_4774_sheet_mvp_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../../..");
const SHEET = path.join(ROOT, "botui/ui/suite/sheet");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const parseFtl = (rel) => {
  const map = {};
  for (const line of read(rel).split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed || trimmed.startsWith("#")) continue;
    const index = trimmed.indexOf("=");
    if (index > 0) map[trimmed.slice(0, index).trim()] = trimmed.slice(index + 1).trim();
  }
  return map;
};

// --- deterministic fixture document ---
const fixture = JSON.parse(read("botserver/crates/botsheet/fixtures/q3_sales_4774.json"));
assert.strictEqual(fixture.name, "Q3 Sales");
assert.strictEqual(fixture.worksheets.length, 2);
assert.deepStrictEqual(fixture.worksheets.map((ws) => ws.name), ["Summary", "Details"]);
const summary = fixture.worksheets[0];
const details = fixture.worksheets[1];
assert.strictEqual(summary.autofilter, "A1:F5");
assert.strictEqual(summary.tables.length, 1);
assert.strictEqual(summary.charts.length, 1);
assert.strictEqual(summary.charts[0].title, "Q3 Sales by Month");
assert.strictEqual(summary.charts[0].data_range, "C1:C4");
assert.deepStrictEqual(summary.charts[0].labels, ["Jul", "Aug", "Sep"]);
assert.strictEqual(Object.keys(summary.filters).length, 1);
assert.strictEqual(Object.keys(summary.validations).length, 3);
assert.strictEqual(summary.data["4,2"].formula, "=SUM(C2:C4)");
assert.strictEqual(summary.data["4,2"].value, "36000");
assert.strictEqual(summary.data["5,3"].formula, "=AVERAGE(D2:D4)");
assert.strictEqual(summary.data["5,3"].value, "10666.666666667");
assert.strictEqual(details.data["7,4"].formula, "=SUM(E2:E7)");
assert.strictEqual(details.data["7,4"].value, "21800");
assert.strictEqual(details.data["8,4"].formula, "=AVERAGE(E2:E7)");
assert.strictEqual(details.data["8,4"].value, "3633.333333333");
assert.strictEqual(summary.data["1,5"].value, "Won");
assert.ok(summary.validations["1,5"].allowed_values.includes("Won"));
assert.strictEqual(fixture.created_at, "2026-12-01T09:00:00Z");
assert.strictEqual(fixture.updated_at, "2026-12-01T09:00:00Z");
const fixtureText = read("botserver/crates/botsheet/fixtures/q3_sales_4774.json");
assert.ok(!/https?:\/\//i.test(fixtureText), "fixture makes no outbound references");
assert.ok(!/@[a-z0-9.-]+\.[a-z]{2,}/i.test(fixtureText), "fixture contains no email PII");

// --- Rust fixture + route + idempotency contract ---
const fixtureRs = read("botserver/crates/botsheet/src/fixture.rs");
const fixtureTests = read("botserver/crates/botsheet/src/fixture_tests.rs");
const localeRs = read("botserver/crates/botsheet/src/fixture_locale.rs");
const handlerRs = read("botserver/crates/botsheet/src/handlers/fixture.rs");
const routesRs = read("botserver/crates/botsheet/src/routes.rs");
assert.ok(fixtureRs.includes('pub const FIXTURE_NAME: &str = "Q3 Sales"'));
assert.ok(fixtureRs.includes("include_str!(\"../fixtures/q3_sales_4774.json\")"));
assert.ok(fixtureRs.includes("fixture_sheet_id") && fixtureRs.includes("Uuid::new_v5"));
assert.ok(fixtureRs.includes("drive_error_is_not_found") && fixtureRs.includes("persist_sheet_to_drive"));
assert.ok(fixtureRs.includes("pub async fn ensure_q3_sales_fixture"));
assert.ok(fixtureRs.includes("let created = if exists"));
assert.ok(localeRs.includes('"pt-BR"') && localeRs.includes('"zh-CN"') && localeRs.includes('"ja"'));
assert.ok(localeRs.includes("pub fn localize"));
assert.ok(handlerRs.includes("resolve_user_id") && handlerRs.includes("locale_code"));
assert.ok(routesRs.includes('"/api/sheet/fixture"') && routesRs.includes("handle_sheet_fixture"));
assert.ok(fixtureTests.includes("ensure_fixture_is_idempotent_and_user_scoped"));
assert.ok(fixtureTests.includes("q3_sales_fixture_localizes_copy_and_keeps_formulas"));
assert.ok(fixtureTests.includes("botsampledocs/cases/XLSX-CLOSE-01.xlsx"));
assert.ok(fs.existsSync(path.join(ROOT, "botsampledocs/cases/XLSX-CLOSE-01.xlsx")),
  "reused XLSX fixture exists");
for (const [name, source] of [
  ["fixture.rs", fixtureRs],
  ["fixture_locale.rs", localeRs],
  ["handlers/fixture.rs", handlerRs]
]) {
  assert.ok(!/\.unwrap\(\)/.test(source), name + " has no unwrap()");
  assert.ok(!/\.expect\(/.test(source), name + " has no expect()");
  assert.ok(!/\bpanic!\(/.test(source), name + " has no panic!()");
}

// --- locals: every locale carries the new keys ---
for (const locale of LOCALES) {
  const ux = parseFtl("botlib/locales/" + locale + "/sheet-ux.ftl");
  for (const key of [
    "sheet-load-failed",
    "sheet-permission-signin",
    "sheet-permission-denied",
    "sheet-not-found",
    "sheet-drive-open-failed",
    "sheet-drive-open-error"
  ]) {
    assert.ok(ux[key], locale + " sheet-ux.ftl defines " + key);
  }
  if (locale !== "en") {
    const en = parseFtl("botlib/locales/en/sheet-ux.ftl");
    for (const key of Object.keys(en)) {
      assert.ok(ux[key], locale + " mirrors " + key);
      const placeholders = (text) => (String(text).match(/\{[^}]+\}/g) || []).sort().join(",");
      assert.strictEqual(placeholders(ux[key]), placeholders(en[key]),
        locale + " preserves placeholders for " + key);
    }
  }
  const filter = parseFtl("botlib/locales/" + locale + "/sheet-filter.ftl");
  assert.ok(filter["sheet-sort-open"], locale + " defines sheet-sort-open");
  assert.ok(filter["sheet-filter-open"], locale + " defines sheet-filter-open");
}

// --- grid guard: a null host/body never throws appendChild ---
const gridCtx = {
  console,
  document: { createElement: () => ({ style: {}, setAttribute() {}, addEventListener() {} }) },
  SheetDefaults: {
    ROW_HEIGHT: 24,
    HEADER_WIDTH: 48,
    colName: (c) => String.fromCharCode(65 + c),
    rTop: (r) => r * 24,
    rH: () => 24,
    GridProto: {},
    virtualGrid: {}
  }
};
gridCtx.window = gridCtx;
gridCtx.SheetDefaults.virtualGrid = {};
vm.createContext(gridCtx);
vm.runInContext(read("botui/ui/suite/sheet/js/constants/03_grid_render.js"), gridCtx,
  { filename: "03_grid_render.js" });
const grid = gridCtx.SheetDefaults.virtualGrid;
assert.strictEqual(grid.init.call({}, null), false, "init rejects a missing host");
assert.strictEqual(grid.getOrCreateNode.call({ bodyInner: null, pool: [], usedCount: 0 }), null,
  "getOrCreateNode never appends to a null bodyInner");
assert.strictEqual(typeof grid.init, "function");

// --- filter/sort controls exist on a workbook with no table/autofilter ---
const coreCtx = {
  console,
  setTimeout,
  sessionStorage: { getItem: () => "0", setItem() {} },
  document: { addEventListener() {}, removeEventListener() {}, dispatchEvent() {} },
  addEventListener() {},
  CustomEvent: function CustomEvent() {},
  SheetDefaults: { WORKSHEET_INDEX: 0 },
  SheetAPI: null,
  gbT: (key, fallback) => fallback
};
coreCtx.window = coreCtx;
coreCtx.globalThis = coreCtx;
vm.createContext(coreCtx);
vm.runInContext(read("botui/ui/suite/sheet/js/modules-sheet-advanced/01_core_a.js"), coreCtx,
  { filename: "01_core_a.js" });
vm.runInContext(read("botui/ui/suite/sheet/js/modules-sheet-advanced/01a_core_columns.js"), coreCtx,
  { filename: "01a_core_columns.js" });
const core = coreCtx.__SheetCore01;
core.setGrid({
  cells: new Map([
    ["0,0", { value: "Month" }],
    ["0,1", { value: "Sales" }],
    ["1,0", { value: "Jan" }],
    ["1,1", { value: "10" }],
    ["1,2", { formula: "=B2*2" }]
  ])
});
coreCtx.__LOADED_SHEET = { id: "s", worksheets: [{ data: {} }] };
let cols = Array.from(core.filterColumns()).sort((a, b) => a - b);
assert.deepStrictEqual(cols, [0, 1, 2], "populated columns expose filter/sort heads");
coreCtx.__LOADED_SHEET = { id: "s", worksheets: [{ autofilter: "A1:C4", data: {} }] };
cols = Array.from(core.filterColumns()).sort((a, b) => a - b);
assert.deepStrictEqual(cols, [0, 1, 2], "autofilter range still drives its columns");

const sortJs = read("botui/ui/suite/sheet/js/modules-sheet-advanced/11_sort.js");
const sortToolbarJs = read("botui/ui/suite/sheet/js/modules-sheet-advanced/11b_sort_toolbar.js");
const filterJs = read("botui/ui/suite/sheet/js/modules-sheet-advanced/17_filter.js");
const widthsA = read("botui/ui/suite/sheet/js/modules-sheet-advanced/14_widths_a.js");
const html = read("botui/ui/suite/sheet/sheet.html");
assert.ok(sortToolbarJs.includes("openForSelection") && sortToolbarJs.includes("sheetSortMenuBtn"));
assert.ok(sortJs.includes("refreshHandles") && sortToolbarJs.includes("SheetSort.openForSelection"));
assert.ok(filterJs.includes("openForSelection") && filterJs.includes("sheetFilterMenuBtn"));
assert.ok(filterJs.includes('sheet-filter-title') && filterJs.includes("setAttribute(\"role\", \"button\")"));
assert.ok(widthsA.includes("SheetSort.refreshHandles") && widthsA.includes("SheetFilter.renderHeads"));
assert.ok(html.includes('id="sheetSortMenuBtn"') && html.includes('id="sheetFilterMenuBtn"'));
assert.ok(html.includes('data-i18n-title="sheet-sort-open"') &&
  html.includes('data-i18n-title="sheet-filter-open"'));
assert.ok(!html.includes("gb-state-loading") && !html.includes("gb-state-error"),
  "stale static loading/error banners are removed from the standalone page");
assert.ok(html.includes("03_grid_render.js") && html.includes("17_filter.js") && html.includes("11_sort.js"));

const sidebarA = read("botui/ui/suite/sheet/sheet-inline/01_sidebar_a.js");
assert.ok(sidebarA.includes("gbSheetLoadErrorMessage"));
assert.ok(sidebarA.includes("sheet-permission-signin") && sidebarA.includes("sheet-permission-denied"));
assert.ok(sidebarA.includes("err.status = r.status") && sidebarA.includes("err.code"));
assert.ok(read("botui/ui/suite/sheet/sheet-inline/02_boot.js").includes("sheet-drive-open-failed"));
assert.ok(read("botui/ui/suite/sheet/sheet-inline/03_deeplink.js").includes("sheet-drive-open-error"));

console.log("#4774 offline checks passed");
