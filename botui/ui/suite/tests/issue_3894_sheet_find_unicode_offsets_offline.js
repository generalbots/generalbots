#!/usr/bin/env node
"use strict";

/*
 * #3894 — case-insensitive Find/Replace must report offsets in the original
 * cell text. Folding a dotted capital İ can expand one code point into two
 * (i + combining dot), so offsets collected from a lowercased copy used to
 * shift left and the slice deleted a neighbouring character: "İstanbul Blue!"
 * became "İstanbul BGreen". The shipped core now matches the escaped literal
 * in the original string, so every span is a real substring of the cell.
 *
 * Covers: the three failing strings from the issue, both Replace and Replace
 * All, multiple matches, regex punctuation as literal text, composed and
 * decomposed accents, emoji neighbours, en-US/pt-BR/tr-TR text and one Undo
 * restoring the exact original strings.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3894_sheet_find_unicode_offsets_offline.js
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

function clone(value) {
  return JSON.parse(JSON.stringify(value));
}

function boot(cells) {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  var ctx = sandbox.context;
  var writes = [];

  var body = doc.createElement("div");
  body.id = "window-body-sheet-a";
  body.isConnected = true;
  doc.body.appendChild(body);

  var book = { id: "sheet-a", worksheets: [{ name: "Janeiro", data: cells }] };
  var grid = {
    cells: new Map(),
    selectedRow: 0,
    selectedCol: 0,
    lastRenderedRange: null,
    selectCell: function (row, col) { this.selectedRow = row; this.selectedCol = col; return this; },
    requestRange: function () { return this; },
  };
  Object.keys(cells).forEach(function (key) {
    grid.cells.set(key, clone(cells[key]));
  });
  var inst = {
    windowId: "sheet-a",
    body: body,
    sheetId: "sheet-a",
    loadedSheet: book,
    worksheetIndex: 0,
    grid: grid,
  };
  ctx.__SHEET_INSTANCES__ = { "sheet-a": inst };
  ctx.__LOADED_SHEET = book;
  ctx.SheetDefaults = {
    getActiveSheetInstance: function () { return inst; },
    getSheetInstance: function (id) { return id === "sheet-a" ? inst : null; },
  };
  ctx.SheetAdvanced = {
    setRange: function (row, col) { inst.grid.selectCell(row, col); },
  };
  ctx.SheetAPI = {
    updateCell: function (ref, value) {
      writes.push({ ref: ref, value: value });
      return Promise.resolve({ success: true });
    },
  };
  ctx.confirm = function () { return true; };

  var pending = null;
  var snapshots = [];
  function snapshot(keys) {
    var out = {};
    keys.forEach(function (key) {
      var cell = grid.cells.get(key);
      out[key] = cell ? clone(cell) : undefined;
    });
    return out;
  }
  var undo = {
    beforeBulk: function (label, keys) { pending = { label: label, keys: keys, old: snapshot(keys) }; },
    recordBulk: function () {
      if (pending) snapshots.push({ old: pending.old });
      pending = null;
    },
    cancelBulk: function () { pending = null; },
    undo: function () {
      var entry = snapshots.pop();
      if (!entry) return false;
      Object.keys(entry.old).forEach(function (key) {
        if (entry.old[key] === undefined) grid.cells.delete(key);
        else grid.cells.set(key, clone(entry.old[key]));
      });
      return true;
    },
  };
  ctx.SheetUndo = undo;

  load(CORE, sandbox);

  var core = ctx.GBSheetFindCore;
  return {
    core: core,
    inst: inst,
    grid: grid,
    writes: writes,
    undo: undo,
    snapshots: snapshots,
    values: function () {
      var out = {};
      grid.cells.forEach(function (cell, key) { out[key] = cell.value; });
      return out;
    },
  };
}

// Returns the collected spans for one cell value.
function spansOf(value, needle, matchCase) {
  var app = boot({ "0,0": { value: value } });
  app.core.options.matchCase = !!matchCase;
  app.core.state.query = { value: needle };
  return app.core.collect(app.inst).map(function (match) {
    return { start: match.start, end: match.end, slice: value.slice(match.start, match.end) };
  });
}

function replaceAllValue(value, query, replacement, matchCase) {
  var app = boot({ "0,0": { value: value } });
  app.core.options.matchCase = !!matchCase;
  app.core.state.query = { value: query };
  app.core.state.replacement = { value: replacement };
  return app.core.replaceAll().then(function () {
    return app.values()["0,0"];
  });
}

test("#3894: spans are original-string offsets when İ precedes the match", function () {
  var cases = [
    { text: "İstanbul Blue!", start: 9, end: 13 },
    { text: "İBlueX", start: 1, end: 5 },
    { text: "Blue!", start: 0, end: 4 },
    { text: "😀 Blue 😀", start: 3, end: 7 },
    { text: "cafe\u0301 Blue", start: 6, end: 10 },
    { text: "café Blue", start: 5, end: 9 },
    { text: "Iğdır Blue", start: 6, end: 10 },
  ];
  cases.forEach(function (item) {
    var spans = spansOf(item.text, "Blue", false);
    assert(spans.length === 1, JSON.stringify(item.text) + " has one span; got " + spans.length);
    assert(spans[0].start === item.start && spans[0].end === item.end,
      JSON.stringify(item.text) + " span is " + item.start + ".." + item.end +
      "; got " + spans[0].start + ".." + spans[0].end);
    assert(spans[0].slice === "Blue",
      "the span is the real substring; got " + JSON.stringify(spans[0].slice));
  });
});

test("#3894: case-insensitive spans ignore an expanding İ outside the match", function () {
  var spans = spansOf("İstanbul blue!", "BLUE", false);
  assert(spans.length === 1 && spans[0].start === 9 && spans[0].end === 13,
    "a lower-case match keeps original offsets; got " + JSON.stringify(spans));
  assert(spans[0].slice === "blue", "the matched slice is the original text");
});

test("#3894: Replace All keeps every character around the match", function () {
  var cases = [
    { text: "Blue!", expected: "Green!" },
    { text: "İstanbul Blue!", expected: "İstanbul Green!" },
    { text: "İBlueX", expected: "İGreenX" },
    { text: "Blue İBlueX Blue!", expected: "Green İGreenX Green!" },
    { text: "İstanbul blue! İBLUE!", expected: "İstanbul Green! İGreen!" },
    { text: "😀 Blue 😀", expected: "😀 Green 😀" },
    { text: "café Blue", expected: "café Green" },
    { text: "cafe\u0301 Blue", expected: "cafe\u0301 Green" },
    { text: "ação Blue", expected: "ação Green" },
    { text: "Iğdır Blue", expected: "Iğdır Green" },
    { text: "Straße Blue", expected: "Straße Green" },
  ];
  return cases.reduce(function (chain, item) {
    return chain.then(function () {
      return replaceAllValue(item.text, "Blue", "Green", false).then(function (after) {
        assert(after === item.expected,
          JSON.stringify(item.text) + " -> " + JSON.stringify(item.expected) +
          "; got " + JSON.stringify(after));
      });
    });
  }, Promise.resolve());
});

test("#3894: regex punctuation in the query is literal text", function () {
  return replaceAllValue("a.b.c Blue (x)", ".", "-", false).then(function (after) {
    assert(after === "a-b-c Blue (x)", "dots are replaced literally; got " + JSON.stringify(after));
    return replaceAllValue("a.b.c Blue (x)", "(x)", "[y]", false);
  }).then(function (after) {
    assert(after === "a.b.c Blue [y]", "parentheses are literal; got " + JSON.stringify(after));
    return replaceAllValue("a.b*c $& Blue", "*", "+", false);
  }).then(function (after) {
    assert(after === "a.b+c $& Blue", "an asterisk is one literal character; got " + JSON.stringify(after));
  });
});

test("#3894: matchCase still only replaces the exact spelling", function () {
  return replaceAllValue("Blue blue BLUE", "Blue", "Green", true).then(function (after) {
    assert(after === "Green blue BLUE", "matchCase leaves the other spellings; got " + JSON.stringify(after));
    return replaceAllValue("Blue blue BLUE", "Blue", "Green", false);
  }).then(function (after) {
    assert(after === "Green Green Green", "case-insensitive replaces all three; got " + JSON.stringify(after));
  });
});

test("#3894: single Replace writes the original neighbours intact", function () {
  var app = boot({ "0,0": { value: "İstanbul Blue!" } });
  app.core.state.query = { value: "Blue" };
  app.core.state.replacement = { value: "Green" };
  assert(app.core.scan() === 1, "one match is found");
  assert(app.core.go(1) === true, "the match is selected");
  return app.core.replace().then(function (ok) {
    assert(ok === true, "the write is acknowledged");
    assert(app.writes.length === 1 && app.writes[0].ref === "A1", "A1 is written once");
    assert(app.writes[0].value === "İstanbul Green!",
      "the single write keeps İ, s, t, a, n, b, u, l and the bang; got " +
      JSON.stringify(app.writes[0].value));
  });
});

test("#3894: one Undo restores the exact original strings", function () {
  var originals = {
    "0,0": "İstanbul Blue!",
    "1,0": "İBlueX",
  };
  var app = boot({
    "0,0": { value: originals["0,0"] },
    "1,0": { value: originals["1,0"] },
  });
  app.core.state.query = { value: "Blue" };
  app.core.state.replacement = { value: "Green" };
  return app.core.replaceAll().then(function (ok) {
    assert(ok === true, "Replace All succeeds");
    assert(app.values()["0,0"] === "İstanbul Green!", "A1 is replaced");
    assert(app.values()["1,0"] === "İGreenX", "A2 is replaced");
    assert(app.snapshots.length === 1, "one bulk undo entry is recorded");
    assert(app.core.state.matches.length === 0, "the rescan finds no Blue left");
    assert(app.undo.undo() === true, "one Undo is applied");
    assert(app.values()["0,0"] === originals["0,0"],
      "Undo restores A1 exactly; got " + JSON.stringify(app.values()["0,0"]));
    assert(app.values()["1,0"] === originals["1,0"],
      "Undo restores A2 exactly; got " + JSON.stringify(app.values()["1,0"]));
  });
});
