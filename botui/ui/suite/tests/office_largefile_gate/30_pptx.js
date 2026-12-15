"use strict";

/*
 * #3700 — executable size/limit assertions for the 100-slide PPTX fixture.
 *
 * The fixture is a generated PPTX package with 100 slide parts and mixed
 * native content (50 tables + 50 charts). The shipped thumbnail/sorter window
 * must stay inactive below its 100-item threshold, then mount a bounded set and
 * jump to a deep slide without materializing the whole deck.
 */

var h = require("./00_gate");
var f = require("./00_fixtures");
var docs = require("../webtest-docs-large/00_harness");
var slidesDom = require("../webtest-slides-outline/00_dom");

var PPTX_MAX_MOUNTED_THUMBS = 12;
var PPTX_MAX_MOUNTED_SORTER = 8;
var PPTX_TARGET_BYTES = 100000;
var THRESHOLD = 100;
var OVERSCAN = 2;
var ITEM_HEIGHT = 96;
var VIEWPORT = 480;

var MODULES = [
  "slides/modules/91a_thumb_window.js",
  "slides/modules/91d_thumb_window_dom.js",
  "slides/modules/91e_thumb_window_bind.js",
];

var DOC = slidesDom.document;

function makeWindow() {
  return {
    setTimeout: function () { return 1; },
    clearTimeout: function () {},
    setInterval: function () { return 1; },
    clearInterval: function () {},
    addEventListener: function () {},
    removeEventListener: function () {},
    location: { href: "" },
  };
}

function loadWindow() {
  var win = makeWindow();
  var sandbox = {
    window: win,
    document: DOC,
    console: { log: function () {}, warn: function () {}, error: function () {} },
  };
  docs.loadModules(MODULES, sandbox);
  return win.GBSlidesThumbWindow;
}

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
  for (var index = 0; index < count; index += 1) rail.appendChild(thumb(index));
  host.scrollTop = 0;
  host.clientHeight = VIEWPORT;
  return { app: app, host: host, rail: rail };
}

function config() {
  return { selector: ".sl-thumb", threshold: THRESHOLD, overscan: OVERSCAN, itemHeight: ITEM_HEIGHT, viewport: VIEWPORT };
}

h.test("PPTX package has 100 slide parts with mixed tables and charts", function () {
  var full = f.buildPptx(f.PPTX_SLIDES);
  var control = f.buildPptx(f.PPTX_CONTROL_SLIDES);
  h.equal(full.counts.slides, 100, "100-slide package slide parts");
  h.equal(full.counts.charts, 50, "50 native chart parts");
  h.equal(full.counts.tables, 50, "50 native table bodies");
  h.equal(control.counts.slides, 50, "control package slide parts");
  h.equal(control.counts.charts + control.counts.tables, 50, "control mixed media count");
  h.atLeast(full.compressedBytes, PPTX_TARGET_BYTES, "100-slide package bytes");
  h.equal(full.sha256.length, 64, "100-slide SHA-256");
  h.assert(full.sha256 !== control.sha256, "100-slide and 50-slide packages differ");
  h.metric("pptx-100-slides", {
    slides: full.counts.slides,
    tables: full.counts.tables,
    charts: full.counts.charts,
    packageBytes: full.compressedBytes,
    expandedBytes: full.expandedBytes,
    entries: full.archiveEntries,
    sha256: full.sha256,
  });
});

h.test("PPTX control below the 100-slide limit keeps the full rail", function () {
  var W = loadWindow();
  var fx = fixture(f.PPTX_CONTROL_SLIDES);
  var state = W.ensure(fx.host, config());
  h.equal(state, null, "50 slides stay below the 100-item threshold");
  h.equal(W.nodes(fx.host, ".sl-thumb").length, 50, "control keeps all 50 slides");
  h.assert(!fx.host.getAttribute("data-window-total"), "control has no window total");
  h.metric("pptx-50-slides-control", { slides: 50, mounted: fx.rail.querySelectorAll(".sl-thumb").length });
});

h.test("PPTX 100-slide rail mounts a bounded thumbnail set", function () {
  var W = loadWindow();
  var fx = fixture(f.PPTX_SLIDES);
  var state = W.ensure(fx.host, config());
  h.assert(state && state.active, "100 slides activate the window");
  var mounted = fx.rail.querySelectorAll(".sl-thumb").length;
  h.atMost(mounted, PPTX_MAX_MOUNTED_THUMBS, "mounted thumbnail cap");
  h.assert(mounted > 0, "the first viewport mounts thumbnails");
  h.equal(W.nodes(fx.host, ".sl-thumb").length, 100, "logical records keep the whole deck");
  h.equal(fx.host.getAttribute("data-window-total"), "100", "window total exposes the deck size");
  h.assert(fx.rail.querySelector(".sl-thumb-window-spacer-before"), "top spacer reserves hidden space");
  h.assert(fx.rail.querySelector(".sl-thumb-window-spacer-after"), "bottom spacer reserves hidden space");
  h.metric("pptx-100-window", {
    slides: 100,
    mounted: mounted,
    maxMountedThumbs: PPTX_MAX_MOUNTED_THUMBS,
    total: fx.host.getAttribute("data-window-total"),
  });
});

h.test("PPTX jump to slide 95 stays bounded and mounts the target", function () {
  var W = loadWindow();
  var fx = fixture(f.PPTX_SLIDES);
  W.ensure(fx.host, config());
  var result = W.scrollToIndex(fx.host, 95);
  h.assert(result && result.index === 95, "scroll target index");
  h.assert(result.start <= 95 && result.end > 95, "target is inside the mounted window");
  var mounted = fx.rail.querySelectorAll(".sl-thumb");
  var indexes = mounted.map(function (node) { return Number(node.getAttribute("data-index")); });
  h.assert(indexes.indexOf(95) >= 0, "slide 95 is mounted after the jump");
  h.atMost(mounted.length, PPTX_MAX_MOUNTED_THUMBS, "jump keeps the mounted set bounded");
  h.metric("pptx-100-jump", {
    target: result.index,
    scrollTop: result.scrollTop,
    start: result.start,
    end: result.end,
    mounted: mounted.length,
  });
});

h.test("PPTX sorter shares the bounded window for 100 slides", function () {
  var W = loadWindow();
  DOC.body.textContent = "";
  var grid = DOC.createElement("div");
  grid.className = "sl-sorter-grid";
  DOC.body.appendChild(grid);
  for (var index = 0; index < 100; index += 1) {
    var item = DOC.createElement("div");
    item.className = "sl-sorter-item";
    item.setAttribute("data-index", String(index));
    item.textContent = "sorter-" + index;
    grid.appendChild(item);
  }
  grid.scrollTop = 0;
  grid.clientHeight = VIEWPORT;
  W.ensure(grid, { selector: ".sl-sorter-item", threshold: THRESHOLD, overscan: OVERSCAN, itemHeight: 160, viewport: VIEWPORT });
  var mounted = grid.querySelectorAll(".sl-sorter-item");
  h.assert(mounted.length > 0, "sorter mounts a viewport");
  h.atMost(mounted.length, PPTX_MAX_MOUNTED_SORTER, "sorter mounted cap");
  h.equal(W.nodes(grid, ".sl-sorter-item").length, 100, "sorter keeps the full logical order");
  var target = W.scrollToIndex(grid, 95);
  h.assert(target.start <= 95 && target.end > 95, "sorter scrolls to the requested slide");
  h.metric("pptx-100-sorter", { mounted: mounted.length, start: target.start, end: target.end });
});
