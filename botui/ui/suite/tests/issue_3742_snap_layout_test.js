"use strict";
/*
 * #3742 — Snap Assist / Snap Layout regression harness.
 * Run: node botui/ui/suite/tests/issue_3742_snap_layout_test.js
 *
 * Covers the four defects from the issue:
 *   1. every named preset resolves to its own rectangle (Right third != Two thirds);
 *   2. the preset families tile the workspace with no overlap (only the gutter);
 *   3. Restore returns the pre-snap floating rectangle and radius;
 *   4. Restore still returns the saved rectangle after a viewport resize.
 */
var h = require("./shared_ui_harness");
var test = h.test;
var assert = h.assert;
var src = h.src;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

function eq(a, b, message) {
  assert(a === b, (message || "") + " expected " + b + ", got " + a);
}
function num(value) {
  return parseFloat(String(value));
}

function makeContext(width, height) {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  var methods = {};
  function WindowManager() {}
  var WM = {
    APPS_REGISTRY: [],
    defineMethods: function (proto, table) {
      Object.keys(table).forEach(function (key) { methods[key] = table[key]; });
    },
    WindowManager: WindowManager,
  };
  sandbox.context.__GBWindowManager = WM;
  load("js/window-manager/03b_snap_geometry.js", sandbox);
  load("js/window-manager/06_deeplinks.js", sandbox);

  var manager = Object.assign({}, methods);
  manager.openWindows = [];
  manager.activeWindowId = null;
  manager.__width = width;
  manager.__height = height;
  manager._viewportBounds = function () {
    return { snapBounds: {
      left: 0, top: 0, originLeft: 0, originTop: 0,
      width: this.__width, height: this.__height,
    } };
  };
  manager._syncWindowWidthState = function () {};
  manager._ensureWindowStyles = function () {};
  manager.focus = function (id) { this.activeWindowId = id; };
  manager.toggleMaximize = function (id) {
    var obj = this.openWindows.find(function (w) { return w.id === id; });
    if (!obj || !obj.isMaximized) return;
    obj.isMaximized = false;
  };
  sandbox.context.WindowManager = manager;
  return { doc: doc, sandbox: sandbox, manager: manager, layouts: sandbox.context.GBSnapLayouts };
}

function addWindow(ctx, id, rect) {
  var el = ctx.doc.createElement("div");
  el.id = "window-" + id;
  el.className = "window-element-glass";
  el.style.left = rect.left;
  el.style.top = rect.top;
  el.style.width = rect.width;
  el.style.height = rect.height;
  el.style.borderRadius = rect.borderRadius || "";
  ctx.doc.body.appendChild(el);
  ctx.manager.openWindows.push({
    id: id,
    title: id,
    isMaximized: false,
    isMinimized: false,
    previousState: null,
    floatingState: null,
    snapLayout: null,
  });
  return el;
}

var FLOATING = {
  left: "110px",
  top: "70px",
  width: "800px",
  height: "640px",
  borderRadius: "12px",
};

test("canonical presets are pairwise distinct", function () {
  var ctx = makeContext(1440, 900);
  var layouts = ctx.layouts;
  var names = Object.keys(layouts);
  assert(names.length >= 12, "expected every picker preset");
  for (var i = 0; i < names.length; i += 1) {
    for (var j = i + 1; j < names.length; j += 1) {
      var a = layouts[names[i]];
      var b = layouts[names[j]];
      assert(!(a.x === b.x && a.y === b.y && a.w === b.w && a.h === b.h),
        names[i] + " and " + names[j] + " share a normalized rectangle");
    }
  }
  names.forEach(function (name) {
    var rect = ctx.manager.resolveSnapRect(name);
    assert(rect && rect.width > 0 && rect.height > 0, name + " must resolve");
  });
  // Resolved pixel rectangles must be distinct too (rounding must not collide).
  for (var k = 0; k < names.length; k += 1) {
    var r1 = ctx.manager.resolveSnapRect(names[k]);
    for (var l = k + 1; l < names.length; l += 1) {
      var r2 = ctx.manager.resolveSnapRect(names[l]);
      assert(!(r1.left === r2.left && r1.top === r2.top &&
        r1.width === r2.width && r1.height === r2.height),
        names[k] + " and " + names[l] + " resolve to the same pixels");
    }
  }
});

