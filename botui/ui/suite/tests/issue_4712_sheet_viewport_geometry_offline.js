#!/usr/bin/env node
"use strict";
/*
 * #4712 — offline Node regression for the Sheets UI consumer of the additive
 * `/window` `viewport_geometry` payload.
 *
 * Exercises bounded validation, zoom/frozen/scroll/hit mapping, safe legacy
 * fallback, the first-viewport open pipeline and the range window cache.
 * Run: node botui/ui/suite/tests/issue_4712_sheet_viewport_geometry_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const plain = (value) => JSON.parse(JSON.stringify(value));
const HELPERS = "botui/ui/suite/sheet/js/constants/05a3_viewport_geometry.js";
const PIPELINE = "botui/ui/suite/sheet/js/constants/05b_open_pipeline.js";
const WINDOW_CACHE = "botui/ui/suite/sheet/js/modules-sheet-advanced/46_window_cache.js";

function makeCellCache() {
  const map = new Map();
  return {
    map,
    bytes: 0,
    clear() { map.clear(); this.bytes = 0; },
    applyServer(key, cell) { map.set(key, cell); this.bytes += 32; },
    set(key, cell) { map.set(key, cell); },
    get(key) { return map.get(key); },
    delete(key) { return map.delete(key); }
  };
}

function makeGrid(overrides) {
  const grid = {
    viewportWidth: 420,
    viewportHeight: 280,
    scrollLeft: 30,
    scrollTop: 20,
    zoom: 1.5,
    totalRows: 32,
    totalCols: 32,
    requestSeq: 0,
    cells: makeCellCache(),
    currentCacheScope() { return "scope-a"; },
    render() { this.rendered = (this.rendered || 0) + 1; }
  };
  return Object.assign(grid, overrides || {});
}

function fixtureGeometry() {
  return {
    width_css_px: 420,
    height_css_px: 280,
    scroll_x_css_px: 30,
    scroll_y_css_px: 20,
    zoom: 1.5,
    font_family: "Helvetica",
    font_size_css_px: 11,
    frozen_rows: 1,
    frozen_cols: 1,
    frozen_height_css_px: 60,
    frozen_width_css_px: 110,
    rows: [
      { row: 0, top_css_px: 0, height_css_px: 60, frozen: true },
      { row: 1, top_css_px: 40, height_css_px: 24.75, frozen: false },
      { row: 2, top_css_px: 64.75, height_css_px: 24.75, frozen: false }
    ],
    cols: [
      { col: 0, left_css_px: 0, width_css_px: 110, frozen: true },
      { col: 1, left_css_px: 90, width_css_px: 77.25, frozen: false },
      { col: 2, left_css_px: 157.25, width_css_px: 77.25, frozen: false }
    ],
    cells: [
      {
        row: 0, col: 0, display_value: "corner", formula_fresh: false, verified_value: null,
        bounds_css_px: { x_css_px: 0, y_css_px: 0, width_css_px: 110, height_css_px: 60 },
        merged_span: null, frozen_row: true, frozen_col: true
      },
      {
        row: 2, col: 2, display_value: "target", formula_fresh: false, verified_value: null,
        bounds_css_px: { x_css_px: 157.25, y_css_px: 64.75, width_css_px: 77.25, height_css_px: 24.75 },
        merged_span: null, frozen_row: false, frozen_col: false
      }
    ],
    allocated_cells: 8,
    hit: {
      row: 0, col: 0, frozen_row: true, frozen_col: true,
      merged_anchor: null, writable: true
    }
  };
}

function geometrySandbox() {
  const context = {
    console, Promise, Date, Math, JSON, String, Object, Array, RegExp, Number,
    isFinite, isNaN, encodeURIComponent, parseInt, parseFloat, Map, Set
  };
  context.window = context;
  context.globalThis = context;
  context.SheetDefaults = context.SheetDefaults || {};
  vm.createContext(context);
  vm.runInContext(read(HELPERS), context, { filename: path.basename(HELPERS) });
  return context;
}

function pipelineSandbox(fetcher) {
  const context = geometrySandbox();
  context.SheetDefaults.WORKSHEET_INDEX = 0;
  context.fetch = fetcher;
  vm.runInContext(read(PIPELINE), context, { filename: path.basename(PIPELINE) });
  return context;
}

function windowCacheSandbox(fetcher) {
  const context = geometrySandbox();
  context.SheetDefaults.isRealSheetId = function (id) { return !!id && id !== "current"; };
  context.SheetDefaults.cellCacheSessionScope = function () { return "cache-scope"; };
  context.fetch = fetcher;
  vm.runInContext(read(WINDOW_CACHE), context, { filename: path.basename(WINDOW_CACHE) });
  return context;
}

async function testNormalizeAndHitMapping() {
  const S = geometrySandbox().SheetViewportGeometry;
  assert.ok(S);
  const normalized = S.normalize(fixtureGeometry());
  assert.ok(normalized);
  assert.strictEqual(normalized.zoom, 1.5);
  assert.strictEqual(normalized.frozen_rows, 1);
  assert.strictEqual(normalized.rows.length, 3);
  assert.strictEqual(normalized.cellAt(2, 2).display_value, "target");

  const frozenHit = normalized.hitTest(10, 10);
  assert.deepStrictEqual(plain(frozenHit), {
    row: 0, col: 0, frozen_row: true, frozen_col: true,
    merged_anchor: null, writable: true
  });
  const bodyHit = normalized.hitTest(170, 70);
  assert.deepStrictEqual(plain(bodyHit), {
    row: 2, col: 2, frozen_row: false, frozen_col: false,
    merged_anchor: null, writable: true
  });
  assert.strictEqual(normalized.hitTest(-1, 10), null);
  assert.strictEqual(normalized.hitTest(NaN, 10), null);

  const mergedRaw = fixtureGeometry();
  mergedRaw.cells = [{
    row: 1, col: 1, display_value: "merged", formula_fresh: false, verified_value: null,
    bounds_css_px: { x_css_px: 90, y_css_px: 40, width_css_px: 154.5, height_css_px: 49.5 },
    merged_span: { rows: 2, cols: 2 }, frozen_row: false, frozen_col: false
  }];
  const merged = S.normalize(mergedRaw);
  assert.ok(merged);
  assert.deepStrictEqual(plain(merged.hitTest(170, 70)), {
    row: 2, col: 2, frozen_row: false, frozen_col: false,
    merged_anchor: { row: 1, col: 1 }, writable: false
  });

  for (const damage of [
    (geo) => { geo.width_css_px = 0; },
    (geo) => { geo.zoom = 0.05; },
    (geo) => { geo.scroll_x_css_px = -1; },
    (geo) => { geo.rows[0].top_css_px = NaN; },
    (geo) => { geo.rows.push({ row: 0, top_css_px: 0, height_css_px: 1, frozen: false }); },
    (geo) => { geo.cells[0].bounds_css_px.width_css_px = 0; },
    (geo) => { geo.cells[0].merged_span = { rows: 0, cols: 1 }; },
    (geo) => { geo.hit = { row: 0, col: 0, frozen_row: "no", frozen_col: false, writable: true }; }
  ]) {
    const damaged = fixtureGeometry();
    damage(damaged);
    assert.strictEqual(S.normalize(damaged), null);
  }
  const huge = fixtureGeometry();
  huge.cells = new Array(S.MAX_CELLS + 1);
  assert.strictEqual(S.normalize(huge), null);
  assert.strictEqual(S.normalize(null), null);
}

function testQueryApplyAndFallback() {
  const S = geometrySandbox().SheetViewportGeometry;
  const grid = makeGrid();
  const query = S.queryString(grid, {
    hitPoint: { x_css_px: 10, y_css_px: 10 }
  });
  assert.ok(query.includes("viewport_width=420"));
  assert.ok(query.includes("viewport_height=280"));
  assert.ok(query.includes("zoom=1.5"));
  assert.ok(query.includes("scroll_x=30"));
  assert.ok(query.includes("scroll_y=20"));
  assert.ok(query.includes("hit_x=10"));
  assert.ok(query.includes("hit_y=10"));
  assert.strictEqual(S.queryString(makeGrid({ viewportWidth: 0, viewportHeight: 0 }), {}), "");
  assert.strictEqual(S.queryString(makeGrid({ zoom: 99 }), {}), "");

  const applied = S.apply(grid, fixtureGeometry(), {
    scope: "scope-a", sheetId: "sheet-1", worksheetIndex: 0
  });
  assert.ok(applied);
  assert.strictEqual(grid.zoom, 1.5);
  assert.strictEqual(grid.viewportFrozenRows, 1);
  assert.strictEqual(grid.viewportFrozenCols, 1);
  assert.strictEqual(grid.viewportScrollX, 30);
  assert.strictEqual(grid.viewportScrollY, 20);
  assert.deepStrictEqual(plain(S.frozenCounts(grid)), { rows: 1, cols: 1 });
  assert.strictEqual(grid.viewportCellAt(2, 2).display_value, "target");
  assert.deepStrictEqual(plain(grid.viewportHitTest(10, 10)), {
    row: 0, col: 0, frozen_row: true, frozen_col: true,
    merged_anchor: null, writable: true
  });
  assert.strictEqual(S.summary(applied).zoom, 1.5);
  assert.strictEqual(S.summary(applied).cells, 2);

  grid.currentCacheScope = function () { return "scope-b"; };
  assert.strictEqual(S.active(grid), null);
  assert.strictEqual(S.frozenCounts(grid), null);
  grid.currentCacheScope = function () { return "scope-a"; };
  assert.ok(S.active(grid));

  const fallback = makeGrid();
  fallback.viewportGeometry = applied;
  assert.strictEqual(S.apply(fallback, { zoom: 0 }, { scope: "scope-a" }), null);
  assert.strictEqual(fallback.viewportGeometry, null);
  assert.strictEqual(fallback.viewportHitTest, null);

  S.clear(grid);
  assert.strictEqual(S.active(grid), null);
  assert.strictEqual(S.frozenCounts(grid), null);
}

async function testOpenPipelineConsumesGeometryAndFallsBack() {
  let requestedUrl = "";
  const geometry = fixtureGeometry();
  const pipeline = pipelineSandbox(function (url) {
    requestedUrl = String(url);
    return Promise.resolve({
      ok: true,
      json: () => Promise.resolve({
        cells: { "2,2": { value: "target" } },
        viewport_geometry: geometry
      })
    });
  });
  const grid = makeGrid();
  const evidence = await pipeline.SheetOpenPipeline.fetchFirstViewport("sheet-1", {
    grid, worksheetIndex: 0
  });
  assert.ok(evidence);
  assert.ok(requestedUrl.includes("/api/sheet/sheet-1/window?range="));
  assert.ok(requestedUrl.includes("viewport_width=420"));
  assert.ok(requestedUrl.includes("viewport_height=280"));
  assert.ok(requestedUrl.includes("zoom=1.5"));
  assert.ok(requestedUrl.includes("scroll_x=30"));
  assert.ok(requestedUrl.includes("scroll_y=20"));
  assert.strictEqual(evidence.geometry.applied, true);
  assert.strictEqual(evidence.geometry.zoom, 1.5);
  assert.strictEqual(evidence.geometry.frozen_rows, 1);
  assert.strictEqual(evidence.geometry.cells, 2);
  assert.strictEqual(evidence.geometry.hit.row, 0);
  assert.strictEqual(grid.cells.get("2,2").value, "target");
  assert.strictEqual(grid.viewportHitTest(170, 70).row, 2);
  assert.strictEqual(grid.rendered, 1);

  const fallback = pipelineSandbox(function () {
    return Promise.resolve({
      ok: true,
      json: () => Promise.resolve({ cells: { "0,0": { value: "legacy" } } })
    });
  });
  const legacyGrid = makeGrid();
  const legacy = await fallback.SheetOpenPipeline.fetchFirstViewport("sheet-1", {
    grid: legacyGrid, worksheetIndex: 0
  });
  assert.strictEqual(legacy.geometry.applied, false);
  assert.strictEqual(legacy.cells, 1);
  assert.strictEqual(legacyGrid.cells.get("0,0").value, "legacy");
  assert.strictEqual(legacyGrid.viewportGeometry, null);
  assert.strictEqual(legacyGrid.rendered, 1);
}

async function testWindowCacheConsumesGeometryAndFallsBack() {
  let requestedUrl = "";
  const geometry = fixtureGeometry();
  const cacheContext = windowCacheSandbox(function (url) {
    requestedUrl = String(url);
    return Promise.resolve({
      ok: true,
      status: 200,
      headers: { get: () => "\"etag-1\"" },
      json: () => Promise.resolve({
        version: 3, range: "A1:B2", cells: { "2,2": { value: "target" } },
        viewport_geometry: geometry
      })
    });
  });
  const grid = makeGrid();
  const ctx = { grid, sheetId: "sheet-1", worksheetIndex: 0, cells: grid.cells };
  const result = await cacheContext.SheetWindowCache.getWindow("A1:B2", ctx);
  assert.ok(result);
  assert.ok(requestedUrl.includes("viewport_width=420"));
  assert.ok(requestedUrl.includes("zoom=1.5"));
  assert.ok(requestedUrl.includes("scroll_x=30"));
  assert.strictEqual(result.viewport_geometry.zoom, 1.5);
  assert.strictEqual(grid.viewportFrozenRows, 1);
  assert.strictEqual(grid.viewportHitTest(170, 70).col, 2);

  const fallback = windowCacheSandbox(function () {
    return Promise.resolve({
      ok: true,
      status: 200,
      headers: { get: () => null },
      json: () => Promise.resolve({ cells: { "0,0": { value: "legacy" } } })
    });
  });
  const legacyGrid = makeGrid();
  const legacy = await fallback.SheetWindowCache.getWindow("A1:B2", {
    grid: legacyGrid, sheetId: "sheet-1", worksheetIndex: 0, cells: legacyGrid.cells
  });
  assert.ok(legacy);
  assert.strictEqual(legacy.viewport_geometry, null);
  assert.strictEqual(legacyGrid.viewportGeometry, null);
  assert.strictEqual(legacy.cells["0,0"].value, "legacy");
}

function testStaticWiring() {
  const html = read("botui/ui/suite/sheet/sheet.html");
  assert.ok(html.indexOf("05a3_viewport_geometry.js") >= 0);
  assert.ok(html.indexOf("05a3_viewport_geometry.js") < html.indexOf("05b_open_pipeline.js"));
  assert.match(read(PIPELINE), /consumeViewportGeometry\(grid, body/);
  assert.match(read(WINDOW_CACHE), /consumeGeometry\(grid, body/);
  assert.match(read("botui/ui/suite/sheet/js/modules-sheet-advanced/16_frozen_render.js"),
    /SheetViewportGeometry\.frozenCounts\(g\)/);
  assert.match(read("botui/ui/suite/sheet/js/constants/02_grid_geometry.js"),
    /SheetViewportGeometry\.clear\(this\)/);
}

async function main() {
  await testNormalizeAndHitMapping();
  testQueryApplyAndFallback();
  await testOpenPipelineConsumesGeometryAndFallsBack();
  await testWindowCacheConsumesGeometryAndFallsBack();
  testStaticWiring();
  console.log("#4712 sheet viewport geometry offline checks: PASS");
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
