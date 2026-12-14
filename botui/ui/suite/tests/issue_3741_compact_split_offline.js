#!/usr/bin/env node
"use strict";

/*
 * #3741 — a phone shows one active app with an in-viewport switcher. The other
 * windows stay mounted, and widening restores the previous split with the
 * exact rects it had before the compact pass.
 *
 * Offline only: the shipped window-manager modules run in the shared tiny DOM.
 * No server, browser, network or cargo is used.
 *
 * Run: node botui/ui/suite/tests/issue_3741_compact_split_offline.js
 */
var fs = require("fs");
var path = require("path");
var h = require("./shared_ui_harness");

var SUITE = path.resolve(__dirname, "..");
var ROOT = path.resolve(__dirname, "../../../..");
var EPSILON = 0.5;

function rectOf(left, top, width, height) {
  return {
    left: left,
    top: top,
    width: width,
    height: height,
    right: left + width,
    bottom: top + height,
    x: left,
    y: top,
  };
}

function cssLength(value) {
  if (value === undefined || value === null || value === "") return 0;
  var match = /^(-?[\d.]+)px$/.exec(String(value).trim());
  return match ? parseFloat(match[1]) : 0;
}

function measureWindow(el, viewport, bounds) {
  var width = cssLength(el.style.width);
  var height = cssLength(el.style.height);
  return rectOf(
    bounds.left + (parseFloat(el.style.left) || 0),
    bounds.top + (parseFloat(el.style.top) || 0),
    width,
    height,
  );
}

function scenario(viewport, bounds, ids) {
  var doc = h.makeDocument();
  doc.querySelector = function () { return null; };
  var sandbox = h.makeSandbox(doc);
  var ctx = sandbox.context;
  ctx.innerWidth = viewport.width;
  ctx.innerHeight = viewport.height;
  ctx.location = { search: "", href: "", pathname: "/" };
  ctx.URLSearchParams = URLSearchParams;
  ctx.fetch = function () {
    return { then: function () { return this; }, catch: function () { return this; } };
  };

  var workspace = doc.createElement("main");
  workspace.id = "desktop-content";
  workspace.className = "workspace-v15";
  workspace.getBoundingClientRect = function () { return bounds; };
  doc.body.appendChild(workspace);

  var createElement = doc.createElement;
  doc.createElement = function (tag) {
    var el = createElement(tag);
    el.getBoundingClientRect = function () {
      if (el.id === "desktop-content") return bounds;
      if (/^window-/.test(el.id)) return measureWindow(el, viewport, bounds);
      return rectOf(0, 0, 0, 0);
    };
    return el;
  };

  h.load("js/window-manager/01_registry.js", sandbox);
  h.load("js/window-manager/02_class_core.js", sandbox);
  h.load("js/window-manager/03_window_chrome.js", sandbox);
  h.load("js/window-manager/04_window_state.js", sandbox);
  h.load("js/window-manager/09_compact_split.js", sandbox);

  var WM = ctx.__GBWindowManager;
  var proto = WM.WindowManager.prototype;
  proto._addTaskbarDockItem = function () {};
  proto._makeDraggable = function () {};
  proto._makeResizable = function () {};
  proto._applyWindowPreference = function () {};
  proto._statusBarInit = function () {};
  proto._trackRecent = function () {};

  var manager = new WM.WindowManager();
  ids.forEach(function (id) {
    manager.open(id, id, "", { noStatusBar: true });
  });
  return { doc: doc, sandbox: sandbox, manager: manager, WM: WM, viewport: viewport, bounds: bounds };
}

function resize(run, width, height, left, top) {
  run.viewport.width = width;
  run.viewport.height = height;
  run.sandbox.context.innerWidth = width;
  run.sandbox.context.innerHeight = height;
  run.bounds.left = left;
  run.bounds.top = top;
  run.bounds.width = width;
  run.bounds.height = height;
  run.bounds.right = left + width;
  run.bounds.bottom = top + height;
}

