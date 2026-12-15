#!/usr/bin/env node
"use strict";
/*
 * #3742 — Snap Assist against the shipped window-manager chain.
 *
 * The sibling issue_3742_snap_layout_test.js drives stubbed bounds; this file
 * loads the real modules (01_registry → 09_compact_split) so the assertions use
 * the shipped `_viewportBounds`, the shipped `_clampWindowIntoView` wrapper
 * chain and the shipped `snap-assist.js` keyboard map.
 *
 * Covers:
 *   1. Right third resolves to its own rect, never Two thirds.
 *   2. The 4px gutter is the only inset on all four outer edges (the shipped
 *      `_viewportBounds().height` already dropped the 8px margin).
 *   3. The taskbar shrinks the rect but keeps the 4px gap.
 *   4. Keyboard presets dispatch distinct rects.
 *   5. Restore returns the pre-snap rect and radius after several snaps.
 *   6. Restore survives a viewport resize + snap reflow.
 *   7. The shipped clamp keeps a snapped rect authoritative; a stale snap is
 *      clamped, reflowed and then restored, with clamp caps cleared.
 *
 * Offline only: no server, browser, network or cargo.
 * Run: node botui/ui/suite/tests/issue_3742_snap_chain_offline.js
 */
var h = require("./shared_ui_harness");

var MODULES = [
  "js/window-manager/01_registry.js",
  "js/window-manager/02_class_core.js",
  "js/window-manager/03_window_chrome.js",
  "js/window-manager/03b_snap_geometry.js",
  "js/window-manager/04_window_state.js",
  "js/window-manager/06_deeplinks.js",
  "js/window-manager/09_compact_split.js",
];

var FLOATING = {
  left: "110px", top: "70px", width: "800px", height: "640px", borderRadius: "12px",
};

function eq(actual, expected, message) {
  h.assert(actual === expected, (message || "") + " expected " + expected + ", got " + actual);
}

function rectOf(left, top, width, height) {
  return {
    left: left, top: top, width: width, height: height,
    right: left + width, bottom: top + height, x: left, y: top,
  };
}

function cssLength(value) {
  var match = /^(-?[\d.]+)px$/.exec(String(value || "").trim());
  return match ? parseFloat(match[1]) : 0;
}

function measureWindow(el, bounds) {
  return rectOf(
    bounds.left + (parseFloat(el.style.left) || 0),
    bounds.top + (parseFloat(el.style.top) || 0),
    cssLength(el.style.width),
    cssLength(el.style.height),
  );
}

function scenario(width, height, taskbarTop, withKeyboard) {
  var bounds = rectOf(0, 0, width, height);
  var doc = h.makeDocument();
  doc.querySelector = function () { return null; };
  var sandbox = h.makeSandbox(doc);
  var ctx = sandbox.context;
  ctx.innerWidth = width;
  ctx.innerHeight = height;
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
      if (el.id === "taskbar") return rectOf(0, taskbarTop, width, height - taskbarTop);
      if (/^window-/.test(el.id)) return measureWindow(el, bounds);
      return rectOf(0, 0, 0, 0);
    };
    return el;
  };

  if (taskbarTop) {
    var taskbar = doc.createElement("footer");
    taskbar.id = "taskbar";
    doc.body.appendChild(taskbar);
  }

  MODULES.forEach(function (file) { h.load(file, sandbox); });

  var WM = ctx.__GBWindowManager;
  var proto = WM.WindowManager.prototype;
  proto._addTaskbarDockItem = function () {};
  proto._makeDraggable = function () {};
  proto._makeResizable = function () {};
  proto._applyWindowPreference = function () {};
  proto._statusBarInit = function () {};
  proto._trackRecent = function () {};

  var manager = new WM.WindowManager();
  manager.open("docs", "docs", "", { noStatusBar: true });
  var el = doc.getElementById("window-docs");
  var obj = manager.openWindows.filter(function (rec) { return rec.id === "docs"; })[0];
  Object.keys(FLOATING).forEach(function (key) { el.style[key] = FLOATING[key]; });

  if (withKeyboard) {
    ctx.WindowManager = manager;
    h.load("js/snap-assist.js", sandbox);
    ctx.GBSnapAssist.init();
  }
  manager.focus("docs");

  return {
    doc: doc, sandbox: sandbox, ctx: ctx, manager: manager, WM: WM,
    el: el, obj: obj, bounds: bounds, viewport: { width: width, height: height },
  };
}

