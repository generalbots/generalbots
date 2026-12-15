#!/usr/bin/env node
"use strict";

/*
 * #3883 — the bulk-actions list must name each slide once, and the name must
 * identify the slide that the action really changes.
 *
 * Two defects shipped together:
 *   1. soT (modules/20_outline_shared.js) returned the fallback untouched when
 *      the catalog had no entry. gbT's tOr behaves the same way
 *      (botui/ui/cloud/js/i18n-lite.js:126), and a deck without a translation
 *      provider has no gbT at all, so every row rendered the literal
 *      "Slide {n}" — the repro in the issue.
 *   2. the row list read the live thumbnails keyed only by data-index, so two
 *      previews of the same slide (or a bulk-duplicated clone) produced
 *      identical rows and thumbFor() resolved an action to the first one.
 *
 * Runs the shipped kit (20_outline_shared.js), the bulk panel
 * (24_bulk_ops.js) and the accessibility panel (26_accessibility.js) in a Node
 * vm over the shared offline DOM. No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3883_slides_bulk_labels_offline.js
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
var A11Y = fs.readFileSync(path.join(MODULES, "26_accessibility.js"), "utf8");

var SPANISH = {
  "slides-outline-untitled": "Diapositiva {n}",
  "slides-outline-titled": "Diapositiva {n} \u2014 {title}",
  "slides-outline-a11y-summary": "{n} elemento(s) necesitan texto alternativo"
};

function noop() {}

// Mirrors i18n-lite tOr: a missing key returns the fallback with its
// placeholders untouched — the exact behaviour that leaked "{n}".
function catalog(dictionary) {
  return function (key, fallback, params) {
    var text = Object.prototype.hasOwnProperty.call(dictionary, key) ? dictionary[key] : null;
    if (text === null || text === undefined) return fallback;
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  };
}

function makeWorld(options) {
  var config = options || {};
  DOC.body.textContent = "";
  DOC.activeElement = null;
  var storage = new Map();
  var listeners = {};
  var win = {
    localStorage: {
      getItem: function (key) { return storage.has(String(key)) ? storage.get(String(key)) : null; },
      setItem: function (key, value) { storage.set(String(key), String(value)); },
      removeItem: function (key) { storage.delete(String(key)); },
      clear: function () { storage.clear(); }
    },
    addEventListener: function (type, fn) {
      if (!listeners[type]) listeners[type] = [];
      listeners[type].push(fn);
    },
    removeEventListener: function (type, fn) {
      var list = listeners[type] || [];
      var at = list.indexOf(fn);
      if (at >= 0) list.splice(at, 1);
    },
    setTimeout: function (fn) { if (typeof fn === "function") fn(); return 1; },
    clearTimeout: noop,
    getSlidesPresentationId: function () { return "deck-3883"; },
    refreshSlideView: noop
  };
  // config.gbT === null models "#sidebar-thumbs without a translation provider".
  if (config.gbT !== null) win.gbT = config.gbT || catalog({});
  var context = vm.createContext({
    window: win,
    document: DOC,
    console: { log: noop, warn: noop, error: noop, debug: noop },
    Date: { now: function () { return 1700000000000; } }
  });
  vm.runInContext(SHARED, context, { filename: "20_outline_shared.js" });
  vm.runInContext(BULK, context, { filename: "24_bulk_ops.js" });
  if (config.a11y) vm.runInContext(A11Y, context, { filename: "26_accessibility.js" });

  // The offline DOM has no :checked engine; resolve the production selector
  // here so selected() stays untouched.
  var O = win.GBSlidesOutline;
  var base = O.$$;
  O.$$ = function (selector, root) {
    var text = String(selector);
    if (text.indexOf(":checked") >= 0) {
      return base(text.replace(":checked", ""), root).filter(function (box) { return !!box.checked; });
    }
    return base(selector, root);
  };
  O.confirm = function () { return { then: noop, catch: function () { return this; } }; };

  function emit(type) {
    (listeners[type] || []).slice().forEach(function (fn) { fn({ type: type }); });
  }
  return { win: win, O: O, bulk: win.GBSlidesBulk, a11y: win.GBSlidesAccessibility, storage: storage, emit: emit };
}

function deck(world, slides, config) {
  var cfg = config || {};
  var app = new El("div");
  app.id = "slides-app";
  DOC.body.appendChild(app);
  var sidebar = new El("div");
  sidebar.id = "sidebar-thumbs";
  app.appendChild(sidebar);
  var holder = sidebar;
  if (cfg.rail !== false) {
    holder = new El("div");
    holder.className = "sl-thumb-rail";
    holder.setAttribute("data-deck-id", "deck-3883");
    sidebar.appendChild(holder);
  }
  var canvas = new El("div");
  canvas.id = "slide-canvas";
  canvas.setAttribute("data-slide-id", String(cfg.current || 0));
  app.appendChild(canvas);
  var thumbs = slides.map(function (spec) {
    var thumb = new El("div");
    thumb.className = "sl-thumb";
    thumb.setAttribute("data-index", String(spec.index));
    if (!spec.local) thumb.setAttribute("data-slide", String(spec.slide === undefined ? spec.index : spec.slide));
    if (spec.key) thumb.setAttribute("data-thumb-key", spec.key);
    if (spec.title) {
      var element = new El("div");
      element.className = "sl-element";
      element.setAttribute("data-type", "title");
      var heading = new El("h1");
      heading.textContent = spec.title;
      element.appendChild(heading);
      thumb.appendChild(element);
    }
    if (spec.image) {
      var image = new El("div");
      image.className = "sl-element";
      image.setAttribute("data-type", "image");
      thumb.appendChild(image);
    }
    holder.appendChild(thumb);
    return thumb;
  });
  return { app: app, sidebar: sidebar, rail: holder, thumbs: thumbs, canvas: canvas };
}

function rows() { return DOC.querySelectorAll("#slides-bulk-panel .slides-bulk-row"); }
function labels() {
  return rows().map(function (row) { return row.querySelector("span").textContent; });
}
function checkboxNames() {
  return rows().map(function (row) { return row.querySelector("input").getAttribute("aria-label"); });
}
function rowFor(text) {
  var found = rows().filter(function (row) { return row.querySelector("span").textContent === text; });
  assert.strictEqual(found.length, 1, "exactly one row labelled " + JSON.stringify(text) + " :: " + JSON.stringify(labels()));
  return found[0];
}
function check(text) { rowFor(text).querySelector("input").checked = true; }
function checkedKeys() {
  return rows().filter(function (row) { return !!row.querySelector("input").checked; })
    .map(function (row) { return row.querySelector("input").getAttribute("data-bulk-key"); });
}
function press(key) {
  var button = DOC.querySelector('#slides-bulk-panel [data-i18n="' + key + '"]');
  assert(button, "button " + key);
  button.click();
}
function order(fixture) {
  return fixture.rail.childNodes.filter(function (node) {
    return node.nodeType === 1 && node.classList.contains("sl-thumb");
  }).map(function (node) { return node.getAttribute("data-thumb-key"); }).join("");
}
function titles(fixture) {
  return fixture.thumbs.map(function (thumb) {
    var element = thumb.querySelector('[data-type="title"]');
    return element ? element.textContent.trim() : "";
  });
}
function stubConfirm(world, apply) {
  var captured = { detail: null };
  world.O.confirm = function (options) {
    captured.detail = (options && options.detail) || null;
    return {
      then: function (cb) { if (apply) cb(true); return this; },
      catch: function () { return this; }
    };
  };
  return captured;
}
function statusText() {
  var region = DOC.getElementById("slides-tools-status");
  return region ? region.textContent : "";
}

var tests = [];
function test(name, fn) { tests.push({ name: name, fn: fn }); }

test("[#3883] no translation provider: two slides are named Slide 1 / Slide 2", function () {
  var world = makeWorld({ gbT: null });
  deck(world, [{ index: 0 }, { index: 1 }], { rail: false });
  world.bulk.open();
  assert.deepStrictEqual(labels(), ["Slide 1", "Slide 2"], "fallback labels interpolate the number");
  assert.deepStrictEqual(checkboxNames(), ["Slide 1", "Slide 2"], "checkbox names match the rows");
  assert(labels().every(function (text) { return text.indexOf("{") < 0; }), "no raw token leaks");
});

test("[#3883] a catalog without the key still interpolates the fallback", function () {
  var world = makeWorld({ gbT: catalog({}) });
  deck(world, [
    { index: 0, key: "a", title: "Agenda" },
    { index: 1, key: "b", title: "Metrics" },
    { index: 2, key: "c", title: "Team" }
  ]);
  world.bulk.open();
  assert.deepStrictEqual(labels(), ["Slide 1 \u2014 Agenda", "Slide 2 \u2014 Metrics", "Slide 3 \u2014 Team"],
    "number plus title");
  assert.deepStrictEqual(checkboxNames(), labels(), "distinct accessible names");
  assert.strictEqual(new Set(checkboxNames()).size, 3, "three unique names");
});

test("[#3883] duplicate previews list once and the row targets its own thumb", function () {
  var world = makeWorld({ gbT: catalog({}) });
  var fixture = deck(world, [
    { index: 0, key: "alpha", title: "Alpha" },
    { index: 0, key: "beta", title: "Beta" },
    { index: "local-dup-1", local: true, title: "Alpha copy" }
  ]);
  world.bulk.open();
  assert.strictEqual(rows().length, 2, "one row per deck slide, clone skipped");
  assert.deepStrictEqual(labels(), ["Slide 1 \u2014 Alpha", "Slide 1 \u2014 Beta"], "distinct labels");
  var captured = stubConfirm(world, true);
  check("Slide 1 \u2014 Beta");
  press("slides-outline-bulk-delete");
  assert.deepStrictEqual(Array.from(captured.detail), ["Slide 1 \u2014 Beta"], "confirmation names the selected slide");
  assert.strictEqual(fixture.thumbs[0].parentNode, fixture.rail, "Alpha is untouched");
  assert.strictEqual(fixture.thumbs[1].parentNode, null, "Beta is the slide that left");
  assert.deepStrictEqual(labels(), ["Slide 1 \u2014 Alpha"], "list follows the removal");
});

test("[#3883] the confirmation detail carries no raw token", function () {
  var world = makeWorld({ gbT: null });
  deck(world, [{ index: 0 }, { index: 1 }]);
  world.bulk.open();
  var captured = stubConfirm(world, false);
  check("Slide 1");
  check("Slide 2");
  press("slides-outline-bulk-hide");
  assert.deepStrictEqual(Array.from(captured.detail), ["Slide 1", "Slide 2"], "detail lists the selected slides");
  assert(captured.detail.every(function (text) { return text.indexOf("{") < 0; }), "no {n} or {title}");
});

test("[#3883] move keeps the label with the slide and the selection by key", function () {
  var world = makeWorld({ gbT: catalog({}) });
  var fixture = deck(world, [
    { index: 0, key: "a", title: "A" },
    { index: 1, key: "b", title: "B" },
    { index: 2, key: "c", title: "C" }
  ]);
  world.bulk.open();
  check("Slide 2 \u2014 B");
  press("slides-outline-bulk-move-down");
  assert.strictEqual(order(fixture), "acb", "B moved below C");
  assert.deepStrictEqual(titles(fixture), ["A", "B", "C"], "each thumb keeps its own title");
  assert.deepStrictEqual(labels(), ["Slide 1 \u2014 A", "Slide 3 \u2014 C", "Slide 2 \u2014 B"],
    "labels follow the slides, not the positions");
  assert.deepStrictEqual(checkedKeys(), ["b"], "the moved slide stays selected");
  world.O.undo();
  assert.strictEqual(order(fixture), "abc", "undo restores the deck");
});

test("[#3883] zero slides shows the empty state, one slide shows a single row", function () {
  var empty = makeWorld({ gbT: null });
  deck(empty, []);
  empty.bulk.open();
  assert.strictEqual(rows().length, 0, "no rows for an empty deck");
  var note = DOC.querySelector("#slides-bulk-panel .slides-tools-empty");
  assert(note, "empty state present");
  assert.strictEqual(note.textContent, "No slides loaded", "empty state text");

  var single = makeWorld({ gbT: null });
  deck(single, [{ index: 0, key: "only", title: "Solo" }]);
  single.bulk.open();
  assert.deepStrictEqual(labels(), ["Slide 1 \u2014 Solo"], "one row for one slide");
});

test("[#3883] a delayed locale refresh relabels the open panel and keeps the selection", function () {
  var world = makeWorld({ gbT: catalog({}) });
  deck(world, [
    { index: 0, key: "a", title: "A" },
    { index: 1, key: "b", title: "B" }
  ]);
  world.bulk.open();
  check("Slide 2 \u2014 B");
  world.win.gbT = catalog(SPANISH);
  world.emit("localeChanged");
  assert.deepStrictEqual(labels(), ["Diapositiva 1 \u2014 A", "Diapositiva 2 \u2014 B"], "refreshed labels");
  assert.deepStrictEqual(checkedKeys(), ["b"], "selection survives the refresh");
});

test("[#3883] the accessibility summary interpolates its count", function () {
  var world = makeWorld({ gbT: catalog({}), a11y: true });
  deck(world, [{ index: 0, key: "a", title: "A", image: true }]);
  world.a11y.open();
  var summary = DOC.querySelector("#slides-a11y-panel .slides-a11y-summary");
  var status = DOC.getElementById("slides-tools-status");
  assert(summary, "summary present");
  assert.strictEqual(summary.textContent, "1 item(s) need a text alternative", "count in the summary");
  assert.strictEqual(status.textContent, "1 item(s) need review", "count in the status");
  assert(summary.textContent.indexOf("{") < 0, "no raw token in the summary");
  assert(status.textContent.indexOf("{") < 0, "no raw token in the status");
});

(async function () {
  var passed = 0;
  var failed = 0;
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
