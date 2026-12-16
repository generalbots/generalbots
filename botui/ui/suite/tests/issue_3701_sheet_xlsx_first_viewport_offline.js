#!/usr/bin/env node
"use strict";

/*
 * #3701 — opening a large .xlsx materialised every populated cell into the
 * virtual grid before the first viewport could paint.
 *
 * This offline Node/VM regression builds a synthetic 250,000-cell workbook
 * (about 50 MB of cell text), then runs the shipped open pipeline:
 *   1. priming reads only the visible rectangle, not the whole worksheet;
 *   2. the primed cells are clean (unpinned), so the #3702 cache can evict;
 *   3. scrolling through many disjoint viewports keeps the cache bounded;
 *   4. gbSheetRenderWorkbook paints with the bounded prime, not a full copy;
 *   5. loadSheet paints the bounded /window tile while /api/sheet/load is
 *      still deferred, then applies the full workbook without copying it.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3701_sheet_xlsx_first_viewport_offline.js
 */

var vm = require("vm");
var h = require("./shared_ui_harness");

var assert = h.assert;
var test = h.test;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var ROWS = 5000;
var COLS = 50;
var TOTAL_CELLS = ROWS * COLS;
var VALUE_LENGTH = 200; // 250,000 × 200 chars ≈ 50,000,000 bytes of cell text.
var VIEW_ROWS = 60;
var VIEW_COLS = 26;
var VIEW_CELLS = VIEW_ROWS * VIEW_COLS;

function makeLargeWorkbook() {
  var data = Object.create(null);
  var sourceBytes = 0;
  for (var row = 0; row < ROWS; row += 1) {
    for (var col = 0; col < COLS; col += 1) {
      var key = row + "," + col;
      var text = ("v" + row + "-" + col).padEnd(VALUE_LENGTH, "x");
      data[key] = { value: text };
      sourceBytes += key.length + text.length;
    }
  }
  return {
    book: {
      id: "big-workbook",
      name: "fifty-megabytes.xlsx",
      worksheets: [{ name: "Sheet1", data: data }],
    },
    sourceBytes: sourceBytes,
  };
}

function firstViewportCells() {
  var cells = Object.create(null);
  for (var row = 0; row < VIEW_ROWS; row += 1) {
    for (var col = 0; col < VIEW_COLS; col += 1) {
      cells[row + "," + col] = { value: "w" + row + "-" + col };
    }
  }
  return cells;
}

function makeGrid(D, ranges) {
  var grid = {
    cells: D.createCellCache(),
    pool: [],
    usedCount: 0,
    requestSeq: 0,
    lastRenderedRange: null,
    skipFirstRange: false,
    totalRows: 1048576,
    totalCols: 16384,
    host: null,
    root: null,
    initCalls: 0,
    renderCalls: 0,
    paintedCells: -1,
    paintedBytes: -1,
    instance: {
      windowId: "sheet-1",
      sheetId: "big-workbook",
      worksheetIndex: 0,
      loadedSheet: { id: "big-workbook" },
    },
    visibleRowRange: function () {
      var start = ranges ? ranges.rows.start : 0;
      return { start: start, end: start + VIEW_ROWS };
    },
    visibleColRange: function () {
      var start = ranges ? ranges.cols.start : 0;
      return { start: start, end: start + VIEW_COLS };
    },
    init: function (host) {
      this.initCalls += 1;
      this.host = host;
      this.root = this.root || {};
      host.innerHTML = "";
      if (typeof host.appendChild === "function") host.appendChild(this.root);
    },
    render: function () {
      this.renderCalls += 1;
      this.paintedCells = this.cells.size;
      this.paintedBytes = typeof this.cells.bytes === "number" ? this.cells.bytes : 0;
    },
  };
  return grid;
}

function makeWindowHost(doc) {
  var body = doc.createElement("div");
  body.id = "window-body-sheet-1";
  body.dataset.windowId = "sheet-1";
  body.isConnected = true;
  doc.body.appendChild(body);
  var host = doc.createElement("div");
  host.id = "sheet-content";
  body.appendChild(host);
  body._map["#sheet-content"] = host;
  doc.activeElement = body;
  return { body: body, host: host };
}

