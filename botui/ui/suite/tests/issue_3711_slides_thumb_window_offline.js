"use strict";
// #3711 regression — a 120-slide deck keeps a bounded thumbnail DOM, scrolls
// to a deep slide, and reconciles a fresh server render by replacing only the
// preview whose fingerprint changed.
var fs = require("fs");
var path = require("path");
var vm = require("vm");
var dom = require("./webtest-slides-outline/00_dom");

var SUITE_DIR = path.resolve(__dirname, "..");
var DOC = dom.document;
var PASS = 0;
var FAIL = 0;

function read(rel) {
  return fs.readFileSync(path.join(SUITE_DIR, rel), "utf8");
}

function test(name, fn) {
  try {
    fn();
    PASS += 1;
    console.log("[PASS] " + name);
  } catch (error) {
    FAIL += 1;
    console.log("[FAIL] " + name + " — " + error.message);
  }
}

function assert(condition, message) {
  if (!condition) throw new Error(message || "assertion failed");
}

function equal(actual, expected, message) {
  assert(actual === expected, (message || "values differ") + " (got " + actual + ", expected " + expected + ")");
}

var timers = [];
var WINDOW = {
  setTimeout: function (fn) { timers.push(fn); return timers.length; },
  clearTimeout: function () {},
  setInterval: function () { return 1; },
  clearInterval: function () {},
  addEventListener: function () {},
  location: { href: "" },
};
var CONTEXT = vm.createContext({
  window: WINDOW,
  document: DOC,
  console: { log: function () {}, warn: function () {}, error: function () {} },
});
["slides/modules/91a_thumb_window.js",
 "slides/modules/91d_thumb_window_dom.js",
 "slides/modules/91e_thumb_window_bind.js"].forEach(function (rel) {
  vm.runInContext(read(rel), CONTEXT, { filename: rel });
});
var W = WINDOW.GBSlidesThumbWindow;

function thumb(index, preview) {
  var node = DOC.createElement("div");
  node.className = "sl-thumb";
  node.setAttribute("data-index", String(index));
  node.setAttribute("data-slide", String(index));
  node.setAttribute("data-thumb-key", "slide-" + index);
  var label = DOC.createElement("div");
  label.className = "sl-thumb-num";
  label.textContent = String(index + 1);
  node.appendChild(label);
  var body = DOC.createElement("div");
  body.className = "sl-thumb-preview";
  body.textContent = preview || ("preview-" + index);
  node.appendChild(body);
  return node;
}

function fixture(count) {
  DOC.body.textContent = "";
  var app = DOC.createElement("div");
  app.id = "slides-app";
  DOC.body.appendChild(app);
  var host = DOC.createElement("div");
  host.id = "sidebar-thumbs";
  app.appendChild(host);
  var rail = DOC.createElement("div");
  rail.className = "sl-thumb-rail";
  host.appendChild(rail);
  for (var i = 0; i < count; i += 1) rail.appendChild(thumb(i));
  host.scrollTop = 0;
  host.clientHeight = 480;
  return { app: app, host: host, rail: rail };
}

var CONFIG = { selector: ".sl-thumb", threshold: 100, overscan: 2, itemHeight: 96, viewport: 480 };

test("[RUNTIME] visible range has an explicit viewport plus overscan", function () {
  var range = W.visibleRange(0, 480, 120, 96, 2);
  equal(range.start, 0, "first visible index");
  equal(range.end, 9, "last visible index");
  var deep = W.visibleRange(96 * 60, 480, 120, 96, 2);
  equal(deep.start, 58, "deep window start");
  equal(deep.end, 67, "deep window end");
  var empty = W.visibleRange(0, 480, 0, 96, 2);
  equal(empty.count, 0, "empty deck window");
});

test("[RUNTIME] a 120-slide rail mounts a bounded set, not the full deck", function () {
  var fx = fixture(120);
  var state = W.ensure(fx.host, CONFIG);
  assert(state && state.active, "rail should be windowed");
  assert(typeof W.active === "function" && W.active(fx.host),
    "sorter/outline/filmstrip ask NS.active(host) before the windowed path");
  assert(!W.active(DOC.createElement("div")), "a host without a window is not active");
  var mounted = fx.rail.querySelectorAll(".sl-thumb");
  assert(mounted.length > 0, "some thumbnails are mounted");
  assert(mounted.length <= 12, "mounted thumbnails must stay bounded, got " + mounted.length);
  equal(W.nodes(fx.host, ".sl-thumb").length, 120, "logical records keep the whole deck");
  equal(fx.host.getAttribute("data-window-total"), "120", "total is exposed for scroll extents");
  assert(fx.rail.querySelector(".sl-thumb-window-spacer-before"), "top spacer reserves hidden space");
  assert(fx.rail.querySelector(".sl-thumb-window-spacer-after"), "bottom spacer reserves hidden space");
});

