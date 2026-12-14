"use strict";
/*
 * #3661 — windows must open and stay inside the workspace, not the viewport.
 *
 * The window manager positions windows relative to #desktop-content, so both
 * the default/explicit size and the clamp have to use the workspace rect. A
 * 1280px viewport with a 1232px workspace used to open a 1240px Sheet at the
 * cascade offset and leave its right/bottom edge outside the workspace.
 *
 * The live repro also covers the menu path with explicit geometry, two windows,
 * a maximized sibling (the old clamp skipped *every* window when Chat was
 * maximized) and a snapped window.
 *
 * Offline only: drives the shipped modules in the shared tiny DOM. No server,
 * browser, network or cargo is used.
 *
 * Run: node botui/ui/suite/tests/issue_3661_offline.js
 */
var fs = require("fs");
var path = require("path");
var h = require("./shared_ui_harness");

var test = h.test;
var assert = h.assert;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;
var flush = h.flush;
var WINDOWS = ["sheet", "xrm"];
var EPSILON = 0.5;
// Live desktop geometry from #3661: 1280x800 viewport, workspace starts at
// x=48 (sidebar) and is 1232x800.
var LIVE_VIEWPORT = { width: 1280, height: 800 };
var LIVE_WORKSPACE = rectOf(48, 0, 1232, 800);
var LIVE_WINDOW = { width: 1240, height: 704 };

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

function openWorkspace(viewport, wsRect) {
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
    el.insertAdjacentHTML = function () {};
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
  load("js/window-manager/05_start_menu.js", sandbox);
  load("js/window-manager/06_deeplinks.js", sandbox);
  // #3742 moved snap geometry into its own module; load it when the tree has it
  // so the snap test drives the shipped implementation.
  var snapGeometry = path.join(__dirname, "..", "js", "window-manager", "03b_snap_geometry.js");
  if (fs.existsSync(snapGeometry)) load("js/window-manager/03b_snap_geometry.js", sandbox);

  var WM = sandbox.context.__GBWindowManager;
  var proto = WM.WindowManager.prototype;
  proto.focus = function () {};
  proto._makeDraggable = function () {};
  proto._makeResizable = function () {};
  proto._addTaskbarDockItem = function () {};
  proto._trackRecent = function () {};
  proto._applyWindowPreference = function () {};
  proto._statusBarInit = function () {};

  return { doc: doc, sandbox: sandbox, manager: new WM.WindowManager() };
}

/* Mimic `toggleMaximize("chat")`: a maximized sibling sets the body flag and
 * owns 100% of the workspace. The old clamp treated that flag as "skip every
 * window", which is the live #3661 position bug. */
function maximizeChat(env) {
  env.manager.open("chat", "Chat", "", { noStatusBar: true });
  flush(env.sandbox);
  var chat = env.doc.getElementById("window-chat");
  chat.classList.add("window-maximized-target");
  chat.style.left = "0";
  chat.style.top = "0";
  chat.style.width = "100%";
  chat.style.height = "100%";
  env.doc.body.classList.add("window-maximized");
  return chat;
}

function launchFromMenu(env, id, title, opts) {
  env.manager.launchFromMenu(id, title, opts);
  flush(env.sandbox);
  var el = env.doc.getElementById("window-" + id);
  assert(el, "window-" + id + " exists");
  return el;
}

