"use strict";
/*
 * #3210 — the sheet keys undo by stable cell anchor, not by position.
 *
 * Every assertion here runs the shipped modules (js/collab-undo.js,
 * js/collab-anchors.js, sheet/js/modules-sheet-advanced/04_undo_anchors.js and
 * 04_undo.js) in a stubbed window: a grid, the sheet API that records the
 * writes the transport would receive, and the two pieces of app state a
 * worksheet/document switch changes (SheetDefaults.WORKSHEET_INDEX, the open
 * document id).
 */

var h = require("./00_harness");

var ANCHORED_UNDO = "botui/ui/suite/sheet/js/modules-sheet-advanced/04_undo_anchors.js";
// loadModules() resolves inside botui/ui/suite, readRepo() from the repo root.
var MOD_ANCHORED_UNDO = "sheet/js/modules-sheet-advanced/04_undo_anchors.js";
var MOD_SHEET_UNDO = "sheet/js/modules-sheet-advanced/04_undo.js";
var SHEET_UNDO = "botui/ui/suite/sheet/js/modules-sheet-advanced/04_undo.js";
var SHEET_KEYS = "botui/ui/suite/sheet/js/modules-sheet-advanced/04a_undo_keys.js";
var SHEET_TABS = "botui/ui/suite/sheet/js/modules-sheet-advanced/06_tabs.js";
var SHEET_VERSION = "botui/ui/suite/sheet/js/constants/04b_collab_version.js";
var SHEET_HTML = "botui/ui/suite/sheet/sheet.html";
var LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

var MOD_SHEET_KEYS = "sheet/js/modules-sheet-advanced/04a_undo_keys.js";

/** A thenable whose callbacks run synchronously, so the harness stays sync. */
function settled(value) {
  var handle = {
    then: function (cb) { cb(value); return handle; },
    catch: function () { return handle; },
  };
  return handle;
}

/** Boots the real modules against a fake grid + recording transport. */
function boot(state) {
  var writes = [];
  var stored = {};
  var timers = [];
  var grid = {
    cells: new Map(),
    lastRenderedRange: null,
    bodyInner: null,
    requestRange: function () {},
  };
  var sandbox = {
    console: console,
    Promise: Promise,
    Map: Map,
    setTimeout: function (fn) { timers.push(fn); return timers.length; },
    clearTimeout: function () {},
    document: {
      getElementById: function () { return null; },
      createElement: function () { return { style: {}, setAttribute: function () {}, appendChild: function () {} }; },
      body: { appendChild: function () {}, querySelector: function () { return null; } },
      addEventListener: function () {},
      readyState: "complete",
      __saUndoKeysBound: false,
    },
    addEventListener: function () {},
    localStorage: {
      getItem: function (key) { return Object.prototype.hasOwnProperty.call(stored, key) ? stored[key] : null; },
      setItem: function (key, value) { stored[key] = String(value); },
    },
    gbLogError: function () {},
    GBCollab: { getUser: function () { return { id: "alice" }; } },
    SheetDefaults: {
      WORKSHEET_INDEX: state.ws,
      currentSheetId: function () { return state.doc; },
    },
    SheetVirtualGrid: grid,
    SheetAPI: {
      updateCell: function (ref, value) {
        writes.push({ doc: state.doc, worksheet: state.ws, ref: ref, value: value });
        return settled({ ok: true });
      },
    },
  };
  sandbox.window = sandbox;
  h.loadModules(
    ["js/collab-undo.js", "js/collab-anchors.js", MOD_ANCHORED_UNDO, MOD_SHEET_UNDO, MOD_SHEET_KEYS],
    sandbox
  );
  return {
    box: sandbox,
    writes: writes,
    stored: stored,
    drain: function () {
      while (timers.length) timers.shift()();
    },
  };
}

function editB2(run) {
  run.box.SheetVirtualGrid.cells.set("1,1", { value: "mine" });
  run.box.SheetUndo.pushEntry(
    "Edit",
    { "1,1": { value: "", formula: "" } },
    { "1,1": { value: "mine", formula: "" } }
  );
}

