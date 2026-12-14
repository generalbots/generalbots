#!/usr/bin/env node
"use strict";

/*
 * #3806 — moving two adjacent selected slides down must not undo itself.
 *
 * Executes the real slides outline shared kit (20_outline_shared.js) and the
 * real bulk actions (24_bulk_ops.js) in a Node vm over the offline DOM stub
 * used by the slides webtests. Four contiguous thumbnails A, B, C, D carry
 * indices 0-3; the bulk panel checks B and C, then runs Move down / Move up
 * and Undo against one deck at a time.
 *
 * Asserts:
 *   - move B+C down  -> A D B C (the adjacent pair keeps its relative order)
 *   - undo           -> A B C D and the panel list is rebuilt
 *   - move B+C up    -> B C A D, undo -> A B C D
 *   - a block at the bottom edge does not move and adds no undo entry
 *   - delete B+C then undo restores the pair in place
 *
 * Run: node botui/ui/suite/tests/issue_3806_slides_reorder_multi_offline.js
 */

var assert = require("assert");
var fs = require("fs");
var path = require("path");
var vm = require("vm");

var dom = require("./webtest-slides-outline/00_dom");
var El = dom.El;
var DOC = dom.document;

var MODULES = path.resolve(__dirname, "..", "slides", "modules");
var SHARED = fs.readFileSync(path.join(MODULES, "20_outline_shared.js"), "utf8");
var BULK = fs.readFileSync(path.join(MODULES, "24_bulk_ops.js"), "utf8");

var passed = 0;
var failed = 0;

function noop() {}

function makeWorld() {
  DOC.body.textContent = "";
  DOC.activeElement = null;
  var storage = new Map();
  var win = {
    gbT: function (key, fallback, params) {
      var text = String(fallback == null ? key : fallback);
      if (params) {
        text = text.replace(/\{(\w+)\}/g, function (full, name) {
          return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : full;
        });
      }
      return text;
    },
    localStorage: {
      getItem: function (key) { return storage.has(String(key)) ? storage.get(String(key)) : null; },
      setItem: function (key, value) { storage.set(String(key), String(value)); },
      removeItem: function (key) { storage.delete(String(key)); },
      clear: function () { storage.clear(); }
    },
    setTimeout: function (fn) { if (typeof fn === "function") fn(); return 1; },
    clearTimeout: noop,
    getSlidesPresentationId: function () { return "deck-3806"; },
    refreshSlideView: noop
  };
  var context = vm.createContext({
    window: win,
    document: DOC,
    console: { log: noop, warn: noop, error: noop, debug: noop },
    Date: { now: function () { return 1700000000000; } }
  });
  vm.runInContext(SHARED, context, { filename: "20_outline_shared.js" });
  vm.runInContext(BULK, context, { filename: "24_bulk_ops.js" });

  // The offline DOM stub does not implement :checked. Resolve it here so the
  // production selector path (selected() in 24_bulk_ops.js) stays untouched.
  var O = win.GBSlidesOutline;
  var base$$ = O.$$;
  O.$$ = function (selector, root) {
    if (String(selector).indexOf(":checked") >= 0) {
      var without = String(selector).replace(":checked", "");
      return base$$(without, root).filter(function (box) { return !!box.checked; });
    }
    return base$$(selector, root);
  };
  return { win: win, O: O, bulk: win.GBSlidesBulk };
}

function deck(world, titles) {
  var app = new El("div");
  app.id = "slides-app";
  DOC.body.appendChild(app);
  var rail = new El("div");
  rail.id = "sidebar-thumbs";
  app.appendChild(rail);
  var canvas = new El("div");
  canvas.id = "slide-canvas";
  canvas.setAttribute("data-slide-id", "0");
  app.appendChild(canvas);
  titles.forEach(function (title, index) {
    var thumb = new El("div");
    thumb.className = "sl-thumb";
    thumb.setAttribute("data-index", String(index));
    thumb.setAttribute("data-slide", String(index));
    thumb.setAttribute("data-title", title);
    var label = new El("div");
    label.className = "sl-thumb-num";
    label.textContent = String(index + 1);
    thumb.appendChild(label);
    rail.appendChild(thumb);
  });
  return rail;
}