function keydowns(run) {
  return run.doc._listeners.keydown || [];
}

function press(run, key, shiftKey) {
  var event = {
    altKey: true, ctrlKey: false, metaKey: false, shiftKey: !!shiftKey, key: key,
    preventDefault: function () {},
  };
  keydowns(run).forEach(function (handler) { handler(event); });
}

function resize(run, width, height) {
  run.viewport.width = width;
  run.viewport.height = height;
  run.ctx.innerWidth = width;
  run.ctx.innerHeight = height;
  var b = run.bounds;
  b.left = 0;
  b.top = 0;
  b.width = width;
  b.height = height;
  b.right = width;
  b.bottom = height;
}

function styleRect(run) {
  return {
    left: cssLength(run.el.style.left),
    top: cssLength(run.el.style.top),
    width: cssLength(run.el.style.width),
    height: cssLength(run.el.style.height),
  };
}

function assertRect(actual, expected, label) {
  Object.keys(expected).forEach(function (key) {
    eq(actual[key], expected[key], label + " " + key);
  });
}

h.test("shipped rects: Right third is its own rect, never Two thirds", function () {
  var run = scenario(1440, 900);
  var right = run.manager.resolveSnapRect("third-right");
  var two = run.manager.resolveSnapRect("two-thirds");
  var third = run.manager.resolveSnapRect("third-left");

  assertRect(right, { left: 964, top: 4, width: 472, height: 892 }, "right third");
  assertRect(two, { left: 484, top: 4, width: 952, height: 892 }, "two thirds");
  assertRect(third, { left: 4, top: 4, width: 472, height: 892 }, "left third");
  h.assert(right.left !== two.left && right.width !== two.width,
    "Right third must not duplicate Two thirds");
  h.assert(right.left >= two.left && right.left + right.width <= two.left + two.width,
    "Right third is the trailing third of the right two thirds");

  // The 4px gutter is the only inset on every outer edge; the shipped
  // `_viewportBounds().height` already removed the 8px workspace margin.
  eq(right.top, 4, "right third top inset");
  eq(1440 - (right.left + right.width), 4, "right third right inset");
  eq(900 - (right.top + right.height), 4, "right third bottom inset");
  eq(two.left - (third.left + third.width), 8, "only the intentional gutter between thirds");
});

h.test("shipped rects: taskbar shrinks the snap but keeps the 4px gap", function () {
  var run = scenario(1440, 900, 870);
  var right = run.manager.resolveSnapRect("third-right");
  eq(right.left, 964, "taskbar right third left");
  eq(right.width, 472, "taskbar right third width");
  eq(right.top, 4, "taskbar right third top");
  eq(right.height, 862, "taskbar right third height");
  eq(right.top + right.height, 866, "taskbar right third keeps 4px above the taskbar");
});

h.test("keyboard presets dispatch distinct shipped rects", function () {
  var run = scenario(1440, 900, 0, true);
  h.assert(keydowns(run).length > 0, "snap-assist registers a keydown listener");

  press(run, "ArrowRight", true);
  eq(run.obj.snapLayout, "third-right", "Alt+Shift+Right => right third");
  assertRect(styleRect(run), { left: 964, top: 4, width: 472, height: 892 }, "keyboard right third");

  press(run, "ArrowLeft", true);
  eq(run.obj.snapLayout, "third-left", "Alt+Shift+Left => left third");
  assertRect(styleRect(run), { left: 4, top: 4, width: 472, height: 892 }, "keyboard left third");

  press(run, "ArrowRight", false);
  eq(run.obj.snapLayout, "right", "Alt+Right => right half");
  assertRect(styleRect(run), { left: 724, top: 4, width: 712, height: 892 }, "keyboard right half");
  h.assert(run.obj.snapLayout !== "two-thirds", "right half does not claim two thirds");
});

