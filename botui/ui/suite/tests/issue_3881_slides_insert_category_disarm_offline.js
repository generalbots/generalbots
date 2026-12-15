#!/usr/bin/env node
"use strict";

// #3881 — Slides Insert stayed armed for a hidden Heading after the category
// changed to Shapes: the grid re-rendered but selectedId still pointed at the
// previous item, so the preview, fields and Insert button kept the Heading and
// one click posted element_type "text" with font_size 32.
//
// The real shipped modules run in the offline harness; transport is stubbed.
// The contract pinned here:
//   1. changing the category clears selection, preview, fields and Insert;
//   2. a zero-result search (or one that filters the chosen item) does the same;
//   3. committing after the switch inserts nothing;
//   4. Enter on a visible Shape inserts only that Shape;
//   5. returning to the original category does not resurrect the old choice;
//   6. a canvas drop cannot fall back to a card the grid no longer lists.
//
// Run: node botui/ui/suite/tests/issue_3881_slides_insert_category_disarm_offline.js

var h = require("./webtest-slides-insert/00_harness");
var test = h.test;
var asyncTest = h.asyncTest;
var assert = h.assert;
var env = h.env;
var hub = env.hub;

function okResponse(json) {
  return {
    ok: true,
    status: 200,
    json: function () { return Promise.resolve(json || {}); },
  };
}

function flush() {
  return new Promise(function (resolve) { setImmediate(resolve); });
}

function selectedCards() {
  return hub.cards().filter(function (card) {
    return card.getAttribute("aria-selected") === "true";
  }).map(function (card) { return card.dataset.itemId; }).join(",");
}

function cardFor(id) {
  return hub.cards().filter(function (card) { return card.dataset.itemId === id; })[0] || null;
}

function canvas() {
  var node = env.doc.createElement("div");
  node.id = "slide-canvas";
  env.doc.body.appendChild(node);
  return node;
}

function dragTransfer() {
  var store = {};
  var transfer = {
    types: [],
    effectAllowed: "",
    setData: function (type, value) {
      store[type] = String(value);
      if (transfer.types.indexOf(type) < 0) transfer.types.push(type);
    },
    getData: function (type) {
      return Object.prototype.hasOwnProperty.call(store, type) ? store[type] : "";
    },
  };
  return transfer;
}

function strippedTransfer() {
  return {
    types: [],
    getData: function () { return ""; },
  };
}

function elementAddCalls() {
  return env.fetchCalls.filter(function (call) {
    return call.url === "/api/slides/element/add";
  });
}

function selectHeading() {
  hub.open();
  hub.setCategory("text");
  hub.select("text-heading");
}

test("RUNTIME #3881: Heading then Shapes disarms the hidden item before any click", function () {
  env.reset();
  selectHeading();
  assert(hub.insertBtn.disabled === false, "the Heading did not arm Insert");
  assert(hub.preview.querySelector(".sl-insert-preview-caption") !== null, "Heading preview missing");
  assert(hub.options.children.length === 1, "Heading text field missing");
  assert(hub.shell.classList.contains("sl-insert-has-fields"), "Heading fields not revealed");

  hub.setCategory("shapes");
  assert(hub.category === "shapes", "category did not change");
  assert(hub.selectedId === null, "the hidden Heading stayed selected");
  assert(selectedCards() === "", "a card is still marked selected: " + selectedCards());
  assert(hub.insertBtn.disabled === true, "Insert stays enabled for the hidden Heading");
  assert(hub.preview.children.length === 0, "the Heading preview survived the switch");
  assert(hub.options.children.length === 0, "the Heading fields survived the switch");
  assert(!hub.shell.classList.contains("sl-insert-has-fields"), "the fields pane is still revealed");
  assert(h.text(hub.status) === "<slides-insert-status-ready>", "status still announces the Heading");
  assert(hub.visibleItem(hub.items()) === null, "the hidden Heading is still a visible choice");
  assert(hub.findItem("text-heading") !== null, "the catalog itself lost the Heading");
  hub.close();
});

