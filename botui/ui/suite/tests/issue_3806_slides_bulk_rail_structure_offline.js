#!/usr/bin/env node
"use strict";

/*
 * #3806 — bulk move must survive the real thumbnail rail structure.
 *
 * The server renders each thumbnail inside a .sl-thumb-rail wrapper
 * (botslides ui_fragments/get_bridge.rs thumbnails_html). The live UAT failed
 * because move() only accepted thumbs whose parentNode was #sidebar-thumbs, so
 * the candidate list was empty and the click was a silent no-op with no undo.
 *
 * This regression executes the real shared outline kit (20_outline_shared.js)
 * and the real bulk actions (24_bulk_ops.js) in a Node vm over four contiguous
 * thumbnails A, B, C, D nested in #sidebar-thumbs > .sl-thumb-rail.
 *
 * Asserts:
 *   - selecting B+C and moving down yields A D B C (not a silent no-op)
 *   - the .sl-thumb-rail wrapper is preserved (thumbs are not flattened)
 *   - the persisted order payload follows the new model order
 *   - the selection and the panel list follow the moved order
 *   - Undo restores A B C D and the original persisted payload
 *   - a windowed rail is reordered through its model (setOrder), not parents
 *   - an edge block reports "Nothing changed" and records no undo entry
 *
 * Run: node botui/ui/suite/tests/issue_3806_slides_bulk_rail_structure_offline.js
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

var STORE_KEY = "slides-outline:bulk-order:deck-3806";
var TITLES = ["A", "B", "C", "D"];
var KEYS = ["a", "b", "c", "d"];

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

  // The offline DOM stub has no :checked engine; resolve it here so the
  // production selector in selected() stays untouched.
  var O = win.GBSlidesOutline;
  var base$$ = O.$$;
  O.$$ = function (selector, root) {
    if (String(selector).indexOf(":checked") >= 0) {
      var without = String(selector).replace(":checked", "");
      return base$$(without, root).filter(function (box) { return !!box.checked; });
    }
    return base$$(selector, root);
  };
  return { win: win, O: O, bulk: win.GBSlidesBulk, storage: storage };
}

function deck(world) {
  var app = new El("div");
  app.id = "slides-app";
  DOC.body.appendChild(app);
  var sidebar = new El("div");
  sidebar.id = "sidebar-thumbs";
  app.appendChild(sidebar);
  var rail = new El("div");
  rail.className = "sl-thumb-rail";
  rail.setAttribute("data-deck-id", "deck-3806");
  sidebar.appendChild(rail);
  var canvas = new El("div");
  canvas.id = "slide-canvas";
  canvas.setAttribute("data-slide-id", "0");
  app.appendChild(canvas);
  var thumbs = TITLES.map(function (title, index) {
    var thumb = new El("div");
    thumb.className = "sl-thumb";
    thumb.setAttribute("data-index", String(index));
    thumb.setAttribute("data-slide", String(index));
    thumb.setAttribute("data-thumb-key", KEYS[index]);
    thumb.setAttribute("data-title", title);
    var label = new El("div");
    label.className = "sl-thumb-num";
    label.textContent = String(index + 1);
    thumb.appendChild(label);
    rail.appendChild(thumb);
    return thumb;
  });
  return { app: app, sidebar: sidebar, rail: rail, thumbs: thumbs };
}

function order(world) {
  return world.O.slides().map(function (slide) {
    return slide.thumb.getAttribute("data-title");
  }).join("");
}

function persisted(world) {
  var raw = world.win.localStorage.getItem(STORE_KEY);
  return raw ? JSON.parse(raw) : null;
}

function panel() {
  return DOC.getElementById("slides-bulk-panel");
}

function select(world, indices) {
  var boxes = panel().querySelectorAll("input[data-bulk-index]");
  boxes.forEach(function (box) { box.checked = false; });
  indices.forEach(function (index) {
    var box = panel().querySelector('input[data-bulk-index="' + index + '"]');
    assert(box, "checkbox for index " + index);
    box.checked = true;
  });
}

function checkedIndices() {
  return panel().querySelectorAll("input[data-bulk-index]").filter(function (box) {
    return !!box.checked;
  }).map(function (box) {
    return parseInt(box.getAttribute("data-bulk-index"), 10);
  });
}

function runAction(key) {
  var button = panel().querySelector('[data-i18n="' + key + '"]');
  assert(button, "button " + key);
  button.click();
}

function trackPushes(world) {
  var pushes = 0;
  var real = world.O.pushUndo;
  world.O.pushUndo = function (action) {
    pushes += 1;
    return real(action);
  };
  return function () { return pushes; };
}

function statusText() {
  var region = DOC.getElementById("slides-tools-status");
  return region ? region.textContent : "";
}

function freshDeck() {
  var world = makeWorld();
  var fixture = deck(world);
  world.bulk.open();
  assert.strictEqual(order(world), "ABCD", "initial order");
  assert.strictEqual(panel().querySelectorAll(".slides-bulk-row").length, 4, "four panel rows");
  return { world: world, fixture: fixture };
}

var tests = [];
function test(name, fn) { tests.push({ name: name, fn: fn }); }

test("[#3806] nested .sl-thumb-rail: B+C down reorders the model and persists it", function () {
  var setup = freshDeck();
  var world = setup.world;
  var fixture = setup.fixture;
  var pushes = trackPushes(world);
  select(world, [1, 2]);
  runAction("slides-outline-bulk-move-down");
  assert.strictEqual(order(world), "ADBC", "adjacent pair moved down through the rail");
  assert.strictEqual(pushes(), 1, "exactly one undo entry");
  assert.strictEqual(fixture.sidebar.children.filter(function (node) {
    return node.classList && node.classList.contains("sl-thumb");
  }).length, 0, "thumbs stay inside the .sl-thumb-rail wrapper");
  assert.strictEqual(fixture.rail.children.length, 4, "the wrapper still holds four thumbs");
  assert.deepStrictEqual(persisted(world), ["a", "d", "b", "c"], "new order persisted");
  assert.deepStrictEqual(checkedIndices(), [1, 2], "moved selection persists");
  assert.strictEqual(panel().querySelectorAll(".slides-bulk-row").length, 4, "panel list rebuilt");
  world.O.undo();
  assert.strictEqual(order(world), "ABCD", "undo restores A B C D");
  assert.deepStrictEqual(persisted(world), ["a", "b", "c", "d"], "undo restores the payload");
  assert.strictEqual(fixture.rail.children.length, 4, "undo keeps the rail wrapper");
});

test("[#3806] nested .sl-thumb-rail: B+C up reorders the model and persists it", function () {
  var setup = freshDeck();
  var world = setup.world;
  select(world, [1, 2]);
  runAction("slides-outline-bulk-move-up");
  assert.strictEqual(order(world), "BCAD", "adjacent pair moved up through the rail");
  assert.deepStrictEqual(persisted(world), ["b", "c", "a", "d"], "upward order persisted");
  world.O.undo();
  assert.strictEqual(order(world), "ABCD", "undo restores A B C D");
});

test("[#3806] a windowed rail is reordered through its model, not DOM parents", function () {
  var setup = freshDeck();
  var world = setup.world;
  var fixture = setup.fixture;
  // Simulate the virtual rail: the model owns all four slides while only the
  // middle two are mounted. A DOM-only snapshot would see B and C only and
  // treat the pair as a bottom-edge block (the old silent no-op).
  var records = fixture.thumbs.slice();
  records.forEach(function (thumb) {
    if (thumb.getAttribute("data-thumb-key") === "a" || thumb.getAttribute("data-thumb-key") === "d") {
      fixture.rail.removeChild(thumb);
    }
  });
  world.win.GBSlidesThumbWindow = {
    active: function (host) { return host === fixture.sidebar; },
    nodes: function (host) { return host === fixture.sidebar ? records.slice() : []; },
    setOrder: function (host, ordered) {
      if (host !== fixture.sidebar) return false;
      var rest = records.filter(function (record) { return ordered.indexOf(record) < 0; });
      if (rest.length) return false;
      records = ordered.slice();
      return true;
    },
    modelOrder: function () {
      return records.map(function (record) { return record.getAttribute("data-thumb-key"); });
    }
  };
  world.bulk.open();
  assert.strictEqual(panel().querySelectorAll(".slides-bulk-row").length, 4,
    "panel rows come from the rail model, not the mounted slice");
  var pushes = trackPushes(world);
  select(world, [1, 2]);
  runAction("slides-outline-bulk-move-down");
  assert.strictEqual(order(world), "ADBC", "windowed model order moved");
  assert.strictEqual(world.win.GBSlidesThumbWindow.modelOrder().join(","), "a,d,b,c",
    "setOrder received the reordered model");
  assert.deepStrictEqual(persisted(world), ["a", "d", "b", "c"], "windowed order persisted");
  assert.strictEqual(pushes(), 1, "one undo entry for the windowed move");
  world.O.undo();
  assert.strictEqual(order(world), "ABCD", "undo restores the windowed model");
  assert.deepStrictEqual(persisted(world), ["a", "b", "c", "d"], "undo restores the payload");
});

test("[#3806] an edge block reports no change and records nothing", function () {
  var setup = freshDeck();
  var world = setup.world;
  var pushes = trackPushes(world);
  select(world, [2, 3]);
  runAction("slides-outline-bulk-move-down");
  assert.strictEqual(order(world), "ABCD", "edge block stays intact");
  assert.strictEqual(pushes(), 0, "no undo entry for an unchanged order");
  assert.strictEqual(statusText(), "Nothing changed", "the no-op is reported, not silent");
});

test("[#3806] a rejected windowed restore keeps the entry for a retry", function () {
  var setup = freshDeck();
  var world = setup.world;
  var fixture = setup.fixture;
  var model = fixture.thumbs.slice();
  var reject = false;
  world.win.GBSlidesThumbWindow = {
    active: function (host) { return host === fixture.sidebar; },
    nodes: function (host) { return host === fixture.sidebar ? model.slice() : []; },
    setOrder: function (host, ordered) {
      if (host !== fixture.sidebar || reject) return false;
      var rest = model.filter(function (record) { return ordered.indexOf(record) < 0; });
      if (rest.length) return false;
      model = ordered.slice();
      return true;
    },
    modelOrder: function () {
      return model.map(function (record) { return record.getAttribute("data-thumb-key"); });
    }
  };
  world.bulk.open();
  var pushes = trackPushes(world);
  select(world, [1, 2]);
  reject = true;
  runAction("slides-outline-bulk-move-down");
  assert.strictEqual(pushes(), 0, "a rejected apply records no history");
  assert.strictEqual(statusText(), "Could not change the slide order", "the rejected move is reported");
  assert.strictEqual(order(world), "ABCD", "the rejected apply leaves the model whole");
  reject = false;
  runAction("slides-outline-bulk-move-down");
  assert.strictEqual(world.win.GBSlidesThumbWindow.modelOrder().join(","), "a,d,b,c", "the pair moved");
  assert.strictEqual(pushes(), 1, "exactly one undo entry");
  reject = true;
  world.O.undo();
  assert.strictEqual(statusText(), "Undo failed", "a rejected windowed restore is reported");
  assert.strictEqual(DOC.querySelector(".slides-bulk-panel .slides-tools-undo").disabled, false,
    "the history entry survives the rejected restore");
  assert.strictEqual(world.win.GBSlidesThumbWindow.modelOrder().join(","), "a,d,b,c",
    "a rejected restore does not append DOM nodes behind the model");
  reject = false;
  world.O.undo();
  assert.strictEqual(world.win.GBSlidesThumbWindow.modelOrder().join(","), "a,b,c,d",
    "the retried undo restores the windowed model");
  assert.strictEqual(order(world), "ABCD", "rail and panel agree after the retry");
  assert.strictEqual(panel().querySelectorAll(".slides-bulk-row").length, 4, "panel list rebuilt");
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