h.test("Restore returns the pre-snap rect and radius after several snaps", function () {
  var run = scenario(1440, 900);
  run.manager.snapWindow("docs", "third-right");
  eq(run.el.style.borderRadius, "0", "snapped radius");
  eq(run.obj.snapLayout, "third-right", "snap layout recorded");

  // Repeated snaps must not overwrite the first snapshot.
  run.manager.snapWindow("docs", "third-left");
  run.manager.snapWindow("docs", "two-thirds");
  run.manager.snapWindow("docs", "right");
  eq(run.obj.floatingState.left, "110px", "floating left preserved");
  eq(run.obj.floatingState.width, "800px", "floating width preserved");
  eq(run.obj.floatingState.borderRadius, "12px", "floating radius preserved");

  run.manager.restoreWindow("docs");
  eq(run.el.style.left, "110px", "restored left");
  eq(run.el.style.top, "70px", "restored top");
  eq(run.el.style.width, "800px", "restored width");
  eq(run.el.style.height, "640px", "restored height");
  eq(run.el.style.borderRadius, "12px", "restored radius");
  eq(run.obj.snapLayout, null, "snap layout cleared");
  eq(run.obj.floatingState, null, "floating snapshot cleared");
});

h.test("Restore returns the saved rect after a viewport resize and reflow", function () {
  var run = scenario(1440, 900);
  run.manager.snapWindow("docs", "third-right");

  resize(run, 1024, 768);
  run.manager._reflowSnappedWindows();
  assertRect(styleRect(run), { left: 660, top: 4, width: 360, height: 760 }, "reflowed right third");
  eq(run.obj.floatingState.left, "110px", "reflow must not overwrite the snapshot");

  run.manager.restoreWindow("docs");
  eq(run.el.style.left, "110px", "restored left after resize");
  eq(run.el.style.top, "70px", "restored top after resize");
  eq(run.el.style.width, "800px", "restored width after resize");
  eq(run.el.style.height, "640px", "restored height after resize");
  eq(run.el.style.borderRadius, "12px", "restored radius after resize");
});

h.test("a phone sheet keeps the snap fraction and restores the original desktop radius", function () {
  var run = scenario(1440, 900);
  run.manager.snapWindow("docs", "third-right");
  resize(run, 390, 844);
  run.manager._clampWindowIntoView("docs");
  run.manager._reflowSnappedWindows();
  eq(run.el.classList.contains("gb-window-sheet"), true, "phone sheet remains active");
  eq(run.obj.floatingState.width, "800px", "sheet preserves floating snapshot");
  run.manager.restoreWindow("docs");
  eq(run.el.classList.contains("gb-window-sheet"), true, "Restore keeps the phone sheet");
  resize(run, 1440, 900);
  run.manager._clampWindowIntoView("docs");
  assertRect(styleRect(run), { left: 110, top: 70, width: 800, height: 640 }, "desktop restore");
  eq(run.el.style.borderRadius, "12px", "normal radius");
});

