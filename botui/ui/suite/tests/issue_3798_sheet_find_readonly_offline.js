#!/usr/bin/env node
"use strict";

/*
 * #3798 — Sheets Find must be read-only by default.
 *
 * Runs the shipped sheet find core and panel in the tiny DOM/VM harness:
 *   1. typing and Enter only select a hit; no SheetAPI write is issued and no
 *      cell byte changes;
 *   2. the legacy single Apply submit is gone; Replace and Replace all are two
 *      distinct controls with their own labels;
 *   3. Replace writes exactly the highlighted occurrence;
 *   4. Replace all asks for confirmation when several cells would change and
 *      Cancel leaves every value intact.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3798_sheet_find_readonly_offline.js
 */

var h = require("./shared_ui_harness");

var assert = h.assert;
var test = h.test;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var SHEET = {
  id: "sheet-3798",
  name: "QA",
  worksheets: [{
    name: "Sheet1",
    data: {
      "0,0": { value: "PENDING PENDING" },
      "6,1": { value: "PENDING" },
      "7,2": { value: "PENDING" },
      "8,3": { value: "PENDING", formula: "=A1" },
    },
  }],
};

function settle(rounds) {
  var promise = Promise.resolve();
  for (var i = 0; i < (rounds || 20); i += 1) promise = promise.then(function () {});
  return promise;
}

function boot() {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  var ctx = sandbox.context;
  var writes = [];
  var confirms = [];
  var confirmAnswer = false;
  var selected = null;

  var body = doc.createElement("div");
  body.id = "window-body-sheet-1";
  body.dataset.windowId = "sheet-1";
  body.isConnected = true;
  doc.body.appendChild(body);

  var grid = {
    cells: new Map(),
    selectedRow: 0,
    selectedCol: 0,
    lastRenderedRange: null,
    selectCell: function (row, col) {
      this.selectedRow = row;
      this.selectedCol = col;
      selected = { row: row, col: col };
      return this;
    },
    requestRange: function () { return this; },
  };
  Object.keys(SHEET.worksheets[0].data).forEach(function (key) {
    grid.cells.set(key, Object.assign({}, SHEET.worksheets[0].data[key]));
  });

  var inst = {
    windowId: "sheet-1",
    body: body,
    sheetId: SHEET.id,
    loadedSheet: SHEET,
    worksheetIndex: 0,
    grid: grid,
  };
  ctx.__SHEET_INSTANCES__ = { "sheet-1": inst };
  ctx.__SHEET_ACTIVE_WINDOW_ID__ = "sheet-1";
  ctx.__LOADED_SHEET = SHEET;
  ctx.__SHEET_INITIAL_ID = SHEET.id;
  ctx.SheetDefaults = {
    getActiveSheetInstance: function () { return inst; },
  };
  ctx.SheetAdvanced = {
    setRange: function (r1, c1) {
      grid.selectCell(r1, c1);
    },
  };
  ctx.SheetAPI = {
    updateCell: function (ref, value) {
      writes.push({ ref: ref, value: value });
      return Promise.resolve({ success: true });
    },
  };
  ctx.GBModal = {
    confirm: function (message) {
      confirms.push(String(message));
      return Promise.resolve(confirmAnswer);
    },
  };

  var form = doc.createElement("form");
  form.className = "ss-form";
  form.id = "find-replace-form";
  body.appendChild(form);

  load("sheet/js/modules-sheet-advanced/20a_find_replace_core.js", sandbox);
  load("sheet/js/modules-sheet-advanced/20c_find_replace_panel.js", sandbox);

  function bytes() {
    var out = {};
    grid.cells.forEach(function (cell, key) {
      out[key] = {
        value: cell.value === undefined ? null : cell.value,
        formula: cell.formula === undefined ? null : cell.formula,
      };
    });
    return JSON.stringify(out);
  }

  function fire(input, type, event) {
    var list = (input && input._listeners && input._listeners[type]) || [];
    list.forEach(function (handler) { handler(event || { type: type, target: input }); });
  }

  return {
    ctx: ctx,
    doc: doc,
    grid: grid,
    form: form,
    writes: writes,
    confirms: confirms,
    bytes: bytes,
    selected: function () { return selected; },
    answer: function (value) { confirmAnswer = value; },
    query: function () { return doc.getElementById("sheet-find-query"); },
    replacement: function () { return doc.getElementById("sheet-find-replacement"); },
    typeQuery: function (value) {
      var input = doc.getElementById("sheet-find-query");
      input.value = value;
      fire(input, "input");
    },
    typeReplacement: function (value) {
      doc.getElementById("sheet-find-replacement").value = value;
    },
    enter: function (shiftKey) {
      fire(doc.getElementById("sheet-find-query"), "keydown", {
        key: "Enter",
        shiftKey: !!shiftKey,
        preventDefault: function () {},
        stopPropagation: function () {},
      });
    },
    arrow: function (key) {
      fire(doc.getElementById("sheet-find-query"), "keydown", {
        key: key,
        preventDefault: function () {},
        stopPropagation: function () {},
      });
    },
    submit: function () {
      var handler = form._listeners.submit && form._listeners.submit[0];
      assert(handler, "the panel registered a submit handler");
      handler({
        target: form,
        preventDefault: function () {},
        stopPropagation: function () {},
      });
    },
    click: function (id) { doc.getElementById(id).click(); },
  };
}