function activate(ctx, body, grid, sheetId) {
  var inst = {
    windowId: "sheet-1",
    body: body,
    sheetId: sheetId,
    loadedSheet: null,
    worksheetIndex: 0,
    grid: grid,
  };
  grid.instance = inst;
  ctx.__SHEET_INSTANCES__["sheet-1"] = inst;
  ctx.__SHEET_ACTIVE_WINDOW_ID__ = "sheet-1";
  ctx.SheetVirtualGrid = grid;
  return inst;
}

function loadPipeline(doc) {
  var sandbox = makeSandbox(doc);
  load("sheet/js/constants/01_constants.js", sandbox);
  load("sheet/js/constants/01b_cell_cache.js", sandbox);
  load("sheet/js/constants/05b_open_pipeline.js", sandbox);
  return sandbox;
}

function loadOpenPath(doc) {
  var sandbox = loadPipeline(doc);
  load("sheet/sheet-inline/01_sidebar_a.js", sandbox);
  return sandbox;
}

function deferred() {
  var resolve;
  var promise = new Promise(function (done) { resolve = done; });
  return { promise: promise, resolve: resolve };
}

function settle(rounds) {
  var chain = Promise.resolve();
  for (var i = 0; i < (rounds || 40); i += 1) chain = chain.then(function () {});
  return chain;
}

function jsonResponse(body) {
  return {
    ok: true,
    status: 200,
    json: function () { return Promise.resolve(body); },
  };
}

test("synthetic fixture is a 50 MB, 250,000-cell workbook", function () {
  var fixture = makeLargeWorkbook();
  assert(TOTAL_CELLS === 250000, "fixture cell count");
  assert(fixture.sourceBytes >= 50000000,
    "fixture should carry at least 50 MB of cell text; got " + fixture.sourceBytes);
  console.log("METRIC fixtureCells=" + TOTAL_CELLS + " fixtureTextBytes=" + fixture.sourceBytes);
});

test("first viewport primes only the visible rectangle and leaves cells clean", function () {
  var fixture = makeLargeWorkbook();
  var sandbox = loadPipeline(makeDocument());
  var ctx = sandbox.context;
  var D = ctx.SheetDefaults;
  var grid = makeGrid(D);
  var before = process.memoryUsage().heapUsed;
  var metrics = ctx.SheetOpenPipeline.prime(fixture.book, grid, { worksheetIndex: 0, reset: true });
  var after = process.memoryUsage().heapUsed;

  assert(metrics.materialized === VIEW_CELLS,
    "primed " + metrics.materialized + " cells, expected the " + VIEW_CELLS + " visible cells");
  assert(metrics.area === VIEW_CELLS, "prime area is the viewport, got " + metrics.area);
  assert(grid.cells.size === VIEW_CELLS, "cache holds only the viewport, got " + grid.cells.size);
  assert(grid.cells.has("0,0"), "top-left visible cell was primed");
  assert(!grid.cells.has("4999,49"), "off-screen cell must not be materialised");
  assert(grid.cells.isPinned("0,0") === false, "primed server cells must be clean, not pinned");
  assert(grid.cells.isPinned("59,25") === false, "the whole primed viewport stays clean");
  assert(metrics.bytes < 1024 * 1024,
    "primed viewport stays under the 1 MiB byte budget; got " + metrics.bytes);
  assert(metrics.materialized < TOTAL_CELLS / 100,
    "the viewport is a small fraction of the workbook");
  console.log("METRIC prime materialized=" + metrics.materialized +
    " scanned=" + metrics.scanned +
    " skipped=" + (TOTAL_CELLS - metrics.materialized) +
    " bytes=" + metrics.bytes +
    " elapsedMs=" + metrics.elapsedMs +
    " heapDeltaBytes=" + (after - before));
});

