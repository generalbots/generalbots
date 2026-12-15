#!/usr/bin/env node
"use strict";

/*
 * #3901 — Replace All may only mark a cell changed when the writer
 * acknowledged and applied that write. Two refusals used to look like
 * success: the version guard answers `{ok:false, stale:true}` and a local
 * validation refusal resolves `null`. Both left the replacement painted in
 * the grid and counted as replaced.
 *
 * Runs the shipped core (20a_find_replace_core.js) over a real Map grid:
 *   1. a stale A2 keeps Blue, A1/A3 commit, the summary counts 2 replaced and
 *      1 rejected, undo records only the real edits, the command reports false;
 *   2. the same for a validation refusal (null) on A2;
 *   3. when every write is refused nothing is painted, the summary says 0
 *      replaced, and the bulk undo entry is cancelled;
 *   4. an offline (`queued`) write stays visible as pending, never replaced;
 *   5. single Replace reports the refusal and keeps the old value.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3901_sheet_replace_all_outcomes_offline.js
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
    selectCell: function (row, col) { this.selectedRow = row; this.selectedCol = col; return this; },
    requestRange: function () { return this; },
  };
  Object.keys(data).forEach(function (key) {
    grid.cells.set(key, Object.assign({}, data[key]));
  });
  return grid;
}

function values(grid) {
  var out = {};
  grid.cells.forEach(function (cell, key) { out[key] = cell.value; });
  return out;
}

function boot(cells) {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  var ctx = sandbox.context;
  var requests = [];

  var body = doc.createElement("div");
  body.id = "window-body-sheet-a";
  body.isConnected = true;
  doc.body.appendChild(body);

  var book = { id: "sheet-a", worksheets: [{ name: "Janeiro", data: cells }] };
  var inst = {
    windowId: "sheet-a",
    body: body,
    sheetId: "sheet-a",
    loadedSheet: book,
    worksheetIndex: 0,
    grid: makeGrid(cells),
  };
  ctx.__SHEET_INSTANCES__ = { "sheet-a": inst };
  ctx.__SHEET_ACTIVE_WINDOW_ID__ = "sheet-a";
  ctx.__LOADED_SHEET = book;
  ctx.__SHEET_INITIAL_ID = "sheet-a";
  ctx.SheetDefaults = {
    getActiveSheetInstance: function () { return inst; },
    getSheetInstance: function (id) { return id === "sheet-a" ? inst : null; },
  };
  ctx.SheetAdvanced = {
    setRange: function (row, col) { inst.grid.selectCell(row, col); },
  };
  ctx.SheetAPI = {
    updateCell: function (ref, value, context) {
      var resolveReply = null;
      var promise = new Promise(function (resolve) { resolveReply = resolve; });
      requests.push({ ref: ref, value: value, context: context, resolve: resolveReply });
      return promise;
    },
  };
  var undo = {
    before: 0, recorded: 0, cancelled: 0,
    beforeBulk: function () { this.before += 1; },
    recordBulk: function () { this.recorded += 1; },
    cancelBulk: function () { this.cancelled += 1; },
  };
  ctx.SheetUndo = undo;
  ctx.confirm = function () { return true; };
  ctx.GBModal = { confirm: function () { return Promise.resolve(true); } };
  ctx.gbT = function (key, fallback, params) {
    var text = fallback == null ? key : fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.replace(new RegExp("\\{\\$?" + name + "\\}", "g"), String(params[name]));
    });
    return text;
  };

  load(CORE, sandbox);

  var core = ctx.GBSheetFindCore;
  core.state.query = { value: "Blue" };
  core.state.replacement = { value: "Green" };

  return {
    core: core,
    grid: inst.grid,
    requests: requests,
    undo: undo,
    status: function () { return String(core.state.statusText || ""); },
    reply: function (ref, result) {
      var request = requests.filter(function (item) { return item.ref === ref; })[0];
      assert(request, "an updateCell request targets " + ref);
      request.resolve(result);
    },
    replyAll: function (result) {
      requests.forEach(function (request) { request.resolve(result); });
    },
  };
}

function afterConfirm(fn) {
  return settle(5).then(fn);
}

var A1_A3 = { "0,0": { value: "Blue" }, "1,0": { value: "Blue" }, "2,0": { value: "Blue" } };

test("#3901: a stale write keeps its old value and is counted as rejected", function () {
  var app = boot(A1_A3);
  var running = app.core.replaceAll();

  return afterConfirm(function () {
    assert(app.requests.length === 3, "three cells are written; got " + app.requests.length);
    app.reply("A1", { success: true, seq: 1 });
    app.reply("A2", {
      ok: false, stale: true, code: "sheet_write_stale",
      error: "This cell changed after you last synced",
      conflict: { seq: 7, value: "Blue" },
    });
    app.reply("A3", { success: true, seq: 2 });

    return settle().then(function () {
      var shown = values(app.grid);
      assert(shown["0,0"] === "Green", "A1 is applied; got " + shown["0,0"]);
      assert(shown["1,0"] === "Blue", "the stale A2 keeps its old value; got " + shown["1,0"]);
      assert(shown["2,0"] === "Green", "A3 is applied; got " + shown["2,0"]);
      assert(app.status().indexOf("Replaced 2 occurrences") >= 0,
        "the summary counts only the applied writes; got " + app.status());
      assert(app.status().indexOf("1 cell(s) rejected") >= 0,
        "the summary names the rejection; got " + app.status());
      assert(app.undo.before === 1 && app.undo.recorded === 1 && app.undo.cancelled === 0,
        "undo records the real edits; before=" + app.undo.before +
        " recorded=" + app.undo.recorded + " cancelled=" + app.undo.cancelled);
      return running;
    }).then(function (result) {
      assert(result === false, "a partial refusal must not report success");
    });
  });
});

test("#3901: a locally refused write (null) is restored and rejected", function () {
  var app = boot(A1_A3);
  var running = app.core.replaceAll();

  return afterConfirm(function () {
    assert(app.requests.length === 3, "three cells are written; got " + app.requests.length);
    app.reply("A1", { success: true }); app.reply("A2", null); app.reply("A3", { success: true });

    return settle().then(function () {
      var shown = values(app.grid);
      assert(shown["0,0"] === "Green" && shown["2,0"] === "Green", "the valid neighbours are applied");
      assert(shown["1,0"] === "Blue", "the validation refusal never shows Green; got " + shown["1,0"]);
      assert(app.status().indexOf("Replaced 2 occurrences") >= 0,
        "the refused cell is not counted as replaced; got " + app.status());
      assert(app.status().indexOf("1 cell(s) rejected") >= 0,
        "the summary reports one rejection; got " + app.status());
      assert(app.undo.recorded === 1, "undo is recorded once for the applied edits");
      return running;
    }).then(function (result) {
      assert(result === false, "a validation refusal must not report success");
    });
  });
});

test("#3901: when every write is refused nothing is painted or replaced", function () {
  var app = boot(A1_A3);
  var running = app.core.replaceAll();

  return afterConfirm(function () {
    assert(app.requests.length === 3, "three cells are written; got " + app.requests.length);
    app.replyAll({ ok: false, error: "write refused" });

    return settle().then(function () {
      var shown = values(app.grid);
      assert(shown["0,0"] === "Blue" && shown["1,0"] === "Blue" && shown["2,0"] === "Blue",
        "no cell changed; got " + JSON.stringify(shown));
      assert(app.status().indexOf("Replaced 0 occurrences") >= 0,
        "nothing is reported as replaced; got " + app.status());
      assert(app.status().indexOf("3 cell(s) rejected") >= 0,
        "all three refusals are counted; got " + app.status());
      assert(app.undo.recorded === 0 && app.undo.cancelled === 1,
        "the bulk undo entry is cancelled; recorded=" + app.undo.recorded +
        " cancelled=" + app.undo.cancelled);
      return running;
    }).then(function (result) {
      assert(result === false, "an all-refused Replace All is not a success");
    });
  });
});

test("#3901: an offline write stays visible but counts as pending, not replaced", function () {
  var app = boot(A1_A3);
  var running = app.core.replaceAll();

  return afterConfirm(function () {
    assert(app.requests.length === 3, "three cells are written; got " + app.requests.length);
    app.reply("A1", { success: true });
    app.reply("A2", { ok: false, queued: true });
    app.reply("A3", { success: true });

    return settle().then(function () {
      assert(values(app.grid)["1,0"] === "Green", "the queued edit keeps its local intent visible");
      assert(app.status().indexOf("Replaced 2 occurrences") >= 0,
        "queued is not counted as replaced; got " + app.status());
      assert(app.status().indexOf("1 cell(s) waiting for network") >= 0,
        "the summary distinguishes the offline write; got " + app.status());
      return running;
    }).then(function (result) {
      assert(result === false, "no final success while a write is pending");
    });
  });
});

test("#3901: single Replace reports the refusal instead of marking the cell", function () {
  var app = boot({ "0,0": { value: "Blue" } });
  app.core.scan();
  assert(app.core.go(1) === true, "a match is selected");
  var running = app.core.replace("Green");
  var request = app.requests[0];
  assert(request && request.ref === "A1", "the selected cell is written");

  request.resolve({ ok: false, stale: true, error: "This cell changed after you last synced" });

  return settle().then(function () {
    assert(values(app.grid)["0,0"] === "Blue", "the stale single write keeps Blue");
    assert(app.status().indexOf("This cell changed") >= 0,
      "the rejection reason is surfaced; got " + app.status());
    return running;
  }).then(function (result) {
    assert(result === false, "single Replace reports the refusal");
  });
});

h.finish();
