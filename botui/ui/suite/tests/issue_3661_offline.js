"use strict";
/*
 * #3661 — windows must open inside the workspace, not the viewport.
 *
 * The window manager positions windows relative to #desktop-content, so both
 * the default size and the clamp have to use the workspace rect. A 1280px
 * viewport with a 1000px workspace used to open a 1240px window whose right
 * edge sat 240px outside the workspace; a narrow viewport used to size the
 * sheet against the full viewport height.
 *
 * Offline only: drives the shipped modules in the shared tiny DOM. No server,
 * browser, network or cargo is used.
 *
 * Run: node botui/ui/suite/tests/issue_3661_offline.js
 */
var h = require("./shared_ui_harness");

var test = h.test;
var assert = h.assert;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;
var flush = h.flush;
var WINDOWS = ["sheet", "xrm"];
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

/* Evaluate the CSS lengths the window manager writes: `984px`,
 * `min(1260px, calc(100vw - 40px))`, `calc(100vh - 96px)`. */
function cssLength(value, viewport) {
  if (value === undefined || value === null || value === "") return null;
  var text = String(value).trim();

  function term(expression) {
    var expr = String(expression).trim();
    var calc = /^calc\((.*)\)$/.exec(expr);
    if (calc) expr = calc[1].trim();
    var subtraction = /^([\d.]+)(vw|vh)\s*-\s*([\d.]+)px$/.exec(expr);
    if (subtraction) {
      var base = subtraction[2] === "vw" ? viewport.width : viewport.height;
      return parseFloat(subtraction[1]) * base / 100 - parseFloat(subtraction[3]);
    }
    var pixels = /^([\d.]+)px$/.exec(expr);
    if (pixels) return parseFloat(pixels[1]);
    return null;
  }

  var minimum = /^min\((.*)\)$/.exec(text);
  if (minimum) {
    var values = minimum[1].split(",").map(term);
    if (values.some(function (number) { return number === null; })) return null;
    return Math.min.apply(Math, values);
  }
  return term(text);
}

function measureWindow(el, viewport, wsRect) {
  var width = cssLength(el.style.width, viewport);
  var height = cssLength(el.style.height, viewport);
  if (width === null) width = Math.min(1120, Math.max(360, viewport.width * 0.74));
  if (height === null) height = Math.min(760, Math.max(320, viewport.height * 0.64));
  // Shipped .window-element-glass constraints.
  width = Math.max(320, Math.min(width, viewport.width - 24));
  height = Math.max(240, Math.min(height, viewport.height - 54));
  var maxWidth = cssLength(el.style.maxWidth, viewport);
  var maxHeight = cssLength(el.style.maxHeight, viewport);
  if (maxWidth !== null) width = Math.min(width, maxWidth);
  if (maxHeight !== null) height = Math.min(height, maxHeight);
  return rectOf(
    wsRect.left + (parseFloat(el.style.left) || 0),
    wsRect.top + (parseFloat(el.style.top) || 0),
    width,
    height,
  );
}

function openInScenario(viewport, wsRect, id) {
  var doc = makeDocument();
  doc.querySelector = function () { return null; };
  var sandbox = makeSandbox(doc);
  sandbox.context.innerWidth = viewport.width;
  sandbox.context.innerHeight = viewport.height;
  sandbox.context.location = { search: "", href: "", pathname: "/" };
  sandbox.context.URLSearchParams = URLSearchParams;
  sandbox.context.fetch = function () {
    return { then: function () { return this; }, catch: function () { return this; } };
  };

  var workspace = doc.createElement("main");
  workspace.id = "desktop-content";
  workspace.className = "workspace-v15";
  workspace.getBoundingClientRect = function () { return wsRect; };
  doc.body.appendChild(workspace);

  var createElement = doc.createElement;
  doc.createElement = function (tag) {
    var el = createElement(tag);
    el.getBoundingClientRect = function () {
      if (el.id === "desktop-content") return wsRect;
      if (/^window-/.test(el.id)) return measureWindow(el, viewport, wsRect);
      return rectOf(0, 0, 0, 0);
    };
    return el;
  };

  load("js/window-manager/01_registry.js", sandbox);
  load("js/window-manager/02_class_core.js", sandbox);
  load("js/window-manager/03_window_chrome.js", sandbox);

  var WM = sandbox.context.__GBWindowManager;
  var proto = WM.WindowManager.prototype;
  proto.focus = function () {};
  proto._makeDraggable = function () {};
  proto._makeResizable = function () {};
  proto._addTaskbarDockItem = function () {};
  proto._trackRecent = function () {};
  proto._applyWindowPreference = function () {};
  proto._statusBarInit = function () {};

  var manager = new WM.WindowManager();
  manager.open(id, id, "", { noStatusBar: true });
  flush(sandbox);

  var el = doc.getElementById("window-" + id);
  assert(el, "window-" + id + " exists");
  return { el: el, manager: manager };
}

function assertInside(el, wsRect, label) {
  var rect = el.getBoundingClientRect();
  var box = "[" + Math.round(rect.left) + "," + Math.round(rect.top) + " " +
    Math.round(rect.width) + "x" + Math.round(rect.height) + "]";
  assert(rect.left >= wsRect.left - EPSILON,
    label + " left " + box + " starts before the workspace");
  assert(rect.top >= wsRect.top - EPSILON,
    label + " top " + box + " starts above the workspace");
  assert(rect.right <= wsRect.right + EPSILON,
    label + " right " + box + " exceeds workspace right " + wsRect.right);
  assert(rect.bottom <= wsRect.bottom + EPSILON,
    label + " bottom " + box + " exceeds workspace bottom " + wsRect.bottom);
}

test("a 1000px workspace inside a 1280px viewport keeps Sheet and XRM inside", function () {
  var viewport = { width: 1280, height: 900 };
  var wsRect = rectOf(0, 0, 1000, 900);
  WINDOWS.forEach(function (id) {
    var opened = openInScenario(viewport, wsRect, id);
    assertInside(opened.el, wsRect, id + " at 1280x900");
  });
});

test("a 390px viewport keeps Sheet and XRM inside the workspace", function () {
  var viewport = { width: 390, height: 844 };
  // Compact chrome (header above, taskbar below) leaves a shorter workspace.
  var wsRect = rectOf(0, 56, 390, 720);
  WINDOWS.forEach(function (id) {
    var opened = openInScenario(viewport, wsRect, id);
    assertInside(opened.el, wsRect, id + " at 390x844");
    assert(opened.el.classList.contains("gb-window-sheet"),
      id + " uses the compact sheet layout at 390px");
  });
});

test("the clamp shrinks an oversized window and re-anchors it inside the workspace", function () {
  var viewport = { width: 1280, height: 900 };
  var wsRect = rectOf(0, 0, 1000, 900);
  var opened = openInScenario(viewport, wsRect, "xrm");
  // Force a viewport-sized window at the old 180px cascade offset, then run
  // only the clamp: this isolates 03_window_chrome.js from the default sizing.
  opened.el.style.width = "1240px";
  opened.el.style.height = "820px";
  opened.el.style.left = "180px";
  opened.el.style.top = "120px";
  opened.manager._clampWindowIntoView("xrm");
  var rect = opened.el.getBoundingClientRect();
  assertInside(opened.el, wsRect, "clamped XRM at 1280x900");
  assert(rect.width <= 1000 - 8 * 2, "XRM is clamped to the workspace width");
  assert(rect.right < 1200, "XRM no longer reaches the 1280px viewport edge");
});

h.finish();