test("scrolling across disjoint viewports keeps the cache bounded", function () {
  var fixture = makeLargeWorkbook();
  var sandbox = loadPipeline(makeDocument());
  var ctx = sandbox.context;
  var D = ctx.SheetDefaults;
  var ranges = { rows: { start: 0 }, cols: { start: 0 } };
  var grid = makeGrid(D, ranges);
  var first = ctx.SheetOpenPipeline.prime(fixture.book, grid, { worksheetIndex: 0, reset: true });

  for (var jump = 1; jump <= 100; jump += 1) {
    ranges.rows.start = jump * 50;
    ctx.SheetOpenPipeline.prime(fixture.book, grid, { worksheetIndex: 0, reset: false });
  }

  assert(first.materialized === VIEW_CELLS, "first jump primed the viewport");
  assert(grid.cells.size <= D.CELL_CACHE_MAX_ENTRIES,
    "clean cache stays at the #3702 entry budget; got " + grid.cells.size);
  assert(grid.cells.bytes <= D.CELL_CACHE_MAX_BYTES,
    "clean cache stays at the #3702 byte budget; got " + grid.cells.bytes);
  assert(grid.cells.has("5000,0") === false, "row 5000 is outside the synthetic worksheet");
  assert(grid.cells.has("4999,0"), "the last viewport's visible cell is still cached");
  assert(grid.cells.size < TOTAL_CELLS,
    "scrolling never materialised the whole workbook into the grid");
  console.log("METRIC scroll entries=" + grid.cells.size +
    " bytes=" + grid.cells.bytes +
    " evictions=" + grid.cells.evictions);
});

test("gbSheetRenderWorkbook paints the first viewport without copying the worksheet", function () {
  var fixture = makeLargeWorkbook();
  var doc = makeDocument();
  var sandbox = loadOpenPath(doc);
  var ctx = sandbox.context;
  var D = ctx.SheetDefaults;
  var grid = makeGrid(D);
  var host = doc.createElement("div");
  host.id = "sheet-content";
  var inst = grid.instance;
  inst.body = doc.createElement("div");
  inst.grid = grid;
  ctx.__SHEET_INSTANCES__["sheet-1"] = inst;
  ctx.__SHEET_ACTIVE_WINDOW_ID__ = "sheet-1";
  ctx.__SHEET_INSTANCES__.__active = inst;
  ctx.SheetVirtualGrid = grid;

  ctx.gbSheetRenderWorkbook({ inst: inst }, host, fixture.book, null);

  assert(grid.renderCalls === 1, "the open painted exactly once; got " + grid.renderCalls);
  assert(grid.paintedCells === VIEW_CELLS,
    "the first paint saw " + grid.paintedCells + " cells, expected " + VIEW_CELLS);
  assert(grid.cells.size === VIEW_CELLS, "the grid cache holds only the visible cells");
  assert(grid.cells.isPinned("0,0") === false, "open cells stay evictable");
  assert(grid.paintedBytes < 1024 * 1024, "paint stays inside the byte budget");
  assert(grid.cells.size < TOTAL_CELLS / 100, "the full workbook was not copied on open");
  console.log("METRIC openPaint cells=" + grid.paintedCells +
    " bytes=" + grid.paintedBytes +
    " initCalls=" + grid.initCalls);
});

test("a first-viewport reply that arrives after /load never overwrites the workbook", function () {
  var full = {
    id: "race-sheet",
    name: "race.xlsx",
    worksheets: [{ name: "Sheet1", data: { "0,0": { value: "full" } } }],
  };
  var doc = makeDocument();
  var sandbox = loadOpenPath(doc);
  var ctx = sandbox.context;
  var D = ctx.SheetDefaults;

  var mounted = makeWindowHost(doc);

  var ranges = { rows: { start: 0 }, cols: { start: 0 } };
  var grid = makeGrid(D, ranges);
  var inst = activate(ctx, mounted.body, grid, "race-sheet");

  var pendingWindow = null;
  ctx.sessionStorage = { getItem: function () { return null; }, setItem: function () {} };
  ctx.encodeURIComponent = encodeURIComponent;
  ctx.decodeURIComponent = decodeURIComponent;
  ctx.fetch = function (url) {
    if (String(url).indexOf("/window?") >= 0) {
      pendingWindow = deferred();
      return pendingWindow.promise;
    }
    return Promise.resolve(jsonResponse(full));
  };

  ctx.loadSheet("race-sheet");
  return settle().then(function () {
    assert(inst.loadedSheet && inst.loadedSheet.id === "race-sheet", "the full read bound the workbook");
    assert(grid.cells.get("0,0").value === "full", "the full model owns the cell before the late reply");
    var rendered = grid.renderCalls;

    pendingWindow.resolve(jsonResponse({
      id: "race-sheet",
      worksheet: 0,
      cells: { "0,0": { value: "stale-window" } },
    }));
    return settle().then(function () {
      var cell = grid.cells.get("0,0");
      assert(cell && cell.value === "full", "a late window reply is ignored, got " + (cell && cell.value));
      assert(grid.renderCalls === rendered, "the late reply did not repaint the bound workbook");
      assert(grid.cells.size <= D.CELL_CACHE_MAX_ENTRIES, "the cache stayed inside its budget");
      console.log("METRIC lateWindow renderCalls=" + grid.renderCalls + " cells=" + grid.cells.size);
    });
  });
});

