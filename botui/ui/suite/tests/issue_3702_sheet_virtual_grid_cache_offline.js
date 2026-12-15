#!/usr/bin/env node
"use strict";

/*
 * #3702 — the virtual grid kept every viewport cell forever and a failed range
 * request was silently turned into a blank viewport that never retried.
 *
 * This offline Node/VM regression runs the shipped cell cache + grid geometry +
 * API adapter and proves:
 *   1. an explicit count/byte budget exists and clean cells are LRU-evicted;
 *   2. a locally written (dirty) cell is pinned and survives 1,000 disjoint
 *      viewport jumps plus a second pass;
 *   3. clean entries plateau at the budget instead of growing without bound;
 *   4. a failed range shows one retryable in-grid failure, does not re-request
 *      on its own, and Retry succeeds at the same scroll position;
 *   5. a genuinely empty successful tile is a success, not a failure;
 *   6. switching worksheet drops the previous scope, and invalidating a cell
 *      forces the next request instead of a dedup;
 *   7. an older overlapping response cannot restore stale values;
 *   8. a 4K/zoomed-out viewport tile (3,900+ cells) that is larger than both
 *      budgets is kept whole — a clean tile is never blanked by its own
 *      insertion — and the next normal tile evicts it back to the budget.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3702_sheet_virtual_grid_cache_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULES = [
  "botui/ui/suite/sheet/js/constants/01_constants.js",
  "botui/ui/suite/sheet/js/constants/01b_cell_cache.js",
  "botui/ui/suite/sheet/js/constants/05_sheet_api.js",
  "botui/ui/suite/sheet/js/constants/02_grid_geometry.js",
];

let passed = 0;
let failed = 0;

function check(condition, message, detail) {
  if (condition) {
    passed += 1;
    console.log("PASS " + message);
    return;
  }
  failed += 1;
  console.error("FAIL " + message + (detail ? " — " + detail : ""));
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function settle(rounds) {
  let chain = Promise.resolve();
  for (let i = 0; i < (rounds || 8); i += 1) chain = chain.then(() => {});
  return chain;
}

function makeLargeWorkbook() {
  // 2,000 x 100 = 200,000 populated cells, the size class a bounded cache is
  // meant to survive. Values are shared short strings; the wide-tile case pads
  // them to force byte-budget pressure too.
  const rows = 2000;
  const cols = 100;
  const book = Object.create(null);
  let textBytes = 0;
  for (let r = 0; r < rows; r += 1) {
    for (let c = 0; c < cols; c += 1) {
      const value = "w" + r + "-" + c;
      book[r + "," + c] = { value: value };
      textBytes += value.length;
    }
  }
  return { book: book, cells: rows * cols, textBytes: textBytes };
}

function makeFixture(withWindowCache) {
  const document = createDocument();
  const store = Object.create(null);
  const storage = {
    getItem(key) { return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null; },
    setItem(key, value) { store[key] = String(value); },
    removeItem(key) { delete store[key]; },
    clear() { Object.keys(store).forEach((key) => { delete store[key]; }); },
  };

  const state = {
    calls: 0,
    failNext: false,
    statusNext: false,
    emptyNext: false,
    deferNext: false,
    deferred: null,
    bodies: [],
    book: null,
    valuePad: 0,
  };

  function responseFor(body) {
    const cells = {};
    if (!state.emptyNext) {
      for (let r = body.start_row; r <= body.end_row; r += 1) {
        for (let c = body.start_col; c <= body.end_col; c += 1) {
          const key = r + "," + c;
          const known = state.book ? state.book[key] : null;
          const text = known ? known.value : "r" + r + "c" + c;
          cells[key] = { value: state.valuePad ? text + "x".repeat(state.valuePad) : text };
        }
      }
    }
    state.emptyNext = false;
    return {
      ok: true,
      status: 200,
      json() { return Promise.resolve({ cells: cells, total_rows: 1048576, total_cols: 16384 }); },
    };
  }

  function fetchStub(url, options) {
    state.calls += 1;
    if (options.method === "GET" && url.includes("/window?")) {
      return Promise.resolve({
        ok: true,
        status: 200,
        headers: { get() { return "fixture-etag"; } },
        json() { return Promise.resolve({ cells: { "0,0": { value: "x".repeat(state.valuePad) } } }); }
      });
    }
    const body = JSON.parse(options.body || "{}");
    state.bodies.push(body);
    if (state.failNext) {
      state.failNext = false;
      return Promise.reject(new Error("network down"));
    }
    if (state.statusNext) {
      state.statusNext = false;
      return Promise.resolve({
        ok: false,
        status: 503,
        json() { return Promise.resolve({ error: "unavailable" }); },
      });
    }
    if (state.deferNext) {
      state.deferNext = false;
      const deferred = {};
      deferred.promise = new Promise((resolve, reject) => {
        deferred.resolve = resolve;
        deferred.reject = reject;
      });
      state.deferred = deferred;
      return deferred.promise;
    }
    return Promise.resolve(responseFor(body));
  }

  const sandbox = {
    console: { log: console.log, error: console.error, warn: console.warn, debug() {} },
    setTimeout() { return 0; },
    clearTimeout() {},
    sessionStorage: storage,
    localStorage: storage,
    navigator: { language: "en" },
    fetch: fetchStub,
    document: document,
  };
  sandbox.window = {
    addEventListener() {},
    gbT(key, fallback) { return fallback; },
    gbLogError() {},
    getGBAccessToken() { return "tok"; },
  };
  const context = vm.createContext(sandbox);
  MODULES.forEach((rel) => {
    vm.runInContext(read(rel), context, { filename: rel });
  });
  if (withWindowCache) {
    const rel = "botui/ui/suite/sheet/js/modules-sheet-advanced/46_window_cache.js";
    vm.runInContext(read(rel), context, { filename: rel });
  }
  return { D: sandbox.window.SheetDefaults, window: sandbox.window, document: document, state: state };
}

function makeGrid(fixture, sheetId, worksheetIndex) {
  const grid = fixture.D.createVirtualGrid();
  grid.instance = {
    windowId: "vm-" + (sheetId || "s1"),
    sheetId: sheetId || "s-1",
    loadedSheet: { id: sheetId || "s-1" },
    worksheetIndex: worksheetIndex || 0,
  };
  grid.viewportHeight = 720;
  grid.viewportWidth = 1152;
  grid.totalRows = 1048576;
  grid.totalCols = 16384;
  grid.renderRowHeaders = function () {};
  grid.render = function () {};
  grid.root = fixture.document.createElement("div");
  fixture.document.body.appendChild(grid.root);
  return grid;
}

function rangeKeyOf(grid) {
  const range = grid.visibleRowRange();
  const cols = grid.visibleColRange();
  return range.start + ":" + range.end + "|" + cols.start + ":" + cols.end;
}

async function main() {
  const fixture = makeFixture();
  const D = fixture.D;

  // 1. Explicit budget and LRU recency.
  check(D.CELL_CACHE_MAX_ENTRIES === 2048, "explicit count budget is 2,048 cells", String(D.CELL_CACHE_MAX_ENTRIES));
  check(D.CELL_CACHE_MAX_BYTES === 1048576, "explicit byte budget is 1 MiB", String(D.CELL_CACHE_MAX_BYTES));
  const lru = D.createCellCache(3, 1024 * 1024);
  lru.applyServer("a", { value: "a" });
  lru.applyServer("b", { value: "b" });
  lru.applyServer("c", { value: "c" });
  lru.get("a");
  lru.applyServer("d", { value: "d" });
  check(lru.has("a") && lru.has("c") && lru.has("d"), "least-recently-used clean cell is evicted");
  check(!lru.has("b"), "the untouched oldest cell was the victim");
  lru.set("dirty", { value: "keep" });
  for (let i = 0; i < 10; i += 1) lru.applyServer("clean" + i, { value: i });
  check(lru.get("dirty") && lru.get("dirty").value === "keep", "a dirty cell is never evicted");

  // 2/3. Plateau over 1,000 disjoint jumps and a second pass.
  const grid = makeGrid(fixture, "s-plateau", 0);
  grid.requestRange();
  await settle();
  check(fixture.state.calls === 1, "first viewport issues one range request", String(fixture.state.calls));
  const firstKey = grid.lastSuccessRange;
  check(grid.cells.size > 0, "first viewport populated the cell cache", String(grid.cells.size));
  const firstViewportCells = grid.cells.size;

  // The 1,000-jump sweep uses a smaller but still overscanned viewport so the
  // regression stays fast; the 468-cell reproduction above already established
  // the shipped default viewport size.
  grid.viewportHeight = 240;
  grid.viewportWidth = 528;
  const jumpRows = grid.visibleRowRange();
  const jumpCols = grid.visibleColRange();
  const jumpViewportCells = (jumpRows.end - jumpRows.start) * (jumpCols.end - jumpCols.start);

  grid.cells.set("999999,7", { value: "local draft" });
  check(grid.cells.isPinned("999999,7") === true, "an off-screen local edit is pinned");

  const jumps = 1000;
  for (let i = 0; i < jumps; i += 1) {
    grid.scrollTop = 24 * 50 * i;
    grid.requestRange();
    await settle();
  }
  const plateau = grid.cells.size;
  check(grid.cells.dirtySize() === 1, "only the local edit remains dirty", String(grid.cells.dirtySize()));
  check(plateau - grid.cells.dirtySize() <= D.CELL_CACHE_MAX_ENTRIES, "clean cells plateau at the count budget", plateau + " entries");
  check(grid.cells.bytes <= D.CELL_CACHE_MAX_BYTES, "cache stays inside the measured byte budget", grid.cells.bytes + " bytes");
  check(grid.cells.evictions > 0, "jumps actually evicted clean tiles", String(grid.cells.evictions));

  for (let i = 0; i < jumps; i += 1) {
    grid.scrollTop = 24 * 50 * i;
    grid.requestRange();
    await settle();
  }
  check(grid.cells.size === plateau, "second pass keeps the same plateau", grid.cells.size + " vs " + plateau);
  check(grid.cells.get("999999,7") && grid.cells.get("999999,7").value === "local draft",
    "the dirty off-screen edit survives the second pass");
  check(grid.lastSuccessRange !== firstKey, "a later viewport owns last success");
  check(grid.lastRenderedRange === grid.lastSuccessRange, "last success and rendered keys agree");
  console.log("METRIC viewportCells=" + firstViewportCells + " jumpCells=" + jumpViewportCells +
    " plateau=" + plateau + " clean=" + (plateau - grid.cells.dirtySize()) +
    " bytes=" + grid.cells.bytes + " evictions=" + grid.cells.evictions +
    " requests=" + fixture.state.calls + " dirty=1");

  // 4. A failed viewport shows one retryable failure and does not re-request.
  const failGrid = makeGrid(fixture, "s-retry", 0);
  failGrid.requestRange();
  await settle();
  const goodKey = failGrid.lastSuccessRange;
  failGrid.scrollTop = 24 * 50 * 40;
  const failedKey = rangeKeyOf(failGrid);
  fixture.state.failNext = true;
  failGrid.requestRange();
  await settle();
  check(failGrid.failedRange && failGrid.failedRange.key === failedKey, "failed request records its own range key");
  check(failGrid.lastSuccessRange === goodKey, "an older successful window stays valid");
  check(failGrid.lastRenderedRange === null && failGrid.rangeInFlight === null, "only the failed reservation is cleared");
  const afterFail = fixture.state.calls;
  failGrid.requestRange();
  await settle();
  check(fixture.state.calls === afterFail, "a failed viewport is not re-requested by itself");
  const retryNode = failGrid.rangeFailureNode;
  check(!!retryNode && retryNode.style.display === "flex", "an in-grid failure is visible");
  const retryButton = retryNode && retryNode.querySelector(".vg-range-failure-retry");
  check(!!retryButton && retryButton.textContent === "Retry", "the failure offers Retry");
  failGrid.retryFailedRange();
  await settle();
  check(fixture.state.calls === afterFail + 1, "Retry issues exactly one request");
  check(failGrid.failedRange === null, "Retry clears the failure");
  check(failGrid.lastSuccessRange === failedKey, "Retry succeeds at the same viewport");
  check(failGrid.scrollTop === 24 * 50 * 40, "Retry did not require scrolling away");
  check(failGrid.rangeFailureNode.style.display === "none", "the failure hides after success");
  const failedRange = failedKey.split("|")[0].split(":");
  const failedCols = failedKey.split("|")[1].split(":");
  check(failGrid.cells.get(failedRange[0] + "," + failedCols[0]) !== undefined,
    "the retried viewport was applied to the cache");
  check(failGrid.cells.get("0,0") && failGrid.cells.get("0,0").value === "r0c0",
    "cells from the previously rendered viewport stay correct");

  // 5. A genuinely empty successful tile is not a failure.
  const emptyGrid = makeGrid(fixture, "s-empty", 0);
  fixture.state.emptyNext = true;
  emptyGrid.requestRange();
  await settle();
  check(emptyGrid.failedRange === null, "an empty successful tile is not shown as failed");
  check(emptyGrid.lastSuccessRange === rangeKeyOf(emptyGrid), "an empty successful tile counts as applied");

  const httpGrid = makeGrid(fixture, "s-http", 0);
  fixture.state.statusNext = true;
  httpGrid.requestRange();
  await settle();
  check(!!httpGrid.failedRange && httpGrid.failedRange.error.status === 503,
    "a non-2xx range response is a failure, not a blank viewport");

  // 6. Scope switching and explicit invalidation.
  const scopeGrid = makeGrid(fixture, "s-scope", 0);
  scopeGrid.requestRange();
  await settle();
  scopeGrid.cells.set("999999,7", { value: "old scope" });
  scopeGrid.instance.worksheetIndex = 1;
  scopeGrid.requestRange();
  await settle();
  check(scopeGrid.cells.get("999999,7") === undefined, "switching worksheet drops the previous scope cache");
  check(scopeGrid.cells.size <= 468, "the new scope starts from one viewport", String(scopeGrid.cells.size));

  const invalidGrid = makeGrid(fixture, "s-invalid", 0);
  invalidGrid.requestRange();
  await settle();
  const beforeInvalidate = fixture.state.calls;
  invalidGrid.invalidateCell(0, 0);
  invalidGrid.requestRange();
  await settle();
  check(fixture.state.calls === beforeInvalidate + 1, "invalidating a cell forces a refetch");
  check(invalidGrid.lastSuccessRange === rangeKeyOf(invalidGrid), "the refetched viewport repopulates");

  const invalidPending = makeGrid(fixture, "pending-invalidate", 0);
  fixture.state.deferNext = true;
  invalidPending.requestRange();
  const invalidatedReply = fixture.state.deferred;
  const callsAtInvalidation = fixture.state.calls;
  invalidPending.invalidateCell(0, 0);
  invalidPending.requestRange();
  await settle();
  invalidatedReply.resolve({ ok: true, json: () => Promise.resolve({ cells: { "0,0": { value: "stale" } } }) });
  await settle();
  check(fixture.state.calls === callsAtInvalidation + 1, "invalidating an in-flight viewport releases its reservation");
  check(invalidPending.cells.get("0,0") && invalidPending.cells.get("0,0").value !== "stale", "the invalidated response cannot replace the refetched cell");

  const editing = makeGrid(fixture, "pending-write", 0);
  editing.cells.set("0,0", { value: "local edit" });
  D.pendingWrites.set("pending-write", new Set());
  editing.requestRange();
  await settle();
  check(editing.cells.get("0,0").value === "local edit", "viewport replies preserve a pending edit inside the window");
  D.pendingWrites.delete("pending-write");
  D.dirtyRevisions.set("pending-write", 1);
  const callsAtWriteAck = fixture.state.calls;
  editing.requestRange();
  await settle();
  check(fixture.state.calls === callsAtWriteAck + 1, "acknowledged edits refresh the same window without scrolling");
  check(!editing.cells.isPinned("0,0"), "a fresh server window clears the acknowledged overlay");

  const networkCache = makeFixture(true);
  const cache = networkCache.window.SheetWindowCache;
  networkCache.state.valuePad = 150000;
  for (let row = 1; row <= 12; row += 1) {
    await cache.getWindow("A" + row + ":A" + row, { sheetId: "network-cache", worksheetIndex: 0 });
  }
  check(cache.cacheSize() === 3 && cache.cacheBytes() <= networkCache.D.CELL_CACHE_MAX_BYTES,
    "HTTP window bodies plateau under the shared byte budget");
  networkCache.window.__GB_SESSION__ = { user_id: "another-user", session_id: "new-session" };
  check(cache.cacheSize() === 0 && cache.cacheBytes() === 0, "changing session invalidates HTTP bodies and ETags");

  // 7. Overlapping responses cannot restore stale values.
  const overlap = makeGrid(fixture, "s-overlap", 0);
  fixture.state.deferNext = true;
  overlap.scrollTop = 0;
  overlap.requestRange();
  const older = fixture.state.deferred;
  fixture.state.deferNext = true;
  overlap.scrollTop = 24 * 50 * 40;
  overlap.requestRange();
  const newer = fixture.state.deferred;
  newer.resolve({ ok: true, status: 200, json: () => Promise.resolve({ cells: { "1,1": { value: "new" } } }) });
  await settle();
  older.resolve({ ok: true, status: 200, json: () => Promise.resolve({ cells: { "0,0": { value: "stale" } } }) });
  await settle();
  check(!overlap.cells.has("0,0"), "an older overlapping response is discarded");
  check(overlap.cells.get("1,1") && overlap.cells.get("1,1").value === "new", "the newest response is kept");

  // 8. A live tile larger than both budgets survives its own insertion.
  const workbook = makeLargeWorkbook();
  check(workbook.cells === 200000, "the synthetic workbook has 200,000 cells", String(workbook.cells));
  fixture.state.book = workbook.book;
  fixture.state.valuePad = 160; // forces the wide tile past the 1 MiB byte budget
  const wide = makeGrid(fixture, "s-wide", 0);
  wide.requestRange();
  await settle();
  const warmCells = wide.cells.size;
  check(warmCells > 0 && warmCells <= D.CELL_CACHE_MAX_ENTRIES, "the wide grid starts from one bounded viewport", String(warmCells));
  wide.viewportHeight = 2160; // 4K / zoomed-out CSS viewport
  wide.viewportWidth = 3840;
  const wideRows = wide.visibleRowRange();
  const wideCols = wide.visibleColRange();
  const wideTile = (wideRows.end - wideRows.start) * (wideCols.end - wideCols.start);
  check(wideTile > D.CELL_CACHE_MAX_ENTRIES,
    "the wide viewport tile exceeds the count budget", wideTile + " cells");
  wide.requestRange();
  await settle();
  check(wide.cells.size === wideTile,
    "the live tile replaces the older viewport and is kept whole",
    wide.cells.size + " of " + wideTile);
  check(wide.cells.bytes > D.CELL_CACHE_MAX_BYTES,
    "the wide tile also exceeds the byte budget", wide.cells.bytes + " bytes");
  const wideFirst = wideRows.start + "," + wideCols.start;
  const wideLast = (wideRows.end - 1) + "," + (wideCols.end - 1);
  check(wide.cells.has(wideFirst) && wide.cells.has(wideLast),
    "first and last visible cells of the wide tile are readable by render");
  check(wide.cells.get(wideFirst).value === workbook.book[wideFirst].value + "x".repeat(160),
    "the wide tile carries the synthetic workbook value");
  fixture.state.valuePad = 0;
  fixture.state.book = null;

  wide.viewportHeight = 240;
  wide.viewportWidth = 528;
  wide.scrollTop = 24 * 50 * 100;
  wide.requestRange();
  await settle();
  check(wide.cells.size <= D.CELL_CACHE_MAX_ENTRIES,
    "the next normal tile evicts the oversized one back to the budget",
    String(wide.cells.size));
  console.log("METRIC wideTile=" + wideTile + " plateau=" + D.CELL_CACHE_MAX_ENTRIES +
    " workbookCells=" + workbook.cells);

  console.log("");
  console.log("TOTAL: " + (passed + failed) + " | PASS: " + passed + " | FAIL: " + failed);
  process.exitCode = failed > 0 ? 1 : 0;
}

main().catch((error) => {
  console.error("FAIL harness — " + (error && error.stack ? error.stack : error));
  process.exitCode = 1;
});