h.test("#3210 an undo for another worksheet is refused, whichever value sits there", function () {
  // The tab click rehydrates the grid from another worksheet: the inverse must
  // not be retargeted at it, even when its B2 happens to hold the same text.
  ["", "mine", "peer value"].forEach(function (neighbour) {
    var state = { doc: "sheet-1", ws: 0 };
    var run = boot(state);
    editB2(run);

    state.ws = 1;
    run.box.SheetDefaults.WORKSHEET_INDEX = 1;
    run.box.SheetVirtualGrid.cells = new Map([["1,1", { value: neighbour }]]);

    h.assert(run.box.SheetUndo.undo() === false, "undo must refuse across worksheets");
    h.assertEqual(run.writes.length, 0, "no write reaches the transport for <" + neighbour + ">");
    h.assertEqual(run.box.SheetVirtualGrid.cells.get("1,1").value, neighbour,
      "the visible worksheet keeps its value");
    h.assert(run.box.SheetUndo.canUndo(), "the entry stays available for its own worksheet");
  });
});

h.test("#3210 a worksheet inserted before the edit moves the undo with the cell", function () {
  var state = { doc: "sheet-1", ws: 0 };
  var run = boot(state);
  editB2(run);

  run.box.SheetAnchors.shift("insertSpace", 0);   // the tab bar inserted a sheet
  state.ws = 1;
  run.box.SheetDefaults.WORKSHEET_INDEX = 1;      // the edit now lives on index 1

  h.assert(run.box.SheetUndo.undo() === true, "the step is still undoable, on its new index");
  h.assertEqual(run.writes.length, 1, "exactly one inverse write");
  h.assertEqual(run.writes[0].worksheet, 1, "the write follows the cell, not the old index");
  h.assertEqual(run.writes[0].ref, "B2", "same cell reference");
});

h.test("#3210 an undo for a closed document is dropped, never retargeted", function () {
  var state = { doc: "doc-A", ws: 0 };
  var run = boot(state);
  editB2(run);

  state.doc = "doc-B";
  run.box.SheetVirtualGrid.cells = new Map([["1,1", { value: "mine" }]]);

  h.assert(run.box.SheetUndo.undo() === false, "doc-B has nothing to undo");
  h.assertEqual(run.writes.length, 0, "nothing is written into the other document");
  h.assertEqual(run.box.SheetVirtualGrid.cells.get("1,1").value, "mine", "doc-B keeps its value");
  h.assert(!run.box.SheetUndo.canUndo(), "doc-A history is not offered on doc-B");
});

h.test("#3210 a peer overwriting the anchored cell refuses the undo with zero writes", function () {
  var state = { doc: "sheet-1", ws: 0 };
  var run = boot(state);
  editB2(run);

  // What 04b_collab_version.applyRemote does with an inbound cell_update.
  var anchor = run.box.SheetAnchors.lookup("1,1");
  h.assert(anchor !== null, "the edited cell has an anchor");
  run.box.SheetVirtualGrid.cells.set("1,1", { value: "bob wins" });
  run.box.GBUndoEngine.observeRemote(anchor, { actor: "bob", clock: 99, value: "bob wins" });

  h.assert(run.box.SheetUndo.undo() === false, "undo is refused while the peer wins");
  h.assertEqual(run.writes.length, 0, "no blind write reached the transport");
  h.assertEqual(run.box.SheetVirtualGrid.cells.get("1,1").value, "bob wins", "the peer value survives");
});

h.test("#3210 a deleted worksheet orphans its undo entry instead of reviving it", function () {
  var state = { doc: "sheet-1", ws: 1 };
  var run = boot(state);
  editB2(run);

  run.box.SheetAnchors.shift("deleteSpace", 1);   // the tab bar deleted that sheet
  state.ws = 0;
  run.box.SheetDefaults.WORKSHEET_INDEX = 0;

  h.assert(run.box.SheetUndo.undo() === false, "there is nothing left to revert");
  h.assertEqual(run.writes.length, 0, "the deleted cell is not recreated on another sheet");
});

