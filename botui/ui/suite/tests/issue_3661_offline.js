"use strict";
/*
 * #3661 — windows must open and stay inside the workspace, not the viewport.
 *
 * The window manager positions windows relative to #desktop-content, so the
 * default/explicit size and the clamp must use the workspace client box. The
 * clamp also must not measure the `winOpenIn` transform: at 0.98 scale a
 * 1216px window measured ~1192px and its left landed at 20px instead of 8px.
 *
 * The live repro covers the menu path with explicit geometry, no geometry, two
 * windows, a maximized sibling, a workspace border/scrollbar inset and a snap.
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
// Live desktop geometry: 1280x800 viewport, workspace starts at x=48 (sidebar).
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

/* Layout size (transform-free), matching the shipped border-box CSS. */
function layoutSize(el, viewport) {
  var width = cssLength(el.style.width, viewport);
  var height = cssLength(el.style.height, viewport);
  if (width === null) width = Math.min(1120, Math.max(360, viewport.width * 0.74));
  if (height === null) height = Math.min(760, Math.max(320, viewport.height * 0.64));
  width = Math.max(320, Math.min(width, viewport.width - 24));
  height = Math.max(240, Math.min(height, viewport.height - 54));
  var maxWidth = cssLength(el.style.maxWidth, viewport);
  var maxHeight = cssLength(el.style.maxHeight, viewport);
  if (maxWidth !== null) width = Math.min(width, maxWidth);
  if (maxHeight !== null) height = Math.min(height, maxHeight);
  return { width: width, height: height };
}

function layoutRect(el, viewport, env) {
  var size = layoutSize(el, viewport);
  var originLeft = env.wsRect.left + (env.clientLeft || 0);
  var originTop = env.wsRect.top + (env.clientTop || 0);
  return rectOf(
    originLeft + (parseFloat(el.style.left) || 0),
    originTop + (parseFloat(el.style.top) || 0),
    size.width,
    size.height,
  );
}

/* `winOpenIn` runs from translateY(6px) scale(0.98). The clamp used to read
 * this rect and under-measure the window by 12px at the start of the animation. */
function animatedRect(el, viewport, env) {
  var size = layoutSize(el, viewport);
  var scale = 0.98;
  var originLeft = env.wsRect.left + (env.clientLeft || 0);
  var originTop = env.wsRect.top + (env.clientTop || 0);
  return rectOf(
    originLeft + (parseFloat(el.style.left) || 0) + (size.width - size.width * scale) / 2,
    originTop + (parseFloat(el.style.top) || 0) + 6 + (size.height - size.height * scale) / 2,
    size.width * scale,
    size.height * scale,
  );
}

function openWorkspace(viewport, wsRect, inset, withTaskbar) {
  inset = inset || {};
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
  if (withTaskbar) {
    // Live desktop: a 30px taskbar overlays the workspace bottom (top 771 at
    // 1280x800), so the usable height is 800 - 30 - 2*8 = 754/755.
    var taskbar = doc.createElement("div");
    taskbar.id = "taskbar";
    taskbar.getBoundingClientRect = function () {
      return rectOf(0, wsRect.bottom - 29, viewport.width, 29);
    };
    doc.body.appendChild(taskbar);
  }

  var workspace = doc.createElement("main");
  workspace.id = "desktop-content";
  workspace.className = "workspace-v15";
  workspace.getBoundingClientRect = function () { return wsRect; };
  workspace.clientLeft = inset.left || 0;
  workspace.clientTop = inset.top || 0;
  workspace.clientWidth = inset.width || wsRect.width;
  workspace.clientHeight = inset.height || wsRect.height;
  doc.body.appendChild(workspace);

  var env = {
    doc: doc,
    workspace: workspace,
    wsRect: wsRect,
    clientLeft: workspace.clientLeft,
    clientTop: workspace.clientTop,
    animating: false,
  };

  var createElement = doc.createElement;
  doc.createElement = function (tag) {
    var el = createElement(tag);
    el.insertAdjacentHTML = function () {};
    Object.defineProperty(el, "offsetWidth", {
      get: function () { return layoutSize(el, viewport).width; },
    });
    Object.defineProperty(el, "offsetHeight", {
      get: function () { return layoutSize(el, viewport).height; },
    });
    el.getBoundingClientRect = function () {
      if (el.id === "desktop-content") return wsRect;
      if (/^window-/.test(el.id)) {
        return env.animating ? animatedRect(el, viewport, env) : layoutRect(el, viewport, env);
      }
      return rectOf(0, 0, 0, 0);
    };
    return el;
  };

  load("js/window-manager/01_registry.js", sandbox);
  load("js/window-manager/02_class_core.js", sandbox);
  load("js/window-manager/03_window_chrome.js", sandbox);
  load("js/window-manager/05_start_menu.js", sandbox);
  load("js/window-manager/06_deeplinks.js", sandbox);
  // #3742 moved snap geometry into its own module; load it when the tree has it.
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

  env.manager = new WM.WindowManager();
  env.sandbox = sandbox;
  return env;
}