test("#3798: find + Enter selects a match and changes no cell bytes", function () {
  var app = boot();
  var before = app.bytes();
  app.typeQuery("PENDING");
  assert(app.writes.length === 0, "typing must not write; writes=" + JSON.stringify(app.writes));
  assert(app.bytes() === before, "typing must not change any cell byte");

  app.enter();
  assert(app.selected() && app.selected().row === 0 && app.selected().col === 0,
    "Enter selects the first match A1; got " + JSON.stringify(app.selected()));
  assert(app.writes.length === 0, "Enter must not write; writes=" + JSON.stringify(app.writes));
  assert(app.bytes() === before, "Enter must not change any cell byte");

  app.enter();
  assert(app.selected() && app.selected().row === 0 && app.selected().col === 0,
    "the second occurrence in A1 is still a read-only selection; got " + JSON.stringify(app.selected()));
  app.enter();
  assert(app.selected() && app.selected().row === 6 && app.selected().col === 1,
    "the next Enter selects B7; got " + JSON.stringify(app.selected()));
  app.arrow("ArrowUp");
  assert(app.selected() && app.selected().row === 0 && app.selected().col === 0,
    "ArrowUp returns to A1 without writing; got " + JSON.stringify(app.selected()));
  app.submit();
  assert(app.selected() && app.selected().row === 6 && app.selected().col === 1,
    "a default form submit only advances the match; got " + JSON.stringify(app.selected()));
  assert(app.writes.length === 0, "navigation still writes nothing");
  assert(app.bytes() === before, "navigation still preserves every cell byte");
});

test("#3798: the single Apply submit is replaced by separate Replace controls", function () {
  var app = boot();
  var form = app.form;
  var one = app.doc.getElementById("sheet-find-replace-one");
  var all = app.doc.getElementById("sheet-find-replace-all");
  assert(one && all, "Replace and Replace all are present");
  assert(one !== all, "Replace and Replace all are distinct controls");
  assert(one.textContent !== all.textContent, "the controls have different labels");
  assert(one.textContent === "Replace", "Replace label; got " + one.textContent);
  assert(all.textContent === "Replace all", "Replace all label; got " + all.textContent);
  assert(app.doc.getElementById("apply") === null, "no Apply control remains");
  assert(form.getAttribute("hx-post") === null, "the form no longer posts to the mutation endpoint");
  assert(form._listeners.submit && form._listeners.submit.length === 1,
    "the form has an explicit submit handler that only navigates");
});

test("#3798: Replace applies only the highlighted occurrence", function () {
  var app = boot();
  var before = app.bytes();
  app.typeQuery("PENDING");
  app.enter();
  app.typeReplacement("PAID");
  app.click("sheet-find-replace-one");
  return settle().then(function () {
    assert(app.writes.length === 1, "exactly one cell write; got " + JSON.stringify(app.writes));
    assert(app.writes[0].ref === "A1", "the write targets the selected match A1; got " + app.writes[0].ref);
    assert(app.writes[0].value === "PAID PENDING", "only the first occurrence in A1 changes; got " + app.writes[0].value);
    assert(app.grid.cells.get("0,0").value === "PAID PENDING", "A1 shows the explicit replacement");
    assert(app.grid.cells.get("6,1").value === "PENDING", "B7 is untouched");
    assert(app.grid.cells.get("7,2").value === "PENDING", "C8 is untouched");
    assert(app.bytes() !== before, "the explicitly selected cell did change");
  });
});

test("#3798: Replace all confirms multi-cell changes and Cancel writes nothing", function () {
  var app = boot();
  var before = app.bytes();
  app.typeQuery("PENDING");
  app.typeReplacement("PAID");
  app.answer(false);
  app.click("sheet-find-replace-all");
  return settle().then(function () {
    assert(app.confirms.length === 1, "multi-cell Replace all asks once; got " + app.confirms.length);
    assert(app.confirms[0].indexOf("3") >= 0, "the confirmation names the affected count; got " + app.confirms[0]);
    assert(app.writes.length === 0, "Cancel writes nothing; got " + JSON.stringify(app.writes));
    assert(app.bytes() === before, "Cancel leaves every cell byte intact");

    app.answer(true);
    app.click("sheet-find-replace-all");
    return settle();
  }).then(function () {
    assert(app.confirms.length === 2, "the confirmed action asks before writing");
    assert(app.writes.length === 3, "confirmed Replace all writes the three text cells; got " + JSON.stringify(app.writes));
    assert(app.grid.cells.get("0,0").value === "PAID PAID", "A1 has both occurrences replaced");
    assert(app.grid.cells.get("6,1").value === "PAID", "B7 replaced");
    assert(app.grid.cells.get("7,2").value === "PAID", "C8 replaced");
    assert(app.grid.cells.get("8,3").value === "PENDING", "the formula result is never written");
  });
});

h.finish();
