#!/usr/bin/env node
"use strict";

/*
 * #3880 — the Review dropdown expanded inside the horizontally scrolling
 * toolbar row (`.toolbar-right` sets overflow-x:auto / overflow-y:hidden), so
 * the absolutely positioned menu was clipped to zero visible rows and every
 * elementFromPoint landed on the editing surface. Users could not see or click
 * Outline, Find and replace, Sections, Bulk slide actions, Notes workspace,
 * Accessibility or Deck properties.
 *
 * Runs the shipped review modules in the shared tiny DOM at 865 and 1440 CSS
 * px, models the toolbar's overflow clipping and asserts:
 *   1. the open menu is a viewport-fixed layer hosted outside the toolbar and
 *      fully inside the viewport, painted above the editing surface;
 *   2. all seven rows have real size and win elementFromPoint at their centre;
 *   3. the old absolute-in-toolbar geometry loses every hit (negative control);
 *   4. every row dispatches its own shipped review command;
 *   5. Escape, outside click, focus return and window resize keep it usable.
 *
 * No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3880_slides_review_menu_offline.js
 */

var vm = require("vm");
var dom = require("./webtest-slides-outline/00_dom");
var h = require("./webtest-slides-outline/00_harness");

var doc = h.document;
var WIN = h.window;
var assert = h.assert;
var equal = h.equal;
var test = h.test;

vm.runInContext(h.readFile("slides/modules/24_bulk_ops.js"), h.CONTEXT, {
  filename: "slides/modules/24_bulk_ops.js"
});

var ROW_HEIGHT = 30;
var MENU_PADDING = 4;
var MENU_WIDTH = 190;
var MENU_HEIGHT = 7 * ROW_HEIGHT + 2 * MENU_PADDING;

/* The tiny DOM has no layout engine; a rect set here is the only geometry. */
dom.El.prototype.getBoundingClientRect = function () {
  return this._rect || { left: 0, top: 0, right: 0, bottom: 0, width: 0, height: 0 };
};

var WIN_LISTENERS = Object.create(null);
WIN.innerWidth = 1440;
WIN.innerHeight = 900;
WIN.addEventListener = function (type, handler) {
  (WIN_LISTENERS[type] = WIN_LISTENERS[type] || []).push(handler);
};
WIN.removeEventListener = function (type, handler) {
  WIN_LISTENERS[type] = (WIN_LISTENERS[type] || []).filter(function (entry) {
    return entry !== handler;
  });
};
function fireWindow(type) {
  (WIN_LISTENERS[type] || []).slice().forEach(function (handler) {
    handler({ type: type });
  });
}

function el(tag, cls, text) {
  var node = doc.createElement(tag);
  if (cls) node.className = cls;
  if (text !== undefined && text !== null) node.textContent = text;
  return node;
}

function rect(node, left, top, right, bottom) {
  node._rect = {
    left: left, top: top, right: right, bottom: bottom,
    width: right - left, height: bottom - top
  };
  return node;
}