test("RUNTIME #3881: clicking Insert after the switch inserts nothing", function () {
  env.reset();
  selectHeading();
  hub.setCategory("shapes");
  h.fire(hub.insertBtn, "click", {});
  hub.doInsert();
  assert(env.fetchCalls.length === 0, "a hidden Heading reached the network after the switch");
  assert(h.text(hub.status) !== "<slides-insert-status-inserting>", "the hub claimed an insertion");
  hub.close();
});

test("RUNTIME #3881: a zero-result search clears the choice and disables Insert", function () {
  env.reset();
  selectHeading();
  hub.search.value = "zzzz-no-match";
  h.fire(hub.search, "input", {});
  assert(hub.selectedId === null, "the selection outlived the empty grid");
  assert(hub.insertBtn.disabled === true, "Insert stayed enabled with no visible match");
  assert(hub.preview.children.length === 0, "the preview outlived the empty grid");
  assert(hub.options.children.length === 0, "the fields outlived the empty grid");
  assert(selectedCards() === "", "a card is still marked selected in an empty grid");
  assert(hub.grid.querySelector(".sl-insert-empty") !== null, "the empty-state hint is missing");
  assert(h.text(hub.status) === "<slides-insert-empty>", "status does not explain the empty grid");

  hub.doInsert();
  assert(env.fetchCalls.length === 0, "a hidden Heading reached the network from an empty search");
  hub.close();
});

test("RUNTIME #3881: a search that filters the chosen item clears it, clearing the search does not restore it", function () {
  env.reset();
  selectHeading();
  hub.search.value = "body";
  h.fire(hub.search, "input", {});
  assert(cardFor("text-heading") === null, "the search did not filter the Heading out");
  assert(cardFor("text-body") !== null, "the search hid the matching Body text");
  assert(hub.selectedId === null, "the filtered Heading stayed selected");
  assert(hub.insertBtn.disabled === true, "Insert stayed enabled for a filtered Heading");

  hub.search.value = "";
  h.fire(hub.search, "input", {});
  assert(cardFor("text-heading") !== null, "the Heading did not come back");
  assert(hub.selectedId === null, "clearing the search resurrected the old choice");
  assert(hub.insertBtn.disabled === true, "clearing the search re-armed Insert");
  assert(hub.preview.children.length === 0, "clearing the search restored the old preview");
  hub.close();
});

test("RUNTIME #3881: returning to the original category does not resurrect the choice", function () {
  env.reset();
  selectHeading();
  hub.setCategory("shapes");
  hub.setCategory("text");
  assert(hub.selectedId === null, "the old Heading came back on its own category");
  assert(hub.insertBtn.disabled === true, "Insert re-armed without a new selection");
  assert(hub.preview.children.length === 0, "the old preview returned");
  assert(selectedCards() === "", "a card is marked selected without a click");
  assert(h.text(hub.status) === "<slides-insert-status-ready>", "status names an unselected item");
  hub.close();
});

asyncTest("RUNTIME #3881: Enter on a visible Shape inserts only that Shape", function () {
  env.reset();
  env.setFetchHandler(function () { return Promise.resolve(okResponse()); });
  hub.open();
  hub.setCategory("text");
  hub.select("text-heading");
  hub.setCategory("shapes");
  var card = cardFor("shape-star");
  assert(card !== null, "the Shape card is missing from the visible grid");
  h.fire(card, "keydown", { key: "Enter" });
  assert(hub.selectedId === "shape-star", "Enter did not select the visible Shape");
  assert(hub.insertBtn.disabled === false, "the visible Shape did not arm Insert");
  hub.doInsert();
  return flush().then(flush).then(function () {
    var calls = elementAddCalls();
    assert(calls.length === 1, "the Shape insert posted " + calls.length + " elements");
    var body = JSON.parse(calls[0].init.body);
    assert(body.element_type === "shape", "posted element_type is not shape: " + body.element_type);
    assert(body.shape_type === "star", "posted shape_type is not star: " + body.shape_type);
    assert(body.font_size === undefined && body.font_weight === undefined,
      "the hidden Heading style leaked into the Shape");
    assert(String(body.text || "").indexOf("Your text here") === -1,
      "the hidden Heading text leaked into the Shape");
  });
});