/* Mimic `toggleMaximize("chat")`: a maximized sibling sets the body flag and
 * owns 100% of the workspace. The old clamp skipped *every* window when set. */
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
    if (expected[key] === undefined) return;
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

test("live repro: menu Sheet with no explicit size lands at 56/1272 during the open animation", function () {
  var env = openWorkspace(LIVE_VIEWPORT, LIVE_WORKSPACE, null, true);
  env.animating = true;
  var el = launchFromMenu(env, "sheet", "Sheets");
  env.animating = false;
  // Live rect was {l:68,t:17,r:1284,b:763,w:1216,h:746}; the 12px left /
  // 4px right excess is gone, top/bottom stay taskbar-bound at 17/763.
  assertRect(el, { left: 56, top: 17, right: 1272, bottom: 763, width: 1216, height: 746 },
    "animated menu Sheet at 1280x800");
  assertInside(el, LIVE_WORKSPACE, "animated menu Sheet at 1280x800");
});

test("live repro: launchFromMenu Sheet {width:1240,height:704} on a maximized Chat", function () {
  var env = openWorkspace(LIVE_VIEWPORT, LIVE_WORKSPACE, null, true);
  env.animating = true;
  maximizeChat(env);
  var el = launchFromMenu(env, "sheet", "Sheets", LIVE_WINDOW);
  env.animating = false;
  // 1232 - 8 - (1232 - 16) = 8 -> viewport x 48 + 8 = 56; right 1272.
  // Taskbar leaves 755 usable: top 8 + 755 - 704 = 59, bottom 763.
  assertRect(el, { left: 56, top: 59, right: 1272, bottom: 763, width: 1216, height: 704 },
    "menu Sheet at 1280x800");
  assertInside(el, LIVE_WORKSPACE, "menu Sheet at 1280x800");
});

test("two menu-launched windows are both clamped against the workspace", function () {
  var env = openWorkspace(LIVE_VIEWPORT, LIVE_WORKSPACE, null, true);
  env.animating = true;
  maximizeChat(env);
  var sheet = launchFromMenu(env, "sheet", "Sheets", LIVE_WINDOW);
  var xrm = launchFromMenu(env, "xrm", "XRM", LIVE_WINDOW);
  env.animating = false;
  assertRect(sheet, { left: 56, top: 59, right: 1272, bottom: 763, width: 1216, height: 704 },
    "first menu window");
  assertRect(xrm, { left: 56, top: 59, right: 1272, bottom: 763, width: 1216, height: 704 },
    "second menu window");
  assertInside(sheet, LIVE_WORKSPACE, "first menu window");
  assertInside(xrm, LIVE_WORKSPACE, "second menu window");
});

test("a workspace border/scrollbar inset sizes from the client box", function () {
  // 10px border/inset: client box 58,10 1212x780 inside the 1232x800 rect.
  var env = openWorkspace(LIVE_VIEWPORT, LIVE_WORKSPACE, { left: 10, top: 10, width: 1212, height: 780 });
  var el = launchFromMenu(env, "sheet", "Sheets");
  // maxWidth 1212 - 16 = 1196; left 8 -> viewport 48 + 10 + 8 = 66; right 1262.
  // (CSS max-height 746 still caps the default 840.)
  assertRect(el, { left: 66, right: 1262, width: 1196, height: 746 },
    "inset menu Sheet");
  assertInside(el, LIVE_WORKSPACE, "inset menu Sheet");
});