function world(width, height) {
  var app = h.fixture();
  WIN.innerWidth = width;
  WIN.innerHeight = height;

  var shell = el("div");
  shell.id = "window-body-slides-1";
  doc.body.appendChild(shell);
  shell.appendChild(app);

  var toolbar = el("div", "slides-toolbar");
  toolbar.setAttribute("role", "toolbar");
  app.appendChild(toolbar);
  var row = el("div", "slides-toolbar-row slides-toolbar-row-main");
  toolbar.appendChild(row);
  var right = el("div", "toolbar-right");
  right.appendChild(el("button", "btn-icon", "AI"));
  right.appendChild(el("button", "btn-icon", "Share"));
  row.appendChild(right);

  var main = el("div", "slides-main");
  app.appendChild(main);
  var thumbs = el("div");
  thumbs.id = "sidebar-thumbs";
  main.appendChild(thumbs);
  var thumb = el("div", "sl-thumb");
  thumb.setAttribute("data-index", "0");
  thumbs.appendChild(thumb);
  var canvas = el("div");
  canvas.id = "slide-canvas";
  canvas.setAttribute("data-slide-id", "0");
  main.appendChild(canvas);
  var modal = el("div", "modal-host");
  modal.id = "slides-modal-container";
  app.appendChild(modal);

  /* Geometry of the shipped layout: two 36px toolbar rows, the right group
     scrolls horizontally and clips vertically, the editing surface starts
     under the toolbar. */
  rect(app, 0, 0, width, height);
  rect(toolbar, 0, 0, width, 36);
  rect(row, 0, 0, width, 36);
  row._clips = true;
  rect(right, Math.max(0, width - 340), 5, width - 14, 31);
  right._clips = true;
  rect(thumbs, 0, 36, 120, height - 36);
  rect(canvas, 120, 36, width, height - 36);

  doc.dispatchEvent({ type: "DOMContentLoaded", bubbles: false });
  var trigger = doc.getElementById("slides-review-btn");
  var menu = doc.getElementById("slides-review-menu");
  assert(trigger && menu, "the review trigger and menu are built");
  rect(trigger, width - 104, 7, width - 24, 29);
  menu.offsetWidth = MENU_WIDTH;
  menu.offsetHeight = MENU_HEIGHT;
  return {
    app: app, shell: shell, toolbar: toolbar, row: row, right: right,
    canvas: canvas, trigger: trigger, menu: menu
  };
}

function intersects(a, b) {
  return a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top;
}
function clipFor(node) {
  var clip = { left: 0, top: 0, right: WIN.innerWidth, bottom: WIN.innerHeight };
  for (var parent = node.parentNode; parent && parent.nodeType === 1; parent = parent.parentNode) {
    if (!parent._clips || !parent._rect) continue;
    clip = {
      left: Math.max(clip.left, parent._rect.left),
      top: Math.max(clip.top, parent._rect.top),
      right: Math.min(clip.right, parent._rect.right),
      bottom: Math.min(clip.bottom, parent._rect.bottom)
    };
  }
  return clip;
}
function visible(node) {
  for (var current = node; current; current = current.parentNode) {
    if (current.getAttribute && current.getAttribute("hidden") !== null) return false;
    if (current.style && (current.style.display === "none" || current.style.visibility === "hidden")) {
      return false;
    }
  }
  return true;
}
function depthOf(node) {
  var depth = 0;
  for (var current = node; current; current = current.parentNode) depth += 1;
  return depth;
}
function zOf(node) {
  var z = 0;
  for (var current = node; current; current = current.parentNode) {
    var value = parseInt(current._z, 10);
    if (!isNaN(value)) z = Math.max(z, value);
  }
  return z;
}
function collect(node, out) {
  out.push(node);
  node.children.forEach(function (child) { if (child.nodeType === 1) collect(child, out); });
}
function hitTest(x, y) {
  var nodes = [];
  collect(doc.body, nodes);
  var best = null;
  var bestZ = -Infinity;
  var bestDepth = -1;
  nodes.forEach(function (node) {
    if (!node._rect || !visible(node)) return;
    var box = node._rect;
    if (x < box.left || x > box.right || y < box.top || y > box.bottom) return;
    var clip = clipFor(node);
    if (x < clip.left || x > clip.right || y < clip.top || y > clip.bottom) return;
    var z = zOf(node);
    var depth = depthOf(node);
    if (z > bestZ || (z === bestZ && depth > bestDepth)) {
      best = node;
      bestZ = z;
      bestDepth = depth;
    }
  });
  return best;
}

/* Lay the menu out from the coordinates the shipped module wrote and the
   shipped row padding/height. */
function layoutMenu(menu) {
  var left = parseFloat(menu.style.left) || 0;
  var top = parseFloat(menu.style.top) || 0;
  var width = menu.offsetWidth || MENU_WIDTH;
  rect(menu, left, top, left + width, top + MENU_HEIGHT);
  menu._z = 1100;
  var items = menu.querySelectorAll(".slides-review-item");
  items.forEach(function (item, index) {
    var itemTop = top + MENU_PADDING + index * ROW_HEIGHT;
    rect(item, left + MENU_PADDING, itemTop,
      left + width - MENU_PADDING, itemTop + ROW_HEIGHT);
    item._z = 1100;
  });
  return items;
}