asyncTest("RUNTIME #3881: a visible Heading selected again still inserts its own text", function () {
  env.reset();
  env.setFetchHandler(function () { return Promise.resolve(okResponse()); });
  selectHeading();
  hub.setCategory("shapes");
  hub.setCategory("text");
  var card = cardFor("text-heading");
  h.fire(card, "click", {});
  assert(hub.selectedId === "text-heading", "re-clicking the Heading did not select it");
  assert(hub.insertBtn.disabled === false, "the re-selected Heading did not arm Insert");
  hub.doInsert();
  return flush().then(flush).then(function () {
    var calls = elementAddCalls();
    assert(calls.length === 1, "the visible Heading did not insert");
    var body = JSON.parse(calls[0].init.body);
    assert(body.element_type === "text", "the visible Heading lost its element type");
    assert(body.font_size === 32 && body.font_weight === "bold", "the Heading style was lost");
  });
});

asyncTest("RUNTIME #3881: a canvas drop cannot fall back to a card the grid no longer lists", function () {
  env.reset();
  env.setFetchHandler(function () { return Promise.resolve(okResponse()); });
  hub.open();
  hub.setCategory("text");
  var heading = cardFor("text-heading");
  h.fire(heading, "dragstart", { dataTransfer: dragTransfer() });
  assert(hub._dragPayload && hub._dragPayload.id === "text-heading", "dragstart did not cache the Heading");
  hub.setCategory("shapes");
  assert(hub._dragPayload === null, "the stale Heading drag survived the category switch");

  var target = canvas();
  h.fire(env.doc, "drop", { target: target, dataTransfer: strippedTransfer(), clientX: 10, clientY: 20 });
  return flush().then(function () {
    assert(env.fetchCalls.length === 0, "the canvas drop inserted the hidden Heading");
    assert(hub.dialog !== null, "the ignored drop closed the hub");
    var star = cardFor("shape-star");
    h.fire(star, "dragstart", { dataTransfer: dragTransfer() });
    h.fire(env.doc, "drop", { target: target, dataTransfer: strippedTransfer(), clientX: 10, clientY: 20 });
    return flush().then(flush);
  }).then(function () {
    var calls = elementAddCalls();
    assert(calls.length === 1, "the visible Shape drop was lost");
    var body = JSON.parse(calls[0].init.body);
    assert(body.element_type === "shape" && body.shape_type === "star",
      "the visible Shape drop posted the wrong element");
    assert(body.x === 10 && body.y === 20, "the drop position was lost");
  });
});

test("STATIC #3881: the shipped modules reconcile the grid with the selection", function () {
  var fields = h.readSuite("slides/modules/11b_insert_fields.js");
  var dialog = h.readSuite("slides/modules/11_insert_dialog.js");
  var actions = h.readSuite("slides/modules/12_insert_actions.js");
  assert(fields.indexOf("SlidesInsertHub.reconcileSelection") >= 0, "no selection reconciliation");
  assert(fields.indexOf("SlidesInsertHub.clearSelection") >= 0, "no explicit selection clear");
  assert(dialog.indexOf("this.reconcileSelection(items)") >= 0, "renderGrid does not reconcile");
  assert(actions.indexOf("this.visibleItem(this.items())") >= 0,
    "doInsert does not commit only the visible choice");
  [fields, dialog, actions].forEach(function (src, index) {
    assert(!/<script|cdn\.|unpkg|jsdelivr|cdnjs|playwright|puppeteer/i.test(src),
      "remote or banned asset in insert module " + index);
  });
});

h.finish();