test("a bounded preview remounts a grid detached by the loading placeholder", function () {
  var doc = makeDocument();
  var sandbox = loadOpenPath(doc);
  var ctx = sandbox.context;
  var D = ctx.SheetDefaults;

  var mounted = makeWindowHost(doc);
  var host = mounted.host;
  host.innerHTML = '<div>Loading...</div>';
  var ranges = { rows: { start: 0 }, cols: { start: 0 } };
  var grid = makeGrid(D, ranges);
  // A previous open left a root that the loading placeholder detached.
  grid.root = {};
  grid.root.parentNode = null;
  grid.host = host;
  var inst = activate(ctx, mounted.body, grid, "reattach");
  ctx.fetch = function () {
    return Promise.resolve(jsonResponse({
      id: "reattach",
      worksheet: 0,
      cells: firstViewportCells(),
    }));
  };

  return ctx.SheetOpenPipeline.fetchFirstViewport("reattach", {
    host: host,
    grid: grid,
    instance: inst,
    worksheetIndex: 0,
    ownsOpen: function () { return true; },
  }).then(function (evidence) {
    assert(evidence && evidence.source === "window", "the preview painted");
    assert(grid.initCalls === 1, "the detached grid mounted exactly once; got " + grid.initCalls);
    assert(grid.root.parentNode === host, "the new grid root is mounted in the host");
    assert(grid.paintedCells === VIEW_CELLS, "only the viewport was painted");
    assert(grid.cells.size <= D.CELL_CACHE_MAX_ENTRIES, "the remount did not overflow the cache");
    console.log("METRIC remount initCalls=" + grid.initCalls + " cells=" + grid.paintedCells);
  });
});