test("third presets have the specified fractions", function () {
  var layouts = makeContext(1440, 900).layouts;
  eq(layouts["third-left"].x, 0, "left third x");
  eq(layouts["third-left"].w, 1 / 3, "left third width");
  eq(layouts["third-right"].x, 2 / 3, "right third x");
  eq(layouts["third-right"].w, 1 / 3, "right third width");
  eq(layouts["two-thirds"].x, 1 / 3, "two thirds x");
  eq(layouts["two-thirds"].w, 2 / 3, "two thirds width");
});

test("preset families tile the workspace without overlap or gap", function () {
  var layouts = makeContext(1440, 900).layouts;
  function coversX(first, second) {
    var a = layouts[first];
    var b = layouts[second];
    var spans = [[a.x, a.x + a.w], [b.x, b.x + b.w]].sort(function (p, q) { return p[0] - q[0]; });
    eq(spans[0][0], 0, first + "/" + second + " starts at 0");
    eq(spans[0][1], spans[1][0], first + "/" + second + " must not gap or overlap");
    eq(spans[1][1], 1, first + "/" + second + " ends at 1");
  }
  function coversY(first, second) {
    var a = layouts[first];
    var b = layouts[second];
    var spans = [[a.y, a.y + a.h], [b.y, b.y + b.h]].sort(function (p, q) { return p[0] - q[0]; });
    eq(spans[0][0], 0, first + "/" + second + " starts at 0");
    eq(spans[0][1], spans[1][0], first + "/" + second + " must not gap or overlap");
    eq(spans[1][1], 1, first + "/" + second + " ends at 1");
  }
  coversX("left", "right");
  coversY("top", "bottom");
  coversX("third-left", "two-thirds");
  // Quadrants: the left column plus the right column covers the full area.
  var q = ["top-left", "top-right", "bottom-left", "bottom-right"].map(function (name) { return layouts[name]; });
  eq(q[0].x, q[2].x, "quadrants share the left edge");
  eq(q[0].x + q[0].w, q[1].x, "quadrants meet horizontally");
  eq(q[1].x + q[1].w, 1, "quadrants reach the right edge");
  eq(q[0].y, q[1].y, "quadrants share the top edge");
  eq(q[0].y + q[0].h, q[2].y, "quadrants meet vertically");
  eq(q[2].y + q[2].h, 1, "quadrants reach the bottom edge");
});

test("resolved right third and two thirds match the issue fixture", function () {
  var ctx = makeContext(1440, 900);
  var left = ctx.manager.resolveSnapRect("third-left");
  var right = ctx.manager.resolveSnapRect("third-right");
  var two = ctx.manager.resolveSnapRect("two-thirds");
  eq(left.left, 4, "left third left");
  eq(left.width, 472, "left third width");
  // The issue reports (484,4) 952x892 for Two thirds and x=964 width=472 for
  // Right third at 1440x900 with the 4px gutter.
  eq(two.left, 484, "two thirds left");
  eq(two.width, 952, "two thirds width");
  eq(right.left, 964, "right third left");
  eq(right.width, 472, "right third width");
  assert(two.left !== right.left && two.width !== right.width,
    "Right third must not duplicate Two thirds");
  // Adjacent thirds: left third ends where Two thirds begins (only the 8px
  // intentional gutter separates them), and Right third is a narrower,
  // independently resolved preset rather than a copy of Two thirds.
  eq(two.left - (left.left + left.width), 8, "intentional gutter between third-left and two-thirds");
  eq(right.top, 4, "right third top");
  eq(right.height, 892, "right third height");
  assert(right.left >= two.left && right.left + right.width <= two.left + two.width,
    "Right third is the trailing third of the right two-thirds preset");

  // Halves: 4px outer inset and the same 8px gutter between neighbours, so
  // adjacent halves tile the workspace without overlap.
  var halfLeft = ctx.manager.resolveSnapRect("left");
  var halfRight = ctx.manager.resolveSnapRect("right");
  eq(halfLeft.left, 4, "left half outer inset");
  eq(halfLeft.width, 712, "left half width");
  eq(halfRight.left, 724, "right half left");
  eq(halfRight.left - (halfLeft.left + halfLeft.width), 8, "half gutter");
  eq(halfRight.left + halfRight.width, 1436, "right half outer inset");
  eq(halfLeft.height, 892, "half height");
});

