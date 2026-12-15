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
 *   - first/last, non-adjacent and all-selected blocks, plus cancellation
 *   - three undo/redo cycles keep slide identity, titles and the selection
 *   - a failed restore keeps the history entry so a retry still restores it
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
    // A real title element is what slideTitle() reads; the panel row then
    // carries "Slide n — A" so identity and label travel with the node.
    var element = new El("div");
    element.className = "sl-element";
    element.setAttribute("data-type", "title");
    var text = new El("p");
    text.textContent = title;
    element.appendChild(text);
    thumb.appendChild(element);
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

function cancelDialog() {
  var cancel = DOC.querySelector('.slides-tools-dialog-foot [data-i18n="slides-outline-cancel"]');
  assert(cancel, "cancel button");
  cancel.click();
}

function statusText() {
  var region = DOC.getElementById("slides-tools-status");
  return region ? region.textContent : "";
}

function thumbsInOrder(world) {
  return world.O.slides().map(function (slide) { return slide.thumb; });
}

function assertNodes(actual, expected, message) {
  assert.strictEqual(actual.length, expected.length, message + " (count)");
  expected.forEach(function (node, index) {
    assert.strictEqual(actual[index], node, message + " (node " + index + ")");
  });
}

function panelLabels() {
  return panel().querySelectorAll(".slides-bulk-row").map(function (row) {
    var span = row.querySelector("span");
    return span ? span.textContent : "";
  });
}

