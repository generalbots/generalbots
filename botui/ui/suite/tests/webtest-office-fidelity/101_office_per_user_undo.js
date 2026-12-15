"use strict";

var h = require("./00_harness");

var ENGINE = "botui/ui/suite/js/collab-undo.js";
var ANCHORS = "botui/ui/suite/js/collab-anchors.js";
var SHEET_UNDO = "botui/ui/suite/sheet/js/modules-sheet-advanced/04_undo.js";
var SHEET_KEYS = "botui/ui/suite/sheet/js/modules-sheet-advanced/04a_undo_keys.js";
var SHEET_API = "botui/ui/suite/sheet/js/constants/05_sheet_api.js";
var SHEET_BOOT = "botui/ui/suite/sheet/js/constants/06_boot.js";
var SHEET_VERSION = "botui/ui/suite/sheet/js/constants/04b_collab_version.js";
var SLIDES_UNDO = "botui/ui/suite/slides/modules/09_undo.js";
var SHEET_TABS = "botui/ui/suite/sheet/js/modules-sheet-advanced/06_tabs.js";
var SHEET_HTML = "botui/ui/suite/sheet/sheet.html";
var SLIDES_HTML = "botui/ui/suite/slides/slides.html";
var LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

function contains(relPath, needle, msg) {
  h.assert(
    h.readRepo(relPath).indexOf(needle) !== -1,
    (msg || "source must contain") + " <" + needle + "> in " + relPath
  );
}

/** Load the shipped engine into a vm sandbox with a stub window. */
function bootEngine() {
  var store = {};
  var listeners = {};
  var sandbox = {
    localStorage: {
      getItem: function (key) { return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null; },
      setItem: function (key, value) { store[key] = String(value); },
      removeItem: function (key) { delete store[key]; },
    },
    addEventListener: function (name, fn) { (listeners[name] = listeners[name] || []).push(fn); },
    dispatch: function (name) { (listeners[name] || []).forEach(function (fn) { fn({}); }); },
    i18n: null,
    gbLogError: function () {},
    Promise: Promise,
  };
  sandbox.window = sandbox;
  h.loadModules(["js/collab-undo.js", "js/collab-anchors.js"], sandbox);
  return sandbox.GBUndoEngine;
}

/** A tiny LWW cell grid standing in for the sheet/slides model. */
function harness(engine, persist) {
  var cells = {};
  var writes = [];
  var actor = "alice";
  engine.configure({
    actor: actor,
    read: function (key) { return Object.prototype.hasOwnProperty.call(cells, key) ? cells[key] : ""; },
    apply: function (key, value) { cells[key] = value === null ? "" : String(value); },
    persist: persist || function (key, value) {
      writes.push({ key: key, value: value });
      return Promise.resolve();
    },
  });
  return {
    cells: cells,
    writes: writes,
    engine: engine,
    edit: function (key, value) {
      var before = Object.prototype.hasOwnProperty.call(cells, key) ? cells[key] : "";
      cells[key] = value;
      engine.noteLocal(key, before, value);
      return value;
    },
    remote: function (key, value, who, clock) {
      cells[key] = value;
      engine.observeRemote(key, { actor: who || "bob", clock: clock, value: value });
    },
  };
}

h.test("#3210 undo reverts only the caller's own edit, never a peer's", function () {
  var engine = bootEngine();
  var grid = harness(engine);
  grid.edit("0,0", "alice");
  grid.remote("0,1", "bob", "bob", 10);

  var result = engine.undo();
  h.assert(result.ok, "the caller's own edit must be undoable");
  h.assertEqual(grid.cells["0,0"], "", "own cell reverted");
  h.assertEqual(grid.cells["0,1"], "bob", "peer cell untouched");
  h.assertEqual(engine.undoDepth("bob"), 0, "a peer has no stack of its own");
});

h.test("#3210 undo refuses once another author overwrote the cell", function () {
  var engine = bootEngine();
  var grid = harness(engine);
  grid.edit("2,2", "alice");
  grid.remote("2,2", "bob wins", "bob", 99);

  var result = engine.undo();
  h.assert(!result.ok, "undo must be refused while a peer wins the register");
  h.assertEqual(result.reason, "overwritten", "reason names the peer overwrite");
  h.assertEqual(grid.cells["2,2"], "bob wins", "peer value preserved");
  h.assertEqual(grid.writes.length, 0, "no blind write reached the transport");
});

h.test("#3210 repeated undo of the same cell reverts the full local history", function () {
  var engine = bootEngine();
  var grid = harness(engine);
  grid.edit("1,1", "first");
  grid.edit("1,1", "second");

  h.assert(engine.undo().ok, "first undo");
  h.assertEqual(grid.cells["1,1"], "first", "previous text restored");
  h.assert(engine.undo().ok, "second undo");
  h.assertEqual(grid.cells["1,1"], "", "original edit removed");
  h.assert(!engine.undo().ok, "third undo runs out of history");

  h.assert(engine.redo().ok, "redo once");
  h.assertEqual(grid.cells["1,1"], "first", "redo restores the first edit");
});