test("loadSheet paints /window before the deferred whole-workbook read resolves", function () {
  var fixture = makeLargeWorkbook();
  var doc = makeDocument();
  var sandbox = loadOpenPath(doc);
  var ctx = sandbox.context;
  var D = ctx.SheetDefaults;

  var mounted = makeWindowHost(doc);
  var body = mounted.body;
  var host = mounted.host;

  var ranges = { rows: { start: 0 }, cols: { start: 0 } };
  var grid = makeGrid(D, ranges);
  var inst = activate(ctx, body, grid, "big-workbook");

  var pendingWindow = null;
  var pendingLoad = null;
  var calls = [];
  ctx.sessionStorage = { getItem: function () { return null; }, setItem: function () {} };
  ctx.encodeURIComponent = encodeURIComponent;
  ctx.decodeURIComponent = decodeURIComponent;
  ctx.fetch = function (url) {
    var address = String(url);
    calls.push(address);
    if (address.indexOf("/window?") >= 0) {
      pendingWindow = deferred();
      return pendingWindow.promise;
    }
    pendingLoad = deferred();
    return pendingLoad.promise;
  };

  ctx.loadSheet("big-workbook");
  assert(pendingWindow, "the bounded /window read starts immediately");
  assert(pendingLoad, "the whole-workbook /load read also starts");
  assert(calls.length === 2, "two independent reads; got " + calls.length);

  pendingWindow.resolve(jsonResponse({
    id: "big-workbook",
    worksheet: 0,
    worksheet_name: "Sheet1",
    cells: firstViewportCells(),
  }));

  return settle().then(function () {
    var evidence = ctx.__SHEET_FIRST_PAINT;
    assert(evidence && evidence.id === "big-workbook", "first paint belongs to the opened workbook");
    assert(evidence.source === "window", "first paint came from the bounded window, got " + (evidence && evidence.source));
    assert(evidence.cells === VIEW_CELLS, "first paint primed the visible cells; got " + (evidence && evidence.cells));
    assert(grid.renderCalls === 1, "the viewport painted before /load resolved");
    assert(grid.paintedCells === VIEW_CELLS, "first paint stayed at one viewport");
    assert(inst.loadedSheet === null, "a partial window is not bound as the workbook model");
    assert(host._html.indexOf("Loading...") < 0, "the loading placeholder was replaced by the grid");
    assert(grid.cells.size < TOTAL_CELLS / 100, "the preview did not materialise the workbook");

    pendingLoad.resolve(jsonResponse(fixture.book));
    return settle();
  }).then(function () {
    assert(inst.loadedSheet && inst.loadedSheet.id === "big-workbook",
      "the full read still becomes the authoritative workbook");
    assert(ctx.__LOADED_SHEET && ctx.__LOADED_SHEET.id === "big-workbook",
      "the window document is the full workbook after the second read");
    assert(grid.renderCalls >= 2, "the full open repainted after /load");
    assert(grid.cells.size <= D.CELL_CACHE_MAX_ENTRIES,
      "the full read did not overflow the grid cache; got " + grid.cells.size);
    assert(grid.cells.size < TOTAL_CELLS / 20,
      "the full workload was not materialised before its first viewport");
    console.log("METRIC loadPaint beforeLoad=" + VIEW_CELLS +
      " afterLoad=" + grid.cells.size +
      " renderCalls=" + grid.renderCalls +
      " calls=" + calls.length);
  });
});

test("Drive openFile shows the shell and loads HTML/workbook concurrently", function () {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  var ctx = sandbox.context;
  ctx.sessionStorage = { getItem: function () { return null; }, setItem: function () {} };
  load("drive/modules/01_state.js", sandbox);
  load("drive/modules/02_api.js", sandbox);
  var opened = 0;
  var injected = 0;
  var posts = 0;
  var events = [];
  var pendingJson = deferred();
  var body = doc.createElement("div");
  body.id = "window-body-sheet-test";
  doc.getElementById = function (id) { return body; };
  ctx.WindowManager = {
    open: function (id, title) {
      opened += 1;
      events.push("open");
      ctx.__openedSheetId = id;
    },
    _injectBodyContent: function () {
      injected += 1;
      events.push("inject");
    }
  };
  ctx.fetch = function (url) {
    var address = String(url);
    if (address.indexOf("/api/sheet/load-from-drive") >= 0) {
      posts += 1;
      events.push("post");
      return Promise.resolve({
        ok: true,
        status: 200,
        json: function () { return pendingJson.promise; }
      });
    }
    if (address.indexOf("/suite/sheet/sheet.html") >= 0) {
      events.push("html");
      return Promise.resolve({
        ok: true,
        status: 200,
        text: function () { return Promise.resolve("<div>sheet shell</div>"); }
      });
    }
    return Promise.resolve({ ok: true, status: 200, json: function () { return Promise.resolve({}); } });
  };
  ctx.__testApi = function (endpoint) {
    if (endpoint === "/open") {
      return Promise.resolve({ app: "sheets", url: "/suite/sheet/sheet.html?bucket=b&path=f.xlsx" });
    }
    return Promise.resolve({});
  };
  vm.runInContext(
    "apiRequest = __testApi;" +
    "getEffectiveBucket = function () { return 'b'; };" +
    "parseLocalBucket = function () { return false; };" +
    "showNotification = function () {};",
    ctx
  );
  ctx.openFile("f.xlsx", "b");
  return settle(20).then(function () {
    assert(opened === 1, "the Sheets window opens before the workbook JSON resolves");
    assert(posts === 1, "only one load-from-drive POST is issued; got " + posts);
    assert(events.indexOf("html") >= 0, "the editor HTML fetch starts while JSON is pending");
    assert(injected === 1, "the shell HTML is injected while the workbook is still loading");
    assert(events[0] === "open", "window.open is first; got " + events.join(","));
    var map = ctx.__SHEET_DATA_MAP || {};
    var id = ctx.__openedSheetId;
    var entry = map[id];
    assert(entry && entry.state === "loading", "the window entry carries its loading state");
    pendingJson.resolve({
      id: "sheet-drive-1",
      name: "f",
      worksheets: [{ name: "Sheet1", data: { "0,0": { value: "hello" } } }],
      first_viewport: {
        worksheet: 0,
        complete: false,
        truncated: true,
        range: { start_row: 0, start_col: 0, end_row: 59, end_col: 31 },
        continuation: { next_row: 60, next_col: null }
      }
    });
    return settle(30);
  }).then(function () {
    var entry = ctx.__SHEET_DATA_MAP[ctx.__openedSheetId];
    assert(entry && entry.state === "loaded" && entry.loadedSheet &&
      entry.loadedSheet.id === "sheet-drive-1", "the deferred workbook reply binds to its window entry");
    assert(posts === 1, "resolving the deferred reply does not issue a second POST");
  });
});