function assertRowsHit(menu, label) {
  var items = layoutMenu(menu);
  equal(items.length, 7, label + ": seven review rows");
  items.forEach(function (item, index) {
    var box = item._rect;
    assert(box.width > 0 && box.height > 0, label + ": row " + index + " has a real size");
    var x = (box.left + box.right) / 2;
    var y = (box.top + box.bottom) / 2;
    equal(hitTest(x, y), item, label + ": row " + index + " wins the pointer hit");
    assert(y > 36, label + ": row " + index + " is painted below the toolbar row");
  });
}

test("[STATIC] the menu is viewport-fixed while the toolbar keeps clipping its overflow", function () {
  var outline = h.readFile("slides/slides-outline.css");
  assert(/\.slides-review-menu\s*\{[^}]*position:\s*fixed/.test(outline),
    "the menu is viewport-fixed");
  assert(/\.slides-review-menu\s*\{[^}]*max-height:\s*calc\(100vh - 16px\)/.test(outline),
    "the menu height is clamped to the viewport");
  assert(!/\.slides-review-menu\s*\{[^}]*top:\s*100%/.test(outline),
    "the menu is no longer top:100% of the clipping toolbar row");
  assert(/\.slides-review-menu\s*\{[^}]*z-index:\s*var\(--z-popover\)/.test(outline),
    "the menu keeps the popover stacking layer");
  var css = h.readFile("slides/slides.css");
  assert(/\.slides-toolbar \.toolbar-right\s*\{[^}]*overflow-y:\s*hidden/.test(css),
    "the toolbar right group still clips its vertical overflow");
  var module = h.readFile("slides/modules/28_outline_init.js");
  assert(module.indexOf("getBoundingClientRect") >= 0, "the menu is placed from the trigger rect");
  assert(module.indexOf("\"resize\"") >= 0 && module.indexOf("\"scroll\"") >= 0,
    "resize and toolbar scroll reposition the menu");
});

test("[RUNTIME] Review opens as a visible, hit-testable menu at 865 and 1440 px", function () {
  [[865, 800], [1440, 900]].forEach(function (size) {
    var width = size[0];
    var height = size[1];
    var w = world(width, height);
    var label = width + "px";
    equal(w.menu.hasAttribute("hidden"), true, label + ": collapsed initially");
    w.trigger.click();
    equal(w.menu.hasAttribute("hidden"), false, label + ": menu opened");
    equal(w.trigger.getAttribute("aria-expanded"), "true", label + ": aria-expanded");
    equal(w.menu.parentNode, w.shell, label + ": menu is hosted outside the toolbar");
    assert(!w.menu.closest(".slides-toolbar"), label + ": menu is not inside the clipping toolbar");
    equal(doc.activeElement, w.menu.querySelector("button"), label + ": first row focused");

    layoutMenu(w.menu);
    var box = w.menu._rect;
    assert(box.left >= 0 && box.top >= 0 && box.right <= width && box.bottom <= height,
      label + ": the whole menu is inside the viewport (" + JSON.stringify(box) + ")");
    assert(box.top >= w.trigger._rect.bottom, label + ": the menu starts below the trigger");
    assert(intersects(box, w.canvas._rect), label + ": the menu overlaps the editing surface");
    assert(zOf(w.menu) > zOf(w.canvas), label + ": the menu paints above the editing surface");
    assertRowsHit(w.menu, label);
  });
});

test("[RUNTIME][NEGATIVE] the old absolute-in-toolbar menu loses every pointer hit", function () {
  var w = world(865, 800);
  var wrap = el("div", "slides-review-wrap");
  var oldMenu = el("div", "slides-review-menu");
  oldMenu.setAttribute("role", "menu");
  for (var i = 0; i < 7; i++) oldMenu.appendChild(el("button", "slides-review-item", "Item " + i));
  wrap.appendChild(oldMenu);
  w.right.appendChild(wrap);

  var trigger = w.trigger._rect;
  oldMenu.style.left = (trigger.right - MENU_WIDTH) + "px";
  oldMenu.style.top = (trigger.bottom + 4) + "px";
  oldMenu.offsetWidth = MENU_WIDTH;
  oldMenu.offsetHeight = MENU_HEIGHT;

  assert(oldMenu.parentNode === wrap, "the control menu is nested in the clipping toolbar");
  var clip = clipFor(oldMenu);
  assert(clip.bottom <= 31, "the toolbar right group clips the control menu below its row");

  var items = layoutMenu(oldMenu);
  equal(items.length, 7, "seven control rows");
  var misses = 0;
  items.forEach(function (item) {
    var box = item._rect;
    if (hitTest((box.left + box.right) / 2, (box.top + box.bottom) / 2) !== item) misses += 1;
  });
  equal(misses, 7, "all seven rows miss the pointer hit in the old nested geometry");
});