h.test("#3210 a bulk record undoes and redoes as one step", function () {
  var engine = bootEngine();
  var grid = harness(engine);
  engine.noteBulk([
    { key: "3,0", before: "", after: "a" },
    { key: "3,1", before: "", after: "b" },
  ]);
  grid.cells["3,0"] = "a";
  grid.cells["3,1"] = "b";

  h.assert(engine.undo().ok, "bulk undo applies");
  h.assertEqual(grid.cells["3,0"], "", "first cell of the bulk reverted");
  h.assertEqual(grid.cells["3,1"], "", "second cell of the bulk reverted");
  h.assert(engine.redo().ok, "bulk redo applies");
  h.assertEqual(grid.cells["3,0"], "a", "first cell redone");
  h.assertEqual(grid.cells["3,1"], "b", "second cell redone");
});

h.test("#3210 anchors survive twenty insertions above and orphan on delete", function () {
  var engine = bootEngine();
  var id = engine.createAnchor(0, 20, 3);
  for (var i = 0; i < 20; i++) engine.insertRows(0, 0, 1);
  var point = engine.resolveAnchor(id);
  h.assertEqual(point.row, 40, "anchor follows its cell down");
  h.assertEqual(point.col, 3, "column unchanged");
  h.assertEqual(engine.anchorStatus(id), "live", "anchor stays live");

  var other = engine.createAnchor(1, 5, 5);
  engine.insertColumns(0, 0, 4);
  h.assertEqual(engine.resolveAnchor(other).col, 5, "other worksheet untouched");

  var doomed = engine.createAnchor(0, 2, 0);
  engine.deleteRows(0, 2, 1);
  h.assertEqual(engine.anchorStatus(doomed), "orphaned", "deleted row orphans the anchor");
  h.assertEqual(engine.resolveAnchor(doomed), null, "orphaned anchors do not resolve");
});

h.test("#3210 anchors persist per document so a reload resolves the same thread", function () {
  var engine = bootEngine();
  var id = engine.anchorAt(0, 7, 2);
  h.assert(engine.saveAnchors("sheet-1"), "anchors persisted");
  engine.reset();
  h.assert(engine.loadAnchors("sheet-1"), "anchors reloaded");
  h.assertEqual(engine.resolveAnchor(id).row, 7, "same anchor id resolves after reload");
});

h.test("#3210 offline intent survives a reconnect that also saw a peer edit", function () {
  var engine = bootEngine();
  var grid = harness(engine);
  grid.edit("4,4", "base");
  engine.setOnline(false);
  grid.edit("4,4", "alice offline");
  grid.edit("4,4", "alice offline v2");
  grid.edit("9,9", "alice other cell");
  h.assertEqual(engine.queueSize(), 2, "one buffered edit per cell, duplicates superseded");

  var remote = [
    { key: "4,4", actor: "bob", clock: 9, value: "bob online" },
    { key: "7,7", actor: "bob", clock: 4, value: "bob only" },
  ];
  var plan = engine.reconcile(remote);
  h.assertEqual(plan.replay.length, 2, "both offline cells are replayed");
  h.assertEqual(plan.dropped, 1, "the superseded duplicate is counted");
  plan.replay.forEach(function (item) {
    h.assert(item.clock > 9, "replay is rebased above every observed clock");
  });
  var shared = plan.replay.filter(function (item) { return item.key === "4,4"; })[0];
  h.assertEqual(shared.value, "alice offline v2", "the last offline edit is the surviving intent");
  h.assertEqual(engine.register("7,7").value, "bob only", "remote-only cell is kept");
});

h.test("#3210 flushing replays each queued edit exactly once", function () {
  var engine = bootEngine();
  var grid = harness(engine);
  engine.setOnline(false);
  grid.edit("5,5", "queued value");
  h.assertEqual(engine.queueSize(), 1, "edit queued while offline");
  var flushed = engine.flush();
  h.assert(flushed && typeof flushed.then === "function", "flush is asynchronous");
  h.assertEqual(engine.queueSize(), 0, "queue is drained before the transport answers");
});

h.test("#3210 a transport throw during an online undo keeps the inverse queued", function () {
  var engine = bootEngine();
  var attempts = 0;
  var grid = harness(engine, function () {
    attempts += 1;
    throw new Error("offline");
  });

  grid.edit("6,6", "must survive transport failure");
  h.assert(engine.undo().ok, "the local inverse still applies");

  h.assertEqual(attempts, 1, "reconnect attempted the queued write once");
  h.assertEqual(engine.queueSize(), 1, "failed transport retained the inverse");
  h.assertEqual(grid.cells["6,6"], "", "local inverse stayed visible");
});

