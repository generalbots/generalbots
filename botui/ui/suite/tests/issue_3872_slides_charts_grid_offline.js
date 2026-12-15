#!/usr/bin/env node
"use strict";

/*
 * #3872 — the local chart editor showed a partial data grid, never rendered its
 * styling panels, and the footer Close could not dismiss it.
 *
 * Two root causes, both exercised here against the shipped modules in a Node vm
 * over the #3862 DOM stub (no server, browser, database or cargo):
 *   1. U.field/U.checkbox/U.select assigned the getter-only
 *      HTMLLabelElement.control, which throws in strict mode. stylingPanel (and
 *      with it every later panel) aborted after the grid had been appended.
 *   2. the footer handlers called `dialog.close()`; onBuild runs before
 *      U.openDialog returns, so a build failure left `dialog` undefined and the
 *      click threw instead of dismissing the editor.
 *
 * Acceptance covered: all categories/series render with every panel, structural
 * edits keep their data, and both the footer Close and Escape dismiss the
 * dialog and restore focus to the toolbar button. Both the production dialog
 * layer mount and the bare body fallback are checked.
 *
 * Run: node botui/ui/suite/tests/issue_3872_slides_charts_grid_offline.js
 */

var fs = require("fs");
var path = require("path");
var vm = require("vm");
var fixture = require("./lib/slides_ai_fixture");

var El = fixture.El;
var key = fixture.key;

var SUITE = path.resolve(__dirname, "..");
var MODULES = path.join(SUITE, "slides", "modules");
var MODULE_FILES = [
  "75_charts_state.js",
  "76_charts_style.js",
  "77_charts_render_basic.js",
  "78_charts_render_circular.js",
  "79_charts_render_cartesian.js",
  "80_charts_linking.js",
  "81_charts_dialog.js",
  "82_charts_editor.js",
  "83_charts_editor_panels.js"
];

var passed = 0;
var failed = 0;

function check(condition, label, detail) {
  if (condition) { passed += 1; return; }
  failed += 1;
  console.error("FAIL:", label, detail === undefined ? "" : JSON.stringify(detail));
}

function test(name, fn) {
  try {
    fn();
  } catch (error) {
    failed += 1;
    console.error("FAIL:", name, "::", error && error.message ? error.message : error);
  }
}

function silent() {
  return { log: function () {}, warn: function () {}, error: function () {} };
}

function makeWorld(options) {
  options = options || {};
  var doc = fixture.makeDocument();
  var win = fixture.makeWindow();
  var realCreate = doc.createElement;

  /* A real browser exposes HTMLLabelElement.control as a getter-only accessor:
     any strict-mode write throws. Recreate that so a regression cannot pass by
     silently succeeding on the plain-object stub. */
  doc.createElement = function (tag) {
    var node = realCreate(tag);
    if (String(tag).toLowerCase() === "label") {
      Object.defineProperty(node, "control", {
        enumerable: true,
        get: function () {
          var found = null;
          (node.children || []).some(function (child) {
            if (child.tagName && /^(INPUT|SELECT|TEXTAREA)$/.test(child.tagName)) {
              found = child;
              return true;
            }
            return false;
          });
          return found;
        }
      });
    }
    return node;
  };
  doc.createElementNS = function (ns, tag) { return realCreate(tag); };

  var app = El("div");
  app.id = "slides-app";
  var host = El("div");
  host.id = "slides-modal-container";
  app.appendChild(host);
  var trigger = El("button");
  trigger.id = "slChartsBtn";
  trigger.setAttribute("data-i18n", "slides-charts-open");
  doc.body.appendChild(app);
  doc.body.appendChild(trigger);

  win.gbT = function (key, fallback) { return fallback; };
  win.GBSlidesMasters = {
    state: { themes: { t1: { flat: { "color.accent1": "#336699" } } }, master: { defaultThemeId: "t1" } },
    view: function (raw) { return raw; }
  };

  var sandbox = {
    window: win,
    document: doc,
    console: silent(),
    Date: Date
  };
  var context = vm.createContext(sandbox);
  if (options.layer) {
    vm.runInContext(fs.readFileSync(path.join(MODULES, "04d_dialog_layer.js"), "utf8"), context,
      { filename: "04d_dialog_layer.js" });
  }
  MODULE_FILES.forEach(function (file) {
    vm.runInContext(fs.readFileSync(path.join(MODULES, file), "utf8"), context, { filename: file });
  });

  return {
    doc: doc,
    win: win,
    host: host,
    trigger: trigger,
    C: win.GBSlidesCharts
  };
}

function fire(world, node, type, init) {
  return fixture.fire(world, node, type, init || {});
}

function click(world, node) {
  return fire(world, node, "click");
}

function all(root, cls) {
  return root.querySelectorAll("." + cls);
}

function byKey(root, keyName) {
  return root.querySelector('[data-i18n="' + keyName + '"]');
}

function open(world) {
  world.trigger.focus();
  return world.C.editor.open(null, 0);
}

function closeWithFooter(world, api) {
  var button = byKey(api.footer, "slides-charts-close");
  check(!!button, "footer Close button exists");
  click(world, button);
}

