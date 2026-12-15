"use strict";

/*
 * #3700 — executable size/limit assertions for the 50 MB XLSX fixture.
 *
 * Two generated manifests (decimal 50 MB and binary 50 MiB) must be real data
 * at the requested size. The shipped open pipeline then has to paint only the
 * viewport, keep the cache inside its byte/entry budget, and clamp a hostile
 * oversized range before it becomes a whole-sheet copy.
 */

var h = require("./00_gate");
var f = require("./00_fixtures");
var ui = require("../shared_ui_harness");

var XLSX_50MB_BYTES = 50000000;
var XLSX_50MIB_BYTES = 50 * 1024 * 1024;
var XLSX_MAX_NEAR_TARGET = 1.01; // "near the target": at most 1% over
var XLSX_VIEW_CELLS = 60 * 26;
var PRIME_MAX_CELLS = 20000;
var PRIME_MAX_BYTES = 1024 * 1024;
var CELL_CACHE_MAX_ENTRIES = 2048;
var CELL_CACHE_MAX_BYTES = 1024 * 1024;

function loadPipeline() {
  var sandbox = ui.makeSandbox(ui.makeDocument());
  ui.load("sheet/js/constants/01_constants.js", sandbox);
  ui.load("sheet/js/constants/01b_cell_cache.js", sandbox);
  ui.load("sheet/js/constants/05b_open_pipeline.js", sandbox);
  return sandbox.context;
}

function makeGrid(D, ranges) {
  return {
    cells: D.createCellCache(),
    totalRows: 1048576,
    totalCols: 16384,
    instance: { worksheetIndex: 0 },
    visibleRowRange: function () {
      var start = ranges ? ranges.rows.start : 0;
      return { start: start, end: start + 60 };
    },
    visibleColRange: function () {
      var start = ranges ? ranges.cols.start : 0;
      return { start: start, end: start + 26 };
    },
    render: function () {},
  };
}

function checkManifest(fixture, minimum, maximum) {
  h.atLeast(fixture.sourceBytes, minimum, fixture.id + " expanded cell-text bytes");
  h.atMost(fixture.sourceBytes, maximum, fixture.id + " is near its target");
  h.equal(fixture.counts.cells, 250000, fixture.id + " populated cells");
  h.equal(fixture.counts.rows, f.XLSX_ROWS, fixture.id + " rows");
  h.equal(fixture.counts.cols, f.XLSX_COLS, fixture.id + " columns");
  h.equal(fixture.sha256.length, 64, fixture.id + " SHA-256");
  h.atLeast(fixture.compressedBytes, 1, fixture.id + " compressed bytes");
  h.assert(fixture.compressedBytes < fixture.expandedBytes,
    fixture.id + " repetitive cell text must compress");
  h.metric(fixture.id, {
    sourceBytes: fixture.sourceBytes,
    expandedBytes: fixture.expandedBytes,
    compressedBytes: fixture.compressedBytes,
    cells: fixture.counts.cells,
    minBytes: minimum,
    maxBytes: maximum,
    sha256: fixture.sha256,
  });
}

h.test("XLSX manifests carry real 50,000,000-byte and 50 MiB payloads", function () {
  var manifests = f.xlsxManifests();
  var decimal = manifests[0];
  var binary = manifests[1];
  checkManifest(decimal, XLSX_50MB_BYTES, Math.floor(XLSX_50MB_BYTES * XLSX_MAX_NEAR_TARGET));
  checkManifest(binary, XLSX_50MIB_BYTES, Math.floor(XLSX_50MIB_BYTES * XLSX_MAX_NEAR_TARGET));
  h.assert(decimal.sha256 !== binary.sha256, "50 MB and 50 MiB fixtures are different bytes");
});