test("a snapped window also ends inside the workspace", function () {
  var env = openWorkspace(LIVE_VIEWPORT, LIVE_WORKSPACE);
  var el = openDirect(env, "xrm");
  env.manager.snapWindow("xrm", "right");
  // #3742 keeps the snapped 4px gutter authoritative while the rect is inside
  // the workspace: style left 620 / w 608 (viewport 668..1276), height capped at
  // 800 - 30 - 24 = 746. #3661 guarantees it stays workspace-bounded.
  assertRect(el, { left: 668, top: 4, right: 1276, bottom: 750, width: 608, height: 746 },
    "snapped XRM");
  assertInside(el, LIVE_WORKSPACE, "snapped XRM");
});

/* #3661 live repro: 1363x936 CSS px, Chat already open, XRM, Mail and Docs
 * opened from Start with these exact rectangles (no manual move or resize).
 * Every right/bottom edge used to land outside the 1363x936 viewport. */
var ISSUE_VIEWPORT = { width: 1363, height: 936 };
var ISSUE_TASKBAR = 29;
var ISSUE_WINDOWS = [
  { id: "xrm", title: "XRM", left: 284, top: 150, width: 1240, height: 820 },
  { id: "mail", title: "Mail", left: 312, top: 178, width: 1280, height: 800 },
  { id: "docs", title: "Docs", left: 340, top: 206, width: 1180, height: 800 },
];

test("live repro 1363x936: the issue's XRM, Mail and Docs rectangles end inside the workspace", function () {
  var wsRect = rectOf(0, 0, ISSUE_VIEWPORT.width, ISSUE_VIEWPORT.height);
  var env = openWorkspace(ISSUE_VIEWPORT, wsRect, null, true);
  env.animating = true;
  maximizeChat(env);
  var opened = ISSUE_WINDOWS.map(function (spec) {
    var el = launchFromMenu(env, spec.id, spec.title, {
      left: spec.left, top: spec.top, width: spec.width, height: spec.height,
    });
    return { spec: spec, el: el };
  });
  env.animating = false;
  opened.forEach(function (entry) {
    var el = entry.el;
    var spec = entry.spec;
    var rect = el.getBoundingClientRect();
    assertInside(el, wsRect, spec.id + " from the #3661 live repro");
    // Only the origin moves: the requested size still fits the workspace.
    assert(Math.abs(rect.width - spec.width) <= EPSILON,
      spec.id + " keeps its width " + spec.width + ", got " + rect.width);
    assert(Math.abs(rect.height - spec.height) <= EPSILON,
      spec.id + " keeps its height " + spec.height + ", got " + rect.height);
    // Title bar, window controls and footer stay reachable: 8px gutter on the
    // left/right/top, taskbar excluded at the bottom.
    assert(rect.left >= 8 - EPSILON, spec.id + " title bar starts before the 8px gutter");
    assert(rect.right <= ISSUE_VIEWPORT.width - 8 + EPSILON,
      spec.id + " controls pass the right gutter at " + rect.right);
    assert(rect.top >= 8 - EPSILON, spec.id + " title bar is above the top gutter");
    assert(rect.bottom <= ISSUE_VIEWPORT.height - ISSUE_TASKBAR - 8 + EPSILON,
      spec.id + " footer overlaps the taskbar at " + rect.bottom);
  });
  // 1363 - 8 - width / 936 - 29 - 16 - height.
  assertRect(opened[0].el, { left: 115, top: 79, right: 1355, bottom: 899 }, "XRM at 1363x936");
  assertRect(opened[1].el, { left: 75, top: 99, right: 1355, bottom: 899 }, "Mail at 1363x936");
  assertRect(opened[2].el, { left: 175, top: 99, right: 1355, bottom: 899 }, "Docs at 1363x936");
});

test("the clamp keeps an already valid user rectangle", function () {
  var wsRect = rectOf(0, 0, ISSUE_VIEWPORT.width, ISSUE_VIEWPORT.height);
  var env = openWorkspace(ISSUE_VIEWPORT, wsRect, null, true);
  var el = launchFromMenu(env, "xrm", "XRM", { left: 40, top: 50, width: 900, height: 600 });
  assertRect(el, { left: 40, top: 50, right: 940, bottom: 650, width: 900, height: 600 },
    "valid user rectangle");
  assertInside(el, wsRect, "valid user rectangle");
});

h.finish();