test("window cache preserves continuation/truncation and never caches a pending empty tile", function () {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  var ctx = sandbox.context;
  ctx.sessionStorage = { getItem: function () { return null; }, setItem: function () {} };
  load("sheet/js/constants/01_constants.js", sandbox);
  load("sheet/js/constants/01b_cell_cache.js", sandbox);
  load("sheet/js/modules-sheet-advanced/46_window_cache.js", sandbox);
  var cache = ctx.SheetWindowCache;
  var step = 0;
  ctx.fetch = function () {
    step += 1;
    if (step === 1) {
      return Promise.resolve({
        ok: true,
        status: 200,
        headers: { get: function () { return "etag-pending"; } },
        json: function () {
          return Promise.resolve({
            id: "s-cache",
            cells: {},
            complete: false,
            truncated: true,
            pending: true,
            status: "pending",
            continuation: { next_row: 60, next_col: null }
          });
        }
      });
    }
    if (step === 2) {
      return Promise.resolve({
        ok: true,
        status: 200,
        headers: { get: function () { return "etag-complete"; } },
        json: function () {
          return Promise.resolve({
            id: "s-cache",
            cells: { "0,0": { value: "ready" } },
            complete: true,
            truncated: false,
            pending: false,
            status: "complete",
            continuation: { next_row: 60, next_col: null }
          });
        }
      });
    }
    return Promise.resolve({
      ok: true,
      status: 304,
      headers: { get: function () { return "etag-complete"; } }
    });
  };
  var context = { sheetId: "s-cache", worksheetIndex: 0 };
  return cache.getWindow("A1:Z60", context).then(function (pending) {
    assert(pending && pending.pending === true, "pending state propagates through getWindow");
    assert(pending.truncated === true && pending.complete === false, "truncation/complete flags are preserved");
    assert(pending.continuation && pending.continuation.next_row === 60,
      "continuation is preserved on the client");
    assert(pending.status === "pending", "explicit pending status is exposed");
    assert(cache.cacheSize() === 0, "an incomplete empty tile is never cached as blank");
    return cache.getWindow("A1:Z60", context);
  }).then(function (complete) {
    assert(complete && complete.complete === true, "complete tile is returned");
    assert(complete.continuation && complete.continuation.next_row === 60,
      "continuation survives a complete response");
    assert(cache.cacheSize() === 1, "a complete tile is cached");
    return cache.getWindow("A1:Z60", context);
  }).then(function (cached) {
    assert(cached && cached.fromCache === true, "304 reuses the cached tile");
    assert(cached.complete === true && cached.status === "complete" &&
      cached.continuation && cached.continuation.next_row === 60,
      "304 response keeps complete/continuation metadata");
  });
});

h.finish();