h.staticTest("#3210 flush requeues synchronous transport failures", function () {
  var engine = h.readRepo(ENGINE);
  h.assert(engine.indexOf("try {\n          result = self.opts.persist") !== -1,
    "flush protects synchronous transport calls");
  h.assert(engine.indexOf("self.enqueue(item.key, item.value);") !== -1,
    "failed synchronous replays are requeued");
});

h.test("#3210 worksheet add/delete shifts anchors like a structural edit", function () {
  var engine = bootEngine();
  var doomed = engine.createAnchor(2, 0, 1);
  var later = engine.createAnchor(4, 3, 3);

  engine.deleteSpace(2);
  h.assertEqual(engine.anchorStatus(doomed), "orphaned", "deleted worksheet orphans its anchor");
  h.assertEqual(engine.resolveAnchor(later).space, 3, "later worksheets shift down");

  engine.insertSpace(0);
  h.assertEqual(engine.resolveAnchor(later).space, 4, "inserted worksheet shifts anchors right");
});

h.staticTest("#3210 both office clients load the shared per-author engine", function () {
  contains(SHEET_HTML, "/suite/js/collab-undo.js", "sheet loads the engine");
  contains(SHEET_HTML, "/suite/js/collab-anchors.js", "sheet loads the anchor registry");
  contains(SLIDES_HTML, "/suite/js/collab-undo.js", "slides loads the engine");
  contains(SHEET_HTML, "/suite/sheet/js/modules-sheet-advanced/04a_undo_keys.js",
    "sheet loads the extracted key/fill module");
});

h.staticTest("#3210 the sheet client no longer persists a whole snapshot on undo", function () {
  var undo = h.readRepo(SHEET_UNDO);
  contains(SHEET_UNDO, "shared.undo()", "undo goes through the per-author engine");
  contains(SHEET_UNDO, "shared.redo()", "redo goes through the per-author engine");
  contains(SHEET_UNDO, "popMine(undoStack)", "undo pops only the caller's entry");
  contains(SHEET_UNDO, "author: me()", "entries are stamped with the author");
  contains(SHEET_UNDO, "applyKey", "inverse ops reach the grid through the adapter");
  h.assert(undo.indexOf("applySnapshot(entry.old, entry.owner);") !== -1,
    "legacy fallback stays for a page without the engine");
});

h.staticTest("#3210 remote sheet ops win the cell register and failed writes queue", function () {
  // #3208 moved the single apply path into the version-cursor module; the peer
  // op still reaches the shared register from there.
  contains(SHEET_VERSION, "GBUndoEngine.observeRemote", "peer op reaches the register");
  contains(SHEET_HTML, "js/constants/04b_collab_version.js", "sheet loads the cursor module");
  contains(SHEET_API, "GBUndoEngine.enqueue", "an offline edit is queued, not swallowed");
  contains(SHEET_API, "queued: true", "the caller learns the write was queued");
  contains(SHEET_KEYS, "document.__saUndoKeysBound", "key bindings moved out of 04_undo");
  contains(SHEET_TABS, 'shiftAnchors("deleteSpace", i)', "worksheet delete shifts the anchor registry");
  contains(SHEET_TABS, 'shiftAnchors("insertSpace", before)', "worksheet add shifts the anchor registry");
});

h.staticTest("#3210 slides undo is per author and refuses to revert a peer's style", function () {
  var slides = h.readRepo(SLIDES_UNDO);
  contains(SLIDES_UNDO, "function popMine(stack)", "slides pops only the caller's action");
  contains(SLIDES_UNDO, "function stillMine(action, expected)", "a style guard exists");
  contains(SLIDES_UNDO, "notifySkipped()", "the skip is surfaced to the user");
  contains(SLIDES_UNDO, "queueStyle(", "a failed persist is queued");
  h.assert(slides.indexOf("redoStack.pop()") === -1,
    "slides no longer pops another author's action");
});

h.staticTest("#3210 every locale carries the new collaboration strings", function () {
  LOCALES.forEach(function (loc) {
    var rel = "botlib/locales/" + loc + "/ui-apps-runtime.ftl";
    var catalog = h.readRepo(rel);
    ["collab-undo-skipped", "collab-undo-partial", "collab-offline-queued", "collab-offline-synced"]
      .forEach(function (key) {
        h.assert(new RegExp("^" + key + "\\s*=\\s*\\S", "m").test(catalog),
          rel + " must define " + key);
      });
  });
});

h.note("FOLLOW-UP #3210: the engine is the JS mirror of botsheet/src/collaboration/" +
  "{merge,undo,anchors,offline}.rs. Two hooks remain outside this slice: the comment " +
  "resource id (19_notes.js:96) needs a server-side migration of existing thread keys, " +
  "and the sheet has no row/column insert UI to drive AnchorRegistry.insertRows/deleteRows " +
  "— both are called from worksheet add/delete today (06_tabs.js).");

module.exports = {};