function element(run, id) {
  return run.doc.getElementById("window-" + id);
}

function windowRecord(run, id) {
  return run.manager.openWindows.filter(function (rec) { return rec.id === id; })[0];
}

function visible(run) {
  return run.manager.openWindows.filter(function (rec) {
    var el = element(run, rec.id);
    return el && el.style.display !== "none";
  }).map(function (rec) { return rec.id; });
}

function switcherButtons(run) {
  var host = run.doc.getElementById("gb-app-switcher");
  if (!host) return [];
  return host.children.filter(function (node) {
    return (node.className || "").indexOf("gb-app-switcher-btn") !== -1;
  });
}

function assertVisibleStyle(run, id, saved, label) {
  var el = element(run, id);
  h.assert(el && el.style.display !== "none", label + ": " + id + " is visible");
  ["left", "top", "width", "height"].forEach(function (key) {
    var got = cssLength(el.style[key]);
    var want = cssLength(saved[key]);
    h.assert(Math.abs(got - want) <= EPSILON,
      label + ": " + id + " " + key + " restored " + got + "px (want " + want + "px)");
  });
}

h.test("390px starts in single-app mode with a switcher and both windows mounted", function () {
  var run = scenario(
    { width: 390, height: 844 },
    rectOf(0, 56, 390, 720),
    ["drive", "docs"],
  );
  h.assert(run.manager.openWindows.length === 2, "both windows are still in the manager");
  h.assert(!!element(run, "drive") && !!element(run, "docs"), "both window elements exist");
  h.assert(run.manager._isCompactLayout(), "390px enters compact layout");
  h.assert(run.doc.documentElement.dataset.gbLayout === "single",
    "the document advertises data-gb-layout=single");
  var shown = visible(run);
  h.assert(shown.length === 1, "exactly one app is active (got " + shown.join(",") + ")");
  var parked = run.manager.openWindows.filter(function (rec) { return rec.id !== shown[0]; })[0];
  var parkedEl = element(run, parked.id);
  h.assert(parkedEl.style.display === "none", "the other app is parked with display:none");
  h.assert(parkedEl.classList.contains("gb-window-parked"), "the parked app keeps its class");
  h.assert(parkedEl.getAttribute("aria-hidden") === "true", "the parked app is hidden from AT");
  h.assert(parkedEl.inert === true, "the parked app is inert");
  var buttons = switcherButtons(run);
  h.assert(buttons.length === 2, "the switcher lists both apps (got " + buttons.length + ")");
  h.assert(buttons.some(function (button) { return button.getAttribute("aria-selected") === "true"; }),
    "the active app is selected in the switcher");

  // Widening from the phone width restores both apps with the rects saved when
  // compact mode parked the second one.
  var saved = run.manager._compactLayout.styles;
  resize(run, 1280, 900, 0, 0);
  run.manager._syncCompactLayout();
  h.assert(!run.manager._isCompactLayout(), "1280px leaves compact layout");
  h.assert(visible(run).length === 2, "both apps are visible again");
  assertVisibleStyle(run, "drive", saved.drive, "390 to 1280");
  assertVisibleStyle(run, "docs", saved.docs, "390 to 1280");
});

h.test("the switcher moves the active app without destroying either window", function () {
  var run = scenario(
    { width: 390, height: 844 },
    rectOf(0, 56, 390, 720),
    ["mail", "xrm"],
  );
  var first = visible(run)[0];
  var buttons = switcherButtons(run);
  var other = buttons.filter(function (button) {
    return button.getAttribute("data-app-id") !== first;
  })[0];
  h.assert(!!other, "the parked app has a switcher button");
  var otherId = other.getAttribute("data-app-id");
  other.click();
  h.assert(run.manager._isCompactLayout(), "the switcher keeps compact mode");
  h.assert(visible(run)[0] === otherId, "the clicked app becomes the only active app");
  h.assert(run.manager.openWindows.length === 2, "switching did not destroy the other app");
  h.assert(element(run, first).style.display === "none", "the previous app is parked");
  h.assert(switcherButtons(run).filter(function (button) {
    return button.getAttribute("data-app-id") === otherId;
  })[0].getAttribute("aria-selected") === "true", "the switcher marks the new app");
  run.manager.toggleMinimize(first);
  h.assert(visible(run)[0] === first, "the taskbar/dock entry brings the parked app back");
  h.assert(element(run, otherId).style.display === "none", "the previous app is parked again");
});