function order(world) {
  return world.O.slides().map(function (slide) {
    return slide.thumb.getAttribute("data-title");
  }).join("");
}

function panel() {
  return DOC.getElementById("slides-bulk-panel");
}

function select(world, indices) {
  var boxes = panel().querySelectorAll("input[data-bulk-index]");
  assert.strictEqual(boxes.length, 4, "four bulk checkboxes");
  boxes.forEach(function (box) { box.checked = false; });
  indices.forEach(function (index) {
    var box = panel().querySelector('input[data-bulk-index="' + index + '"]');
    assert(box, "checkbox for index " + index);
    box.checked = true;
  });
}

function runAction(key) {
  var button = panel().querySelector('[data-i18n="' + key + '"]');
  assert(button, "button " + key);
  button.click();
}

function undoButton() {
  return panel().querySelector(".slides-tools-undo");
}

function freshDeck(titles) {
  var world = makeWorld();
  deck(world, titles || ["A", "B", "C", "D"]);
  world.bulk.open();
  assert.strictEqual(order(world), "ABCD", "initial order");
  return world;
}

var tests = [];
function test(name, fn) { tests.push({ name: name, fn: fn }); }

test("[#3806] move B+C down produces A D B C and one undo restores A B C D", function () {
  var world = freshDeck();
  select(world, [1, 2]);
  runAction("slides-outline-bulk-move-down");
  assert.strictEqual(order(world), "ADBC", "adjacent pair moved down together");
  assert.strictEqual(undoButton().disabled, false, "one undo entry recorded");
  world.O.undo();
  assert.strictEqual(order(world), "ABCD", "undo restores the exact previous order");
  assert.strictEqual(panel().querySelectorAll(".slides-bulk-row").length, 4, "panel list rebuilt");
  world.O.undo();
  assert.strictEqual(order(world), "ABCD", "the move recorded exactly one undo entry");
});

test("[#3806] move B+C up produces B C A D and undo restores A B C D", function () {
  var world = freshDeck();
  select(world, [1, 2]);
  runAction("slides-outline-bulk-move-up");
  assert.strictEqual(order(world), "BCAD", "ascending order for an upward move");
  world.O.undo();
  assert.strictEqual(order(world), "ABCD", "undo restores the upward move");
});

test("[#3806] redo replays the same adjacent-pair down order", function () {
  var world = freshDeck();
  select(world, [1, 2]);
  runAction("slides-outline-bulk-move-down");
  world.O.undo();
  assert.strictEqual(order(world), "ABCD", "undo before redo");
  world.O.redo();
  assert.strictEqual(order(world), "ADBC", "redo replays the computed order");
});

test("[#3806] a selected block touching the bottom edge stays intact", function () {
  var world = freshDeck();
  select(world, [2, 3]);
  runAction("slides-outline-bulk-move-down");
  assert.strictEqual(order(world), "ABCD", "edge block did not split");
  assert.strictEqual(undoButton().disabled, true, "no undo entry for an unchanged order");
});

test("[#3806] delete B+C then undo restores the pair in place", async function () {
  var world = freshDeck();
  select(world, [1, 2]);
  runAction("slides-outline-bulk-delete");
  var confirm = DOC.querySelector(".slides-tools-dialog-foot [data-i18n=\"slides-outline-bulk-delete\"]");
  assert(confirm, "confirm button");
  confirm.click();
  await Promise.resolve();
  await Promise.resolve();
  assert.strictEqual(order(world), "AD", "pair removed");
  world.O.undo();
  assert.strictEqual(order(world), "ABCD", "undo reinserts the removed pair");
  assert.strictEqual(panel().querySelectorAll(".slides-bulk-row").length, 4, "panel list restored");
});

(async function () {
  for (var i = 0; i < tests.length; i += 1) {
    try {
      await tests[i].fn();
      passed += 1;
      console.log("[PASS] " + tests[i].name);
    } catch (error) {
      failed += 1;
      console.log("[FAIL] " + tests[i].name + " :: " + (error && error.message ? error.message : error));
    }
  }
  console.log("");
  console.log("passed " + passed + ", failed " + failed);
  process.exit(failed ? 1 : 0);
})();
