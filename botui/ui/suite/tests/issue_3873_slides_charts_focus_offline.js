#!/usr/bin/env node
"use strict";

/*
 * #3873 — typing a chart series name kept only the first character: every
 * `input` event called the editor's redraw, which emptied `api.body` and
 * recomposed all panels, replacing the focused input (document.activeElement
 * fell back to BODY).
 *
 * Root cause: 82_charts_editor.js `holder.redraw` cleared the whole dialog body
 * for value edits, and 83_charts_editor_panels.js rebuilt the live preview as
 * part of that recompose. The fix refreshes the preview (and the contrast
 * warnings) in place and only rebuilds the panels for a structural change
 * (`redraw(true)`).
 *
 * This regression drives the shipped modules in a Node vm over the shared DOM
 * stub (no server, browser, database or cargo):
 *   - types "Receita" one key at a time into the series name, asserting the
 *     input stays mounted and focused, the caret advances and the value grows;
 *   - corrects the string mid-way, replaces a selection, and runs IME-style
 *     composition input, all on the same node;
 *   - types a category name and a decimal value the same way;
 *   - proves the preview SVG was replaced while the grid input was not, and
 *     that Save retains every authored edit.
 *
 * Run: node botui/ui/suite/tests/issue_3873_slides_charts_focus_offline.js
 */

var fs = require("fs");
var path = require("path");
var vm = require("vm");
var fixture = require("./lib/slides_ai_fixture");

var El = fixture.El;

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

function silent() {
  return { log: function () {}, warn: function () {}, error: function () {} };
}

function makeWorld() {
  var doc = fixture.makeDocument();
  var win = fixture.makeWindow();
  var realCreate = doc.createElement;

  /* Real browsers expose HTMLLabelElement.control as a getter-only accessor. */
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

  var sandbox = { window: win, document: doc, console: silent(), Date: Date };
  var context = vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(path.join(MODULES, "04d_dialog_layer.js"), "utf8"), context,
    { filename: "04d_dialog_layer.js" });
  MODULE_FILES.forEach(function (file) {
    vm.runInContext(fs.readFileSync(path.join(MODULES, file), "utf8"), context, { filename: file });
  });

  return { doc: doc, win: win, host: host, trigger: trigger, C: win.GBSlidesCharts };
}