function grid(world, api) {
  var rows = all(api.root, "gbch-grid-row");
  return {
    rows: rows,
    header: rows[0],
    headerCells: rows.length ? rows[0].children.length : 0,
    categoryRows: rows.slice(1)
  };
}

function runLayerWorld() {
  var world = makeWorld({ layer: true });

  test("renders every panel and defaults", function () {
    var api = open(world);
    var view = grid(world, api);
    check(!!api, "the editor returns a dialog handle");
    check(view.rows.length === 4, "header plus three default categories render", view.rows.length);
    check(view.headerCells === 2, "header renders the category plus the default series", view.headerCells);
    check(view.categoryRows.every(function (row) { return row.children.length === 2; }),
      "each category row has a label and one value per series");
    var sections = all(api.root, "gbch-section");
    check(sections.length === 5, "data, styling, link, accessibility and preview panels render", sections.length);
    var title = api.root.querySelector('[data-i18n-placeholder="slides-charts-chart-title-placeholder"]');
    check(!!title, "the styling panel rendered its title control");
    check(!!api.root.querySelector("select"), "the styling panel rendered its chart type select");
    check(!!api.root.querySelector(".gbch-preview"), "the live preview panel rendered");
    check(all(api.root, "gbch-grid-row").length === view.rows.length, "the grid is not duplicated");
    var overlay = api.root.parentNode;
    check(overlay && overlay.parentNode === world.host,
      "the layer mounts the dialog inside the slides host",
      overlay && overlay.parentNode && overlay.parentNode.getAttribute("id"));
    closeWithFooter(world, api);
    check(overlay.parentNode === null, "the dialog is dismissed after the panel assertions");
  });

  test("adds series and categories without losing authored values", function () {
    var api = open(world);
    var view = grid(world, api);
    var nameInput = view.header.children[1].children[0];
    nameInput.value = "Revenue";
    fire(world, nameInput, "input");

    click(world, byKey(api.root, "slides-charts-add-series"));
    view = grid(world, api);
    check(view.headerCells === 3, "the new series adds a header cell", view.headerCells);
    check(view.header.children[1].children[0].value === "Revenue",
      "the renamed first series survives the structural redraw");
    check(view.categoryRows.every(function (row) { return row.children.length === 3; }),
      "every category row gains a value cell for the new series");

    click(world, byKey(api.root, "slides-charts-add-category"));
    view = grid(world, api);
    check(view.rows.length === 5, "the new category adds a grid row", view.rows.length);
    check(view.categoryRows.every(function (row) { return row.children.length === 3; }),
      "the new category row still carries both series");
    check(view.header.children[1].children[0].value === "Revenue",
      "the series name survives the category redraw");
    check(all(api.root, "gbch-section").length === 5,
      "all panels still render after authoring changes");
    var overlay = api.root.parentNode;
    closeWithFooter(world, api);
    check(overlay.parentNode === null, "footer Close dismisses the edited dialog");
  });

  test("footer Close returns focus to the toolbar", function () {
    var api = open(world);
    var overlay = api.root.parentNode;
    closeWithFooter(world, api);
    check(overlay.parentNode === null, "footer Close removes the overlay");
    check(world.doc.activeElement === world.trigger, "focus returns to the toolbar trigger",
      world.doc.activeElement && world.doc.activeElement.id);
    check(world.win.GBSlidesDialogLayer.depth() === 0, "the dialog stack is empty");
  });

  test("Escape closes the topmost dialog and returns focus", function () {
    var api = open(world);
    var overlay = api.root.parentNode;
    fire(world, world.doc.body, "keydown", key("Escape"));
    check(overlay.parentNode === null, "Escape removes the overlay");
    check(world.doc.activeElement === world.trigger, "Escape returns focus to the toolbar trigger");
    check(world.win.GBSlidesDialogLayer.depth() === 0, "Escape empties the dialog stack");
  });

  test("header close also dismisses", function () {
    var api = open(world);
    var overlay = api.root.parentNode;
    click(world, api.root.querySelector(".gbch-dialog-close"));
    check(overlay.parentNode === null, "header close removes the overlay");
    check(world.doc.activeElement === world.trigger, "header close returns focus to the toolbar trigger");
  });
}

function runBodyWorld() {
  var world = makeWorld({ layer: false });

  test("fallback mount: footer Close dismisses and restores focus", function () {
    var api = open(world);
    var overlay = api.root.parentNode;
    check(overlay.parentNode === world.doc.body, "without the layer the overlay mounts on body");
    closeWithFooter(world, api);
    check(overlay.parentNode === null, "fallback footer Close removes the overlay");
    check(world.doc.activeElement === world.trigger, "fallback footer Close returns focus to the toolbar");
  });

  test("fallback mount: Escape dismisses and restores focus", function () {
    var api = open(world);
    var overlay = api.root.parentNode;
    fire(world, world.doc.body, "keydown", key("Escape"));
    check(overlay.parentNode === null, "fallback Escape removes the overlay");
    check(world.doc.activeElement === world.trigger, "fallback Escape returns focus to the toolbar");
  });
}

runLayerWorld();
runBodyWorld();

console.log("issue_3872_slides_charts_grid_offline: " + passed + " passed, " + failed + " failed");
process.exit(failed === 0 ? 0 : 1);