h.test("the shipped clamp keeps a snapped rect authoritative and recovers a stale one", function () {
  var run = scenario(1440, 900);
  run.manager.snapWindow("docs", "third-right");

  // Inside the workspace the clamp wrapper must return before the generic
  // margin clamp (which would move the top from 4 to 8).
  run.manager._clampWindowIntoView("docs");
  assertRect(styleRect(run), { left: 964, top: 4, width: 472, height: 892 }, "authoritative snap");

  // A viewport shrink without a reflow leaves a stale snap outside the
  // workspace: the shipped clamp handles it, then the reflow re-resolves.
  resize(run, 1024, 768);
  eq(run.manager._snapInsideWorkspace("docs"), false, "stale snap is outside the workspace");
  run.manager._clampWindowIntoView("docs");
  var clamped = styleRect(run);
  h.assert(clamped.left >= 8 && clamped.top >= 8, "stale snap is clamped inside the margin");
  h.assert(clamped.left + clamped.width <= 1024 - 8 && clamped.top + clamped.height <= 760,
    "stale snap fits the shrunken workspace");
  eq(run.obj.snapLayout, "third-right", "the stale snap still records its layout");

  run.manager._reflowSnappedWindows();
  assertRect(styleRect(run), { left: 660, top: 4, width: 360, height: 760 }, "reflow after clamp");
  eq(run.el.style.maxHeight, "", "reflow drops the clamp height cap");
  eq(run.el.style.maxWidth, "", "reflow drops the clamp width cap");

  run.manager.restoreWindow("docs");
  eq(run.el.style.left, "110px", "restored left after stale clamp");
  eq(run.el.style.height, "640px", "restored height after stale clamp");
  eq(run.el.style.maxHeight, "", "restore drops the clamp height cap");
});

h.test("Restore clamps a saved rect into a viewport smaller than the saved rect", function () {
  var run = scenario(1440, 900, 870);
  // #3661 live repro: a floating rectangle saved while the display was
  // wide (284,150 1240x820); the browser then shrinks to 1000x700 before
  // Restore. The saved rect must never end past the usable workspace.
  var saved = { left: "284px", top: "150px", width: "1240px", height: "820px" };
  Object.keys(saved).forEach(function (key) { run.el.style[key] = saved[key]; });
  run.manager.snapWindow("docs", "right");
  eq(run.obj.floatingState.width, "1240px", "the wide snapshot is kept");

  resize(run, 1000, 700);
  run.manager.restoreWindow("docs");
  var restored = styleRect(run);
  h.assert(restored.left >= 8, "restored left keeps the 8px gutter: " + restored.left);
  h.assert(restored.top >= 8, "restored top keeps the 8px gutter: " + restored.top);
  h.assert(restored.left + restored.width <= 1000 - 8,
    "restored right stays inside the viewport: " + (restored.left + restored.width));
  h.assert(restored.top + restored.height <= 700 - 8,
    "restored bottom stays inside the viewport: " + (restored.top + restored.height));
  h.assert(restored.width <= 1000 - 16, "restored width is clamped: " + restored.width);
  h.assert(restored.height <= 700 - 16, "restored height is clamped: " + restored.height);
  eq(run.obj.snapLayout, null, "the restore still clears the snap layout");
});

h.test("leaving maximized mode re-clamps the previous rect into the current workspace", function () {
  var run = scenario(1600, 1000);
  run.el.style.left = "200px";
  run.el.style.top = "120px";
  run.el.style.width = "1240px";
  run.el.style.height = "820px";
  run.manager.toggleMaximize("docs");
  eq(run.el.classList.contains("window-maximized-target"), true, "docs is maximized");

  resize(run, 1000, 700);
  run.manager.toggleMaximize("docs");
  eq(run.el.classList.contains("window-maximized-target"), false, "docs leaves maximized mode");
  var restored = styleRect(run);
  h.assert(restored.left >= 8 && restored.top >= 8,
    "unmaximized origin keeps the gutter: " + restored.left + "," + restored.top);
  h.assert(restored.left + restored.width <= 1000 - 8,
    "unmaximized right stays inside the viewport: " + (restored.left + restored.width));
  h.assert(restored.top + restored.height <= 700 - 8,
    "unmaximized bottom stays inside the viewport: " + (restored.top + restored.height));
});

h.finish();