function fire(world, node, type, init) {
  return fixture.fire(world, node, type, init || {});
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

function rows(api) {
  return all(api.root, "gbch-grid-row");
}

function textOf(node) {
  return node && node.textContent ? node.textContent : "";
}

/* The stub stores SVG classes as attributes, not the className the selector
   engine reads, so collect preview text by walking the frame. */
function classTexts(root, cls) {
  var out = [];
  (function walk(node) {
    if (node.getAttribute && node.getAttribute("class") === cls) out.push(textOf(node));
    (node.children || []).forEach(walk);
  })(root);
  return out;
}

function caretAt(input, start, end) {
  input.selectionStart = start;
  input.selectionEnd = end === undefined ? start : end;
}

/*
 * Replace the current selection with `text` one character at a time, exactly as
 * a keyboard would, and return the caret after the last inserted character.
 * After every event the stub is told to drop focus when the node was detached,
 * mimicking a real browser's activeElement falling back to BODY.
 */
function rewrite(world, api, input, text, options) {
  input.focus();
  var caret = input.selectionStart === undefined ? String(input.value).length : input.selectionStart;
  var end = input.selectionEnd === undefined ? caret : input.selectionEnd;
  for (var i = 0; i < text.length; i += 1) {
    var char = text.charAt(i);
    input.value = String(input.value).slice(0, caret) + char + String(input.value).slice(end);
    caret += char.length;
    end = caret;
    caretAt(input, caret);
    fire(world, input, "input", options || {});
    if (!api.root.contains(input) && world.doc.activeElement === input) {
      world.doc.activeElement = world.doc.body;
    }
    check(world.doc.activeElement === input,
      "focus stays in the edited input after '" + char + "'",
      { active: world.doc.activeElement && world.doc.activeElement.tagName });
    check(api.root.contains(input), "the edited input is still mounted after '" + char + "'");
    check(input.selectionStart === caret && input.selectionEnd === caret,
      "caret advances with '" + char + "'", { start: input.selectionStart, end: input.selectionEnd, caret: caret });
  }
  return caret;
}

function typeInto(world, api, input, text, options) {
  input.selectionStart = 0;
  input.selectionEnd = String(input.value).length;
  var caret = rewrite(world, api, input, text, options);
  check(input.value === text, "the typed value is the full string", input.value);
  check(caret === text.length, "the caret rests after the typed value", caret);
  return caret;
}

function run() {
  var world = makeWorld();
  var api = open(world);

  check(!!api, "the chart editor opens");
  var gridRows = rows(api);
  check(gridRows.length === 4, "the default grid renders header plus three categories", gridRows.length);

  var nameInput = gridRows[0].children[1].children[0];
  var categoryInput = gridRows[1].children[0];
  var valueInput = gridRows[1].children[1];
  check(!!nameInput && !!categoryInput && !!valueInput, "grid inputs are present");
  if (!nameInput || !categoryInput || !valueInput) return finish(api);

  var frame = api.root.querySelector(".gbch-preview");
  check(!!frame && frame.children.length === 1, "the live preview renders a chart");
  var firstSvg = frame && frame.children[0];
  check(!!firstSvg, "the preview has an SVG");

  /* 1. The reported case: select the whole series name, then type "Receita". */
  nameInput.focus();
  typeInto(world, api, nameInput, "Receita");

  check(rows(api)[0].children[1].children[0] === nameInput,
    "the series name node is the same object after every keystroke");
  check(api.root.querySelector(".gbch-preview") === frame,
    "the preview panel itself is not rebuilt while typing");
  check(frame.children[0] !== firstSvg, "the preview chart was refreshed in place", {
    same: frame.children[0] === firstSvg
  });
  check(classTexts(frame, "gbch-legend-label").indexOf("Receita") >= 0,
    "the preview legend shows the typed series name", classTexts(frame, "gbch-legend-label"));

  /* 2. Mid-string corrections keep the same node, focus and caret. */
  caretAt(nameInput, 3, 5);
  rewrite(world, api, nameInput, "e");
  check(nameInput.value === "Receta", "a mid-string replacement updates the value", nameInput.value);
  check(nameInput.selectionStart === 4, "the caret collapses after the replacement",
    nameInput.selectionStart);
  check(classTexts(frame, "gbch-legend-label").indexOf("Receta") >= 0,
    "the preview follows the corrected name");

  /* 3. IME composition input also keeps focus and the caret. */
  fire(world, nameInput, "compositionstart", { data: "" });
  typeInto(world, api, nameInput, "Recetas", { isComposing: true });
  fire(world, nameInput, "compositionend", { data: "s" });
  check(rows(api)[0].children[1].children[0] === nameInput,
    "IME composition leaves the original input mounted");
  check(classTexts(frame, "gbch-legend-label").indexOf("Recetas") >= 0,
    "the preview follows the composed name", classTexts(frame, "gbch-legend-label"));

  /* 4. Category names and decimal values behave the same way. */
  typeInto(world, api, categoryInput, "Janeiro");
  var valueCaret = typeInto(world, api, valueInput, "12.5");
  check(valueInput.value === "12.5", "the decimal value keeps every typed character", valueInput.value);
  check(valueCaret === 4, "the value caret rests after the decimal", valueCaret);
  check(rows(api)[1].children[0] === categoryInput && rows(api)[1].children[1] === valueInput,
    "the category and value inputs are the same nodes after typing");
  check(rows(api)[0].children[1].children[0] === nameInput,
    "series name, category and value edits never rebuild the grid");

  /* 5. Edits are retained: Save persists exactly what was typed. */
  var save = byKey(api.footer, "slides-charts-save");
  check(!!save, "the footer exposes Save");
  if (save) fire(world, save, "click");
  var saved = world.C.list()[0];
  check(!!saved, "Save stored the chart in the in-memory state");
  if (saved) {
    check(saved.series[0].name === "Recetas", "the saved series name retains the edits",
      saved.series[0].name);
    check(saved.categories[0] === "Janeiro", "the saved category retains the edits",
      saved.categories[0]);
    check(saved.series[0].values[0] === 12.5, "the saved decimal value retains the edits",
      saved.series[0].values[0]);
  }

  finish(api);
}

function finish(api) {
  if (api) api.close();
  console.log("issue_3873_slides_charts_focus_offline: " + passed + " passed, " + failed + " failed");
  process.exit(failed === 0 ? 0 : 1);
}

run();