function checkedKeys() {
  return panel().querySelectorAll("input[data-bulk-key]").filter(function (box) {
    return !!box.checked;
  }).map(function (box) {
    return box.getAttribute("data-bulk-key");
  });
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
  assert.strictEqual(statusText(), "Moved to positions 3, 4", "success names the resulting positions");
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
  assert.strictEqual(statusText(), "Moved to positions 1, 2", "the upward outcome names its positions");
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

test("[#3806] delete, redo, undo keeps exactly one pair in one history step", async function () {
  var world = freshDeck();
  select(world, [1, 2]);
  runAction("slides-outline-bulk-delete");
  DOC.querySelector(".slides-tools-dialog-foot [data-i18n=\"slides-outline-bulk-delete\"]").click();
  await Promise.resolve();
  await Promise.resolve();
  assert.strictEqual(order(world), "AD", "pair removed before the cycles");
  world.O.undo();
  assert.strictEqual(order(world), "ABCD", "first undo restores both slides");
  world.O.redo();
  assert.strictEqual(order(world), "AD", "redo removes the same pair again");
  world.O.undo();
  assert.strictEqual(order(world), "ABCD", "second undo restores both slides again");
  assert.strictEqual(panel().querySelectorAll(".slides-bulk-row").length, 4, "panel list follows the pair");
  world.O.redo();
  assert.strictEqual(panel().querySelectorAll(".slides-bulk-row").length, 2, "redo rebuilds two rows");
});

test("[#3806] cancelling delete leaves the deck and the history untouched", async function () {
  var world = freshDeck();
  select(world, [1, 2]);
  runAction("slides-outline-bulk-delete");
  cancelDialog();
  await Promise.resolve();
  await Promise.resolve();
  assert.strictEqual(order(world), "ABCD", "a cancelled delete keeps every slide");
  assert.strictEqual(undoButton().disabled, true, "a cancelled delete records no history");
  assert.strictEqual(panel().querySelectorAll(".slides-bulk-row").length, 4, "panel list unchanged");
  assert.deepStrictEqual(checkedKeys(), ["1", "2"], "the selection survives cancellation");
});

test("[#3806] the first and last slides cannot leave the deck", function () {
  var world = freshDeck();
  select(world, [0]);
  runAction("slides-outline-bulk-move-up");
  assert.strictEqual(order(world), "ABCD", "the first slide stays first");
  assert.strictEqual(statusText(), "Nothing changed", "first-edge no-op is reported");
  select(world, [3]);
  runAction("slides-outline-bulk-move-down");
  assert.strictEqual(order(world), "ABCD", "the last slide stays last");
  assert.strictEqual(undoButton().disabled, true, "edge no-ops record no history");
});

test("[#3806] a non-adjacent selection moves each slide one place as a block", function () {
  var world = freshDeck();
  select(world, [0, 2]);
  runAction("slides-outline-bulk-move-down");
  assert.strictEqual(order(world), "BADC", "A and C each pass their unselected neighbour");
  assert.strictEqual(statusText(), "Moved to positions 2, 4", "non-adjacent positions are named");
  assert.deepStrictEqual(checkedKeys(), ["0", "2"], "the same two slides stay selected");
  world.O.undo();
  assert.strictEqual(order(world), "ABCD", "one undo restores the non-adjacent pair");
});

test("[#3806] selecting every slide is an unchanged edge block", function () {
  var world = freshDeck();
  select(world, [0, 1, 2, 3]);
  runAction("slides-outline-bulk-move-down");
  assert.strictEqual(order(world), "ABCD", "a full selection cannot move down");
  runAction("slides-outline-bulk-move-up");
  assert.strictEqual(order(world), "ABCD", "a full selection cannot move up");
  assert.strictEqual(undoButton().disabled, true, "no history entry for either edge");
});

test("[#3806] three undo/redo cycles keep identities, titles and selection", function () {
  var world = freshDeck();
  var before = thumbsInOrder(world);
  select(world, [1, 2]);
  runAction("slides-outline-bulk-move-down");
  var moved = thumbsInOrder(world);
  assertNodes(moved, [before[0], before[3], before[1], before[2]],
    "the same thumb nodes move, in the computed order");
  assert.deepStrictEqual(panelLabels(), ["Slide 1 — A", "Slide 4 — D", "Slide 2 — B", "Slide 3 — C"],
    "panel rows show the real titles in the new order");
  for (var cycle = 0; cycle < 3; cycle += 1) {
    world.O.undo();
    assertNodes(thumbsInOrder(world), before, "cycle " + (cycle + 1) + " undo restores identity");
    assert.deepStrictEqual(panelLabels(), ["Slide 1 — A", "Slide 2 — B", "Slide 3 — C", "Slide 4 — D"],
      "cycle " + (cycle + 1) + " undo restores the titles");
    assert.deepStrictEqual(checkedKeys(), ["1", "2"], "cycle " + (cycle + 1) + " keeps B+C selected");
    world.O.redo();
    assertNodes(thumbsInOrder(world), moved, "cycle " + (cycle + 1) + " redo replays identity");
    assert.deepStrictEqual(panelLabels(), ["Slide 1 — A", "Slide 4 — D", "Slide 2 — B", "Slide 3 — C"],
      "cycle " + (cycle + 1) + " redo replays the titles");
    assert.deepStrictEqual(checkedKeys(), ["1", "2"], "cycle " + (cycle + 1) + " keeps B+C selected");
  }
});

test("[#3806] a failed restore keeps the entry so the next undo still restores it", function () {
  var world = freshDeck();
  var app = DOC.getElementById("slides-app");
  var sidebar = DOC.getElementById("sidebar-thumbs");
  select(world, [1, 2]);
  runAction("slides-outline-bulk-move-down");
  assert.strictEqual(order(world), "ADBC", "pair moved before the failure");
  app.removeChild(sidebar);
  world.O.undo();
  assert.strictEqual(statusText(), "Undo failed", "the failure is reported");
  assert.strictEqual(undoButton().disabled, false, "the history entry survives the failure");
  world.O.redo();
  assert.strictEqual(statusText(), "Nothing to redo", "nothing moved to the redo stack");
  app.appendChild(sidebar);
  world.O.undo();
  assert.strictEqual(order(world), "ABCD", "a retried undo restores the pair");
  assert.strictEqual(undoButton().disabled, true, "the entry left the undo stack on success");
  world.O.redo();
  assert.strictEqual(order(world), "ADBC", "the entry reached the redo stack only after success");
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
