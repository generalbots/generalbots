#!/usr/bin/env node
"use strict";

/*
 * #3893 — a delayed Replace All reply must stay with the workbook that started
 * the request.
 *
 * The sheet find core used to resolve the active instance again after the
 * SheetAPI promise settled, so switching to workbook B while A's reply was in
 * flight wrote A's replacement into B's visible cell cache. These tests run the
 * shipped core against two independent grid Maps:
 *   1. start Replace All on A, switch to B, resolve: A receives the write and B
 *      keeps its unrelated value (no cross-workbook cache write);
 *   2. the same with a multi-cell Replace All and out-of-order replies; undo is
 *      never recorded against B;
 *   3. if A's window is gone before the reply, the local continuation is
 *      discarded instead of falling back to the active grid.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3893_sheet_replace_all_owner_offline.js
 */

var h = require("./shared_ui_harness");

var assert = h.assert;
var test = h.test;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var CORE = "sheet/js/modules-sheet-advanced/20a_find_replace_core.js";

function settle(rounds) {
  var promise = Promise.resolve();
  for (var i = 0; i < (rounds || 40); i += 1) promise = promise.then(function () {});
  return promise;
}

function makeGrid(data) {
  var grid = {
    cells: new Map(),
    selectedRow: 0,
    selectedCol: 0,
    lastRenderedRange: null,
    selectCell: function (row, col) {
      this.selectedRow = row;
      this.selectedCol = col;
      return this;
    },
    requestRange: function () { return this; },
  };
  Object.keys(data).forEach(function (key) {
    grid.cells.set(key, Object.assign({}, data[key]));
  });
  return grid;
}

function bytes(grid) {
  var out = {};
  grid.cells.forEach(function (cell, key) {
    out[key] = { value: cell.value === undefined ? null : cell.value };
  });
  return JSON.stringify(out);
}

function boot(aCells, bCells) {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  var ctx = sandbox.context;
  var active = null;
  var requests = [];

  function body(id) {
    var node = doc.createElement("div");
    node.id = "window-body-" + id;
    node.dataset.windowId = id;
    node.isConnected = true;
    doc.body.appendChild(node);
    return node;
  }

  var bookA = { id: "sheet-a", worksheets: [{ name: "Janeiro", data: aCells }] };
  var bookB = { id: "sheet-b", worksheets: [{ name: "Fevereiro", data: bCells }] };
  var instA = {
    windowId: "sheet-a",
    body: body("sheet-a"),
    sheetId: "sheet-a",
    loadedSheet: bookA,
    worksheetIndex: 0,
    grid: makeGrid(aCells),
  };
  var instB = {
    windowId: "sheet-b",
    body: body("sheet-b"),
    sheetId: "sheet-b",
    loadedSheet: bookB,
    worksheetIndex: 0,
    grid: makeGrid(bCells),
  };
  active = instA;
  ctx.__SHEET_INSTANCES__ = { "sheet-a": instA, "sheet-b": instB };
  ctx.__SHEET_ACTIVE_WINDOW_ID__ = "sheet-a";
  ctx.__LOADED_SHEET = bookA;
  ctx.__SHEET_INITIAL_ID = "sheet-a";
  ctx.SheetDefaults = {
    getActiveSheetInstance: function () { return active; },
    getSheetInstance: function (id) { return (ctx.__SHEET_INSTANCES__ || {})[id] || null; },
    setActiveSheetInstance: function (inst) {
      active = inst;
      ctx.__SHEET_ACTIVE_WINDOW_ID__ = inst.windowId;
    },
  };
  ctx.SheetAdvanced = {
    setRange: function (row, col) { active.grid.selectCell(row, col); },
  };
  ctx.SheetAPI = {
    updateCell: function (ref, value, context) {
      var settleReply = null;
      var promise = new Promise(function (resolve) { settleReply = resolve; });
      requests.push({ ref: ref, value: value, context: context, resolve: settleReply });
      return promise;
    },
  };
  var undo = {
    before: 0,
    recorded: 0,
    cancelled: 0,
    beforeBulk: function () { this.before += 1; },
    recordBulk: function () { this.recorded += 1; },
    cancelBulk: function () { this.cancelled += 1; },
  };
  ctx.SheetUndo = undo;
  ctx.confirm = function () { return true; };
  ctx.GBModal = { confirm: function () { return Promise.resolve(true); } };

  load(CORE, sandbox);

  var core = ctx.GBSheetFindCore;
  core.state.query = { value: "Blue" };
  core.state.replacement = { value: "Green" };

  return {
    ctx: ctx,
    core: core,
    instA: instA,
    instB: instB,
    gridA: instA.grid,
    gridB: instB.grid,
    requests: requests,
    undo: undo,
    switchToB: function () { ctx.SheetDefaults.setActiveSheetInstance(instB); },
    closeA: function () {
      instA.body.isConnected = false;
      delete ctx.__SHEET_INSTANCES__["sheet-a"];
      ctx.SheetDefaults.setActiveSheetInstance(instB);
    },
    bytesA: function () { return bytes(instA.grid); },
    bytesB: function () { return bytes(instB.grid); },
    resolveAll: function () {
      requests.forEach(function (request) { request.resolve({ success: true }); });
    },
  };
}