h.test("a desktop split shrinks to one app at 390 and restores the saved rects at 1280", function () {
  var run = scenario(
    { width: 1280, height: 900 },
    rectOf(0, 0, 1000, 900),
    ["mail", "docs"],
  );
  var saved = {};
  ["mail", "docs"].forEach(function (id, index) {
    var el = element(run, id);
    el.style.left = (index ? 504 : 4) + "px";
    el.style.top = "4px";
    el.style.width = "492px";
    el.style.height = "884px";
    el.style.borderRadius = "0";
    saved[id] = {
      left: el.style.left,
      top: el.style.top,
      width: el.style.width,
      height: el.style.height,
    };
    windowRecord(run, id).snapLayout = index ? "right" : "left";
  });
  h.assert(!run.manager._isCompactLayout(), "1280px keeps the two-pane split");

  resize(run, 390, 844, 0, 56);
  run.manager._syncCompactLayout();
  h.assert(run.manager._isCompactLayout(), "the split no longer fits at 390px");
  h.assert(visible(run).length === 1, "one pane stays active at 390px");
  h.assert(switcherButtons(run).length === 2, "the switcher offers the parked pane");
  h.assert(run.manager.openWindows.length === 2, "the parked pane is not destroyed");

  resize(run, 1280, 900, 0, 0);
  run.manager._syncCompactLayout();
  h.assert(!run.manager._isCompactLayout(), "1280px leaves compact layout");
  h.assert(run.doc.documentElement.dataset.gbLayout === undefined,
    "the single-layout marker is gone");
  var switcher = run.doc.getElementById("gb-app-switcher");
  h.assert(!switcher || run.doc.body.children.indexOf(switcher) === -1,
    "the switcher is removed");
  assertVisibleStyle(run, "mail", saved.mail, "widened split");
  assertVisibleStyle(run, "docs", saved.docs, "widened split");
  h.assert(run.manager.openWindows.length === 2, "the same two apps are restored");
  h.assert(windowRecord(run, "mail").snapLayout === "left" &&
    windowRecord(run, "docs").snapLayout === "right",
    "the original split sides are preserved");
});

h.test("desktop layout ships the compact CSS and loads the module", function () {
  var desktop = fs.readFileSync(path.join(ROOT, "botui/ui/suite/desktop.html"), "utf8");
  var css = fs.readFileSync(path.join(SUITE, "js/multitasking.css"), "utf8");
  h.assert(desktop.indexOf("09_compact_split.js") !== -1,
    "desktop.html loads the compact split module");
  h.assert(/\[data-gb-layout="single"\]\s*:is\(\.window-resize-grip/.test(css),
    "single layout hides the resize/snap controls");
  h.assert(/\.gb-app-switcher\s*\{[\s\S]*?position:\s*fixed[\s\S]*?bottom:\s*calc\(/.test(css),
    "the switcher is pinned inside the viewport above the taskbar");
  h.assert(/\.gb-app-switcher-btn\s*\{[\s\S]*?min-height:\s*44px/.test(css),
    "the switcher keeps 44px touch targets");
  var registry = fs.readFileSync(path.join(SUITE, "js/window-manager/01_registry.js"), "utf8");
  h.assert(/LAYOUT_LIMITS/.test(registry) && /minPaneWidth/.test(registry),
    "the registry publishes split minimums");
});

h.finish();