h.test("#3210 anchors are bound to the document and persisted for a reload", function () {
  var state = { doc: "sheet-1", ws: 0 };
  var run = boot(state);
  editB2(run);
  h.assert(run.box.SheetAnchors.persist(), "anchors save for the open document");
  h.assert(Object.prototype.hasOwnProperty.call(run.stored, "gb-undo-anchors:sheet-1"),
    "the registry is stored per document");
  h.assert(!Object.prototype.hasOwnProperty.call(run.stored, "gb-undo-anchors:doc-B"),
    "nothing is written for another document");
});

h.test("#3210 the recorded edit path (SheetAPI.updateCell) is anchored end to end", function () {
  var state = { doc: "sheet-1", ws: 0 };
  var run = boot(state);
  run.drain();                                   // wireUndo(): install the recorder

  // What the grid editor does: write the cell, then call the API.
  var cells = run.box.SheetVirtualGrid.cells;
  run.box.SheetAPI.updateCell("B2", "typed by alice");
  cells.set("1,1", { value: "typed by alice" });
  h.assert(run.box.SheetUndo.canUndo(), "the edit became an undo step");
  h.assert(run.box.SheetAnchors.lookup("1,1") !== null, "the step's cell is anchored");

  state.ws = 1;
  run.box.SheetDefaults.WORKSHEET_INDEX = 1;
  run.box.SheetVirtualGrid.cells = new Map([["1,1", { value: "bob on sheet 2" }]]);
  var before = run.writes.length;

  h.assert(run.box.SheetUndo.undo() === false, "the inverse is refused on the visible sheet");
  h.assertEqual(run.writes.length, before, "the editor's own write is the last one sent");
  h.assertEqual(run.box.SheetVirtualGrid.cells.get("1,1").value, "bob on sheet 2",
    "the peer's cell on the visible sheet is untouched");
});

h.staticTest("#3210 the sheet loads the anchored undo module before the history module", function () {
  var html = h.readRepo(SHEET_HTML);
  var anchorsAt = html.indexOf("/suite/sheet/js/modules-sheet-advanced/04_undo_anchors.js");
  var undoAt = html.indexOf("/suite/sheet/js/modules-sheet-advanced/04_undo.js");
  h.assert(anchorsAt !== -1, "the anchor module is loaded");
  h.assert(undoAt !== -1, "the history module is loaded");
  h.assert(anchorsAt < undoAt, "anchors load before the module that consumes them");
});

h.staticTest("#3210 the history module keys cells by anchor and refuses foreign cells", function () {
  var source = h.readRepo(SHEET_UNDO);
  h.assert(source.indexOf("window.SheetAnchors.adapters") !== -1, "adapters resolve anchor -> cell");
  h.assert(source.indexOf("cellAnchors(newSnap)") !== -1, "every entry stamps its cells");
  h.assert(source.indexOf("key: anchor === undefined ? key : anchor,") !== -1,
    "the engine key is the anchor, not the position");
  h.assert(source.indexOf("function blockedReason(entry)") !== -1, "foreign cells are detected");
  h.assert(source.indexOf("function bindDocument()") !== -1, "history is scoped to the open document");
});

h.staticTest("#3210 peer ops are observed under the same anchor the entry used", function () {
  h.assert(h.readRepo(SHEET_VERSION).indexOf("window.SheetAnchors.lookup(key)") !== -1,
    "applyRemote translates the position to the cell anchor");
  h.assert(h.readRepo(SHEET_TABS).indexOf("anchors.shift(kind, index)") !== -1,
    "worksheet add/delete shifts the registry through the sheet module");
  h.assert(h.readRepo(SHEET_KEYS).indexOf("function wrapUpdateCell()") !== -1,
    "the edit recorder lives with the other entry points");
});

h.staticTest("#3210 every locale explains a cross-worksheet or deleted-cell refusal", function () {
  LOCALES.forEach(function (loc) {
    var catalog = h.readRepo("botlib/locales/" + loc + "/ui-apps-runtime.ftl");
    ["collab-undo-other-worksheet", "collab-undo-cell-gone"].forEach(function (key) {
      h.assert(new RegExp("^" + key + "\\s*=\\s*\\S", "m").test(catalog),
        loc + " must define " + key);
    });
  });
});

module.exports = {};