test("Restore returns the pre-snap rectangle and radius after several snaps", function () {
  var ctx = makeContext(1440, 900);
  var el = addWindow(ctx, "docs", FLOATING);
  var obj = ctx.manager.openWindows[0];

  ctx.manager.snapWindow("docs", "third-right");
  eq(num(el.style.left), 964, "snapped left");
  eq(num(el.style.top), 4, "snapped top");
  eq(num(el.style.width), 472, "snapped width");
  eq(num(el.style.height), 892, "snapped height");
  eq(el.style.borderRadius, "0", "snapped radius");
  eq(obj.snapLayout, "third-right", "snap layout recorded");
  assert(obj.floatingState, "floating snapshot recorded");

  // Repeated snaps must not overwrite the first snapshot.
  ctx.manager.snapWindow("docs", "third-left");
  ctx.manager.snapWindow("docs", "two-thirds");
  ctx.manager.snapWindow("docs", "right");
  eq(obj.floatingState.left, "110px", "floating left preserved");
  eq(obj.floatingState.width, "800px", "floating width preserved");
  eq(obj.floatingState.borderRadius, "12px", "floating radius preserved");

  ctx.manager.restoreWindow("docs");
  eq(el.style.left, "110px", "restored left");
  eq(el.style.top, "70px", "restored top");
  eq(el.style.width, "800px", "restored width");
  eq(el.style.height, "640px", "restored height");
  eq(el.style.borderRadius, "12px", "restored radius");
  eq(obj.snapLayout, null, "snap layout cleared");
  eq(obj.floatingState, null, "floating snapshot cleared");
});

test("Restore returns the saved rectangle after a viewport resize", function () {
  var ctx = makeContext(1440, 900);
  var el = addWindow(ctx, "docs", FLOATING);
  var obj = ctx.manager.openWindows[0];

  ctx.manager.snapWindow("docs", "third-right");
  // A rotation / window resize re-resolves snapped windows from the fraction.
  ctx.manager.__width = 1024;
  ctx.manager.__height = 768;
  ctx.manager._reflowSnappedWindows();
  eq(num(el.style.left), Math.round((2 / 3) * 1024) + 4, "reflowed left");
  eq(num(el.style.width), Math.round((1 / 3) * 1024) - 8, "reflowed width");
  eq(num(el.style.height), 768 - 8, "reflowed height");
  eq(obj.floatingState.left, "110px", "reflow must not overwrite the snapshot");

  ctx.manager.restoreWindow("docs");
  eq(el.style.left, "110px", "restored left after resize");
  eq(el.style.top, "70px", "restored top after resize");
  eq(el.style.width, "800px", "restored width after resize");
  eq(el.style.height, "640px", "restored height after resize");
  eq(el.style.borderRadius, "12px", "restored radius after resize");
});

test("each named preset applies its resolved rect and restores the floating style", function () {
  var ctx = makeContext(1440, 900);
  var el = addWindow(ctx, "docs", FLOATING);
  Object.keys(ctx.layouts).forEach(function (layout) {
    var rect = ctx.manager.resolveSnapRect(layout, "docs");
    assert(ctx.manager.snapWindow("docs", layout), layout + " applies");
    Object.keys(rect).forEach(function (key) {
      eq(num(el.style[key]), rect[key], layout + " " + key);
    });
    ctx.manager.restoreWindow("docs");
    Object.keys(FLOATING).forEach(function (key) {
      eq(el.style[key], FLOATING[key], layout + " restores " + key);
    });
  });
});