function openDirect(env, id) {
  env.manager.open(id, id, "", { noStatusBar: true });
  flush(env.sandbox);
  var el = env.doc.getElementById("window-" + id);
  assert(el, "window-" + id + " exists");
  return el;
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

function assertRect(el, expected, label) {
  var rect = el.getBoundingClientRect();
  ["left", "top", "right", "bottom", "width", "height"].forEach(function (key) {
    assert(Math.abs(rect[key] - expected[key]) <= EPSILON,
      label + " " + key + ": expected " + expected[key] + ", got " + rect[key]);
  });
}

test("a 1000px workspace inside a 1280px viewport keeps Sheet and XRM inside", function () {
  var viewport = { width: 1280, height: 900 };
  var wsRect = rectOf(0, 0, 1000, 900);
  WINDOWS.forEach(function (id) {
    var env = openWorkspace(viewport, wsRect);
    assertInside(openDirect(env, id), wsRect, id + " at 1280x900");
  });
});

test("a 390px viewport keeps Sheet and XRM inside the workspace", function () {
  var viewport = { width: 390, height: 844 };
  // Compact chrome (header above, taskbar below) leaves a shorter workspace.
  var wsRect = rectOf(0, 56, 390, 720);
  WINDOWS.forEach(function (id) {
    var env = openWorkspace(viewport, wsRect);
    var el = openDirect(env, id);
    assertInside(el, wsRect, id + " at 390x844");
    assert(el.classList.contains("gb-window-sheet"),
      id + " uses the compact sheet layout at 390px");
  });
});

test("the clamp shrinks an oversized window and re-anchors it inside the workspace", function () {
  var wsRect = rectOf(0, 0, 1000, 900);
  var env = openWorkspace({ width: 1280, height: 900 }, wsRect);
  var el = openDirect(env, "xrm");
  // Force a viewport-sized window at the old 180px cascade offset, then run
  // only the clamp: this isolates 03_window_chrome.js from the default sizing.
  el.style.width = "1240px";
  el.style.height = "820px";
  el.style.left = "180px";
  el.style.top = "120px";
  env.manager._clampWindowIntoView("xrm");
  var rect = el.getBoundingClientRect();
  assertInside(el, wsRect, "clamped XRM at 1280x900");
  assert(rect.width <= 1000 - 8 * 2, "XRM is clamped to the workspace width");
  assert(rect.right < 1200, "XRM no longer reaches the 1280px viewport edge");
});

test("live repro: launchFromMenu Sheet {width:1240,height:704} on a maximized Chat", function () {
  var env = openWorkspace(LIVE_VIEWPORT, LIVE_WORKSPACE);
  maximizeChat(env);
  var el = launchFromMenu(env, "sheet", "Sheets", LIVE_WINDOW);
  // Workspace right/bottom minus the 8px margin:
  //   left   = 1232 - 8 - (1232 - 16) = 8   -> viewport x = 48 + 8 = 56
  //   top    = 800 - 8 - 704 = 88
  //   right  = 56 + 1216 = 1272
  //   bottom = 88 + 704 = 792
  assertRect(el, { left: 56, top: 88, right: 1272, bottom: 792, width: 1216, height: 704 },
    "menu Sheet at 1280x800");
  assertInside(el, LIVE_WORKSPACE, "menu Sheet at 1280x800");
});

test("two menu-launched windows are both clamped against the workspace", function () {
  var env = openWorkspace(LIVE_VIEWPORT, LIVE_WORKSPACE);
  maximizeChat(env);
  var sheet = launchFromMenu(env, "sheet", "Sheets", LIVE_WINDOW);
  var xrm = launchFromMenu(env, "xrm", "XRM", LIVE_WINDOW);
  assertRect(sheet, { left: 56, top: 88, right: 1272, bottom: 792, width: 1216, height: 704 },
    "first menu window");
  assertRect(xrm, { left: 56, top: 88, right: 1272, bottom: 792, width: 1216, height: 704 },
    "second menu window");
  assertInside(sheet, LIVE_WORKSPACE, "first menu window");
  assertInside(xrm, LIVE_WORKSPACE, "second menu window");
});

test("a snapped window also ends inside the workspace", function () {
  var env = openWorkspace(LIVE_VIEWPORT, LIVE_WORKSPACE);
  var el = openDirect(env, "xrm");
  env.manager.snapWindow("xrm", "right");
  // #3742 keeps the snapped 4px gutter authoritative, so the right half stays
  // at style left 620 / w 608 (viewport 668..1276) inside the 1232px workspace;
  // the viewport max-height caps it at 800 - 30 - 24 = 746. #3661's guarantee is
  // that the result is workspace-bounded even when the snap runs after a launch.
  assertRect(el, { left: 668, top: 4, right: 1276, bottom: 750, width: 608, height: 746 },
    "snapped XRM");
  assertInside(el, LIVE_WORKSPACE, "snapped XRM");
});

h.finish();