h.test("XLSX open primes only the viewport, not all 250,000 cells", function () {
  var fixture = f.buildXlsx(f.XLSX_VALUE_LENGTH_50MB, "xlsx-prime");
  var ctx = loadPipeline();
  var D = ctx.SheetDefaults;
  var grid = makeGrid(D);
  h.equal(D.CELL_CACHE_MAX_ENTRIES, CELL_CACHE_MAX_ENTRIES, "shipped cache entry budget");
  h.equal(D.CELL_CACHE_MAX_BYTES, CELL_CACHE_MAX_BYTES, "shipped cache byte budget");
  var before = f.rssBytes();
  var metrics = ctx.SheetOpenPipeline.prime(fixture.book, grid, { worksheetIndex: 0, reset: true });
  h.equal(metrics.capped, false, "normal viewport is not clamped");
  h.equal(metrics.scanned, XLSX_VIEW_CELLS, "prime scans only the viewport");
  h.equal(metrics.materialized, XLSX_VIEW_CELLS, "prime materializes only the viewport");
  h.equal(grid.cells.size, XLSX_VIEW_CELLS, "cache holds only the viewport");
  h.equal(grid.cells.isPinned("0,0"), false, "server cells stay evictable");
  h.assert(!grid.cells.has("4999,49"), "off-screen cell was never materialized");
  h.atMost(metrics.bytes, PRIME_MAX_BYTES, "primed viewport byte budget");
  h.assert(metrics.materialized < fixture.counts.cells / 100,
    "viewport is less than 1% of the workbook");
  h.metric("xlsx-prime", {
    cells: fixture.counts.cells,
    materialized: metrics.materialized,
    scanned: metrics.scanned,
    bytes: metrics.bytes,
    maxViewportCells: XLSX_VIEW_CELLS,
    maxViewportBytes: PRIME_MAX_BYTES,
    elapsedMs: metrics.elapsedMs,
    heapDeltaBytes: f.rssBytes() - before,
  });
});

h.test("XLSX range below the limit primes normally", function () {
  var fixture = f.buildXlsx(f.XLSX_VALUE_LENGTH_50MB, "xlsx-range-control");
  var ctx = loadPipeline();
  var grid = makeGrid(ctx.SheetDefaults);
  var metrics = ctx.SheetOpenPipeline.prime(fixture.book, grid, {
    worksheetIndex: 0, reset: true, range: "A1:Z100",
  });
  h.equal(metrics.capped, false, "2,600-cell range is inside the cap");
  h.equal(metrics.materialized, 100 * 26, "control range materialized exactly");
  h.atMost(metrics.bytes, PRIME_MAX_BYTES, "control range stays inside the byte budget");
  h.metric("xlsx-range-control", { materialized: metrics.materialized, bytes: metrics.bytes });
});

h.test("XLSX hostile oversized range fails closed at the shipped cell cap", function () {
  var fixture = f.buildXlsx(f.XLSX_VALUE_LENGTH_50MB, "xlsx-range-over-limit");
  var ctx = loadPipeline();
  var grid = makeGrid(ctx.SheetDefaults);
  var metrics = ctx.SheetOpenPipeline.prime(fixture.book, grid, {
    worksheetIndex: 0, reset: true, range: "A1:CV400",
  });
  h.equal(metrics.capped, true, "40,000-cell request exceeds MAX_PRIME_CELLS");
  h.equal(metrics.area, PRIME_MAX_CELLS, "clamped prime reports the capped area");
  h.atMost(metrics.materialized, PRIME_MAX_CELLS, "clamped prime never exceeds the cap");
  h.equal(metrics.materialized, PRIME_MAX_CELLS, "clamped prime fills the cap, not the sheet");
  h.atMost(grid.cells.size, CELL_CACHE_MAX_ENTRIES, "clamped prime keeps the entry budget");
  h.atMost(grid.cells.bytes, CELL_CACHE_MAX_BYTES, "clamped prime keeps the byte budget");
  h.metric("xlsx-range-over-limit", {
    area: metrics.area,
    materialized: metrics.materialized,
    entries: grid.cells.size,
    bytes: grid.cells.bytes,
    cap: PRIME_MAX_CELLS,
  });
});