test("every shortcut applies its preset and stays inactive at phone width", function () {
  var ctx = makeContext(1440, 900);
  var el = addWindow(ctx, "docs", FLOATING);
  ctx.manager.activeWindowId = "docs";
  load("js/snap-assist.js", ctx.sandbox);
  ctx.sandbox.context.GBSnapAssist.init();
  ctx.manager._isSheetMode = function () { return this.__width < 768; };

  var listeners = ctx.doc._listeners.keydown || [];
  assert(listeners.length > 0, "snap-assist registers a keydown listener");
  function press(key, shiftKey) {
    var prevented = false;
    var event = {
      altKey: true, ctrlKey: false, metaKey: false, shiftKey: shiftKey, key: key,
      preventDefault: function () { prevented = true; },
    };
    listeners.forEach(function (handler) { handler(event); });
    return prevented;
  }
  [
    ["ArrowLeft", false, "left"], ["ArrowRight", false, "right"],
    ["ArrowUp", false, "full"], ["ArrowDown", false, "bottom"],
    ["ArrowLeft", true, "third-left"], ["ArrowRight", true, "third-right"],
    ["ArrowUp", true, "top"], ["ArrowDown", true, "bottom"],
  ].forEach(function (shortcut) {
    var layout = shortcut[2];
    assert(press(shortcut[0], shortcut[1]), layout + " handles shortcut");
    eq(ctx.manager.openWindows[0].snapLayout, layout, "shortcut preset");
    var rect = ctx.manager.resolveSnapRect(layout, "docs");
    Object.keys(rect).forEach(function (key) {
      eq(num(el.style[key]), rect[key], layout + " " + key);
    });
  });
  ctx.manager.restoreWindow("docs");
  Object.keys(FLOATING).forEach(function (key) {
    eq(el.style[key], FLOATING[key], "shortcut restore " + key);
  });
  ctx.manager.__width = 390;
  assert(!press("ArrowRight", true), "phone leaves the shortcut unhandled");
  assert(!ctx.manager.snapWindow("docs", "two-thirds"), "phone rejects direct snap commands");
  eq(ctx.manager.openWindows[0].snapLayout, null, "phone never enters a snap");
});

test("odd workspace dimensions still leave exactly one gutter between halves", function () {
  var ctx = makeContext(1441, 901);
  var left = ctx.manager.resolveSnapRect("left");
  var right = ctx.manager.resolveSnapRect("right");
  var top = ctx.manager.resolveSnapRect("top");
  var bottom = ctx.manager.resolveSnapRect("bottom");
  eq(right.left - left.left - left.width, 8, "horizontal gutter");
  eq(bottom.top - top.top - top.height, 8, "vertical gutter");
  eq(right.left + right.width, 1437, "right inset");
  eq(bottom.top + bottom.height, 897, "bottom inset");
});

test("edge drag previews the same border box it applies in an offset workspace", function () {
  var ctx = makeContext(1440, 900);
  var el = addWindow(ctx, "docs", FLOATING);
  ctx.manager._viewportBounds = function () {
    return { snapBounds: { left: 0, top: 0, width: 1300, height: 830, originLeft: 32, originTop: 20 } };
  };
  load("js/snap-assist.js", ctx.sandbox);
  var snap = ctx.sandbox.context.GBSnapAssist;
  snap.previewDrag("docs", 1328, 100);
  var ghost = ctx.doc.body.querySelector(".gb-snap-ghost");
  assert(ghost, "drag displays a ghost");
  var preview = { left: num(ghost.style.left) - 32, top: num(ghost.style.top) - 20,
    width: num(ghost.style.width), height: num(ghost.style.height) };
  snap.finishDrag("docs", { clientX: 1328, clientY: 100 });
  Object.keys(preview).forEach(function (key) {
    eq(num(el.style[key]), preview[key], "ghost matches dropped " + key);
  });
  eq(ctx.manager.openWindows[0].snapLayout, "right", "drop uses the workspace right edge");
});

test("snap-assist no longer remaps two-thirds to right third", function () {
  var assist = src("js/snap-assist.js");
  assert(assist.indexOf('layout === "two-thirds" ? "third-right"') < 0, "remap removed");
  assert(assist.indexOf("GBSnapLayouts") >= 0, "shared layout table used");
});

h.finish();