test("[RUNTIME] jumping to slide 100 scrolls the rail and mounts that slide", function () {
  var fx = fixture(120);
  W.ensure(fx.host, CONFIG);
  var result = W.scrollToIndex(fx.host, 100);
  assert(result && result.index === 100, "scroll target index");
  equal(result.scrollTop, 9408, "scroll target uses the item geometry");
  assert(result.start <= 100 && result.end > 100, "target is inside the mounted window");
  var mounted = fx.rail.querySelectorAll(".sl-thumb");
  var indexes = mounted.map(function (node) { return Number(node.getAttribute("data-index")); });
  assert(indexes.indexOf(100) >= 0, "slide 100 is mounted after the jump");
  assert(mounted.length <= 12, "jump keeps the mounted set bounded");
});

test("[RUNTIME] reconcile keeps unchanged previews and replaces the edited one", function () {
  var fx = fixture(120);
  W.ensure(fx.host, CONFIG);
  W.scrollToIndex(fx.host, 100);
  var before = W.nodes(fx.host, ".sl-thumb").slice();
  fx.rail.textContent = "";
  var fresh = [];
  for (var i = 0; i < 120; i += 1) {
    fresh.push(thumb(i, i === 55 ? "edited-preview-55" : ("preview-" + i)));
    fx.rail.appendChild(fresh[fresh.length - 1]);
  }
  var result = W.reconcile(fx.host, CONFIG);
  equal(result.reused, 119, "unchanged previews are reused");
  equal(result.replaced, 1, "only the edited preview is replaced");
  equal(result.added, 0, "no new record");
  equal(result.removed, 0, "no removed record");
  var after = W.nodes(fx.host, ".sl-thumb");
  equal(after.length, 120, "record list keeps the whole deck");
  equal(after[54], before[54], "an unchanged node keeps its DOM identity");
  assert(after[55] !== before[55], "the edited node is the fresh render");
  equal(after[55].querySelector(".sl-thumb-preview").textContent, "edited-preview-55",
    "the edited preview is the one shown");
  assert(fx.rail.querySelectorAll(".sl-thumb").length <= 12, "reconcile keeps the mounted set bounded");
});

test("[RUNTIME] update of an identical preview does not touch the record node", function () {
  var fx = fixture(120);
  W.ensure(fx.host, CONFIG);
  var node = W.nodes(fx.host, ".sl-thumb")[55];
  var result = W.update(fx.host, 55, thumb(55));
  equal(result.changed, false, "identical fingerprint is a no-op");
  equal(result.reused, true, "identical fingerprint is reused");
  equal(W.nodes(fx.host, ".sl-thumb")[55], node, "record node survives the no-op");
});

test("[RUNTIME] an htmx swap reconciles the fresh render instead of re-mounting old nodes", function () {
  var fx = fixture(120);
  W.ensure(fx.host, CONFIG);
  var before = W.nodes(fx.host, ".sl-thumb").slice();
  fx.rail.textContent = "";
  for (var i = 0; i < 120; i += 1) {
    fx.rail.appendChild(thumb(i, i === 55 ? "edited-preview-55" : ("preview-" + i)));
  }
  DOC.dispatchEvent({ type: "htmx:afterSwap", detail: { target: fx.host } });
  var state = W.stateOf(fx.host);
  assert(state && state.active, "window survives the swap");
  equal(state.records.length, 120, "swap keeps the whole deck as records");
  var after = W.nodes(fx.host, ".sl-thumb");
  equal(after[54], before[54], "swap reuses the unchanged node");
  assert(after[55] !== before[55], "swap takes the edited preview");
  equal(after[55].querySelector(".sl-thumb-preview").textContent, "edited-preview-55",
    "the edited preview is shown after the swap");
  assert(fx.rail.querySelectorAll(".sl-thumb").length <= 12, "swap keeps the mount bounded");
});

test("[RUNTIME] the multi-column sorter shares the same bounded window", function () {
  DOC.body.textContent = "";
  var grid = DOC.createElement("div");
  grid.className = "sl-sorter-grid";
  DOC.body.appendChild(grid);
  for (var i = 0; i < 120; i += 1) {
    var item = DOC.createElement("div");
    item.className = "sl-sorter-item";
    item.setAttribute("data-index", String(i));
    item.textContent = "sorter-" + i;
    grid.appendChild(item);
  }
  grid.scrollTop = 0;
  grid.clientHeight = 480;
  W.ensure(grid, { selector: ".sl-sorter-item", threshold: 100, overscan: 2, itemHeight: 160, viewport: 480 });
  var mounted = grid.querySelectorAll(".sl-sorter-item");
  assert(mounted.length > 0 && mounted.length <= 8,
    "sorter mounts a bounded set, got " + mounted.length);
  equal(W.nodes(grid, ".sl-sorter-item").length, 120, "sorter keeps the full logical order");
  var target = W.scrollToIndex(grid, 100);
  assert(target.start <= 100 && target.end > 100, "sorter scrolls to the requested slide");
});

console.log("TOTAL: " + (PASS + FAIL) + " | PASS: " + PASS + " | FAIL: " + FAIL);
process.exitCode = FAIL > 0 ? 1 : 0;