test("[RUNTIME] every one of the seven rows dispatches its own review command", function () {
  var w = world(865, 800);
  var names = ["GBSlidesOutlineView", "GBSlidesFindReplace", "GBSlidesSections",
    "GBSlidesBulk", "GBSlidesNotes", "GBSlidesAccessibility", "GBSlidesProperties"];
  var calls = Object.create(null);
  var originals = Object.create(null);
  names.forEach(function (name) {
    calls[name] = 0;
    originals[name] = WIN[name].open;
    WIN[name].open = function () {
      calls[name] += 1;
      return originals[name].apply(WIN[name], arguments);
    };
  });
  try {
    names.forEach(function (name, index) {
      if (w.menu.hasAttribute("hidden")) w.trigger.click();
      var items = layoutMenu(w.menu);
      items[index].focus();
      equal(doc.activeElement, items[index], "row " + index + " takes keyboard focus");
      items[index].click();
      equal(calls[name], 1, "row " + index + " dispatched " + name);
      equal(w.menu.hasAttribute("hidden"), true, "row " + index + " closed the menu");
      h.O.closePanels();
      var cancel = doc.querySelector('.slides-tools-dialog [data-i18n="slides-outline-cancel"]');
      if (cancel) cancel.click();
    });
  } finally {
    names.forEach(function (name) { WIN[name].open = originals[name]; });
  }
});

test("[RUNTIME] Escape, outside click, focus return and resize keep the menu usable", function () {
  var w = world(1440, 900);
  w.trigger.click();
  var items = w.menu.querySelectorAll("button");
  equal(doc.activeElement, items[0], "first row focused");
  w.menu.dispatchEvent({ type: "keydown", key: "ArrowDown", bubbles: true });
  equal(doc.activeElement, items[1], "ArrowDown moved focus");
  w.menu.dispatchEvent({ type: "keydown", key: "ArrowUp", bubbles: true });
  equal(doc.activeElement, items[0], "ArrowUp moved focus");
  w.menu.dispatchEvent({ type: "keydown", key: "Escape", bubbles: true });
  equal(w.menu.hasAttribute("hidden"), true, "Escape on a row closed the menu");
  equal(doc.activeElement, w.trigger, "focus returned to the trigger");

  w.trigger.click();
  equal(w.menu.hasAttribute("hidden"), false, "menu reopened");
  doc.dispatchEvent({ type: "keydown", key: "Escape", bubbles: false });
  equal(w.menu.hasAttribute("hidden"), true, "Escape outside the menu closed it");
  equal(doc.activeElement, w.trigger, "focus returned from the document Escape");

  w.trigger.click();
  w.canvas.click();
  equal(w.menu.hasAttribute("hidden"), true, "outside click closed the menu");

  w.trigger.click();
  layoutMenu(w.menu);
  WIN.innerWidth = 865;
  WIN.innerHeight = 800;
  rect(w.app, 0, 0, 865, 800);
  rect(w.row, 0, 0, 865, 36);
  rect(w.right, 525, 5, 851, 31);
  rect(w.canvas, 120, 36, 865, 800);
  rect(w.trigger, 761, 7, 841, 29);
  fireWindow("resize");
  layoutMenu(w.menu);
  assert(w.menu._rect.right <= 865, "the resized menu stays inside the viewport");
  assert(w.menu._rect.left >= 8, "the resized menu keeps the viewport margin");
  assertRowsHit(w.menu, "after resize");
});

h.finish();