test("#3893: Replace All stays bound to A when the author switches to B", function () {
  var app = boot({ "0,0": { value: "Blue" } }, { "0,0": { value: "Orange" } });
  var beforeB = app.bytesB();
  var running = app.core.replaceAll();

  assert(app.requests.length === 1, "one cell is written; got " + app.requests.length);
  assert(app.requests[0].context === app.instA,
    "the request carries workbook A, not the late active workbook");
  assert(app.requests[0].ref === "A1" && app.requests[0].value === "Green",
    "the request targets A1 with the replacement; got " +
    app.requests[0].ref + "=" + app.requests[0].value);
  assert(app.undo.before === 1, "the bulk undo is opened while A is active");

  app.switchToB();
  app.resolveAll();

  return settle().then(function () {
    assert(app.gridA.cells.get("0,0").value === "Green",
      "A receives the replacement in its own visible cache; got " + app.gridA.cells.get("0,0").value);
    assert(app.gridB.cells.get("0,0").value === "Orange",
      "B keeps its unrelated value; got " + app.gridB.cells.get("0,0").value);
    assert(app.bytesB() === beforeB, "B's cell cache is byte-for-byte unchanged");
    assert(app.requests.every(function (request) { return request.context === app.instA; }),
      "no request was rebound to B");
    assert(app.undo.recorded === 0 && app.undo.cancelled === 1,
      "undo is not recorded from B; recorded=" + app.undo.recorded + " cancelled=" + app.undo.cancelled);
    return running;
  }).then(function (result) {
    assert(result === true, "the operation still reports success");
  });
});

test("#3893: multi-cell Replace All with out-of-order replies keeps A and B apart", function () {
  var app = boot(
    { "0,0": { value: "Blue" }, "1,0": { value: "Blue" } },
    { "0,0": { value: "Orange" } }
  );
  var beforeB = app.bytesB();
  var running = app.core.replaceAll();

  return settle(5).then(function () {
    assert(app.requests.length === 2, "both matching cells are written; got " + app.requests.length);
    assert(app.requests.every(function (request) { return request.context === app.instA; }),
      "every batched request is bound to A");

    app.switchToB();
    // Resolve the second request before the first: reply order must not matter.
    app.requests[1].resolve({ success: true });
    app.requests[0].resolve({ success: true });

    return settle().then(function () {
      assert(app.gridA.cells.get("0,0").value === "Green", "A1 in A is replaced");
      assert(app.gridA.cells.get("1,0").value === "Green", "A2 in A is replaced");
      assert(app.gridB.cells.get("0,0").value === "Orange", "B is untouched");
      assert(app.bytesB() === beforeB, "B's cache is byte-for-byte unchanged");
      assert(app.undo.recorded === 0 && app.undo.cancelled === 1,
        "the bulk undo entry is dropped, never captured from B; recorded=" +
        app.undo.recorded + " cancelled=" + app.undo.cancelled);
      return running;
    }).then(function (result) {
      assert(result === true, "the operation still reports success");
    });
  });
});

test("#3893: a reply for a closed A is discarded instead of landing on B", function () {
  var app = boot({ "0,0": { value: "Blue" } }, { "0,0": { value: "Orange" } });
  var beforeA = app.bytesA();
  var beforeB = app.bytesB();
  var running = app.core.replaceAll();

  assert(app.requests.length === 1, "the request started while A was active");
  app.closeA();
  app.resolveAll();

  return settle().then(function () {
    assert(app.bytesA() === beforeA, "the closed workbook's detached cache is left alone");
    assert(app.bytesB() === beforeB, "the newly active workbook receives nothing");
    assert(app.gridB.cells.get("0,0").value === "Orange", "B still holds Orange");
    assert(app.undo.recorded === 0, "no undo entry is captured from B");
    return running;
  }).then(function (result) {
    assert(result === true, "the request itself completed and was discarded safely");
  });
});

h.finish();
