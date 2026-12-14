#!/usr/bin/env node
"use strict";

/*
 * #3679 — the scientific keypad must stay usable:
 *   - SCI_KEYS carries 0, ".", backspace and "=" while the standard pad does
 *     not borrow any scientific operators;
 *   - standard and scientific modes never render DEG twice (toolbar + hint);
 *   - the calculator tabs use calculator translation keys, not the borrowed
 *     Products/XRM ones;
 *   - every key row meets the 44px touch target.
 *
 * Offline only: reads the shipped fragment/CSS from disk and runs the real
 * state/render modules in the shared tiny-DOM sandbox. No server, browser,
 * network or cargo is used.
 *
 * Run: node botui/ui/suite/tests/issue_3679_offline.js
 */

var fs = require("fs");
var path = require("path");
var h = require("./shared_ui_harness");

var test = h.test;
var assert = h.assert;
var src = h.src;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var ROOT = path.resolve(__dirname, "..", "..", "..", "..");
var LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

function repo(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function keyValues(rows) {
  var values = [];
  rows.forEach(function (row) {
    row.forEach(function (key) { values.push(key.value); });
  });
  return values;
}

function keyCount(rows) {
  return rows.reduce(function (total, row) { return total + row.length; }, 0);
}

function bootCalculator() {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  sandbox.context.GBCalcEngine = {
    evaluate: function () { return 1; },
    format: function (value) { return String(value); },
  };
  load("calculator/modules/01_state.js", sandbox);
  load("calculator/modules/02_render.js", sandbox);
  var app = sandbox.context.GBCalc;
  assert(app, "calculator namespace loaded");

  function el(tag) { return doc.createElement(tag); }
  var box = el("div");
  var angle = el("button");
  var hint = el("span");
  var pad = el("div");
  var sci = el("div");
  var converter = el("div");
  var more = el("button");
  var tabs = ["standard", "scientific", "convert"].map(function (name) {
    var tab = el("button");
    tab.setAttribute("data-tab", name);
    return tab;
  });
  var map = {
    "#gb-calc-angle": angle,
    "#gb-calc-modehint": hint,
    "#gb-calc-pad": pad,
    "#gb-calc-sci": sci,
    "#gb-calc-converter": converter,
    "#gb-calc-sci-toggle": more,
  };
  box.querySelector = function (selector) { return map[selector] || null; };
  box.querySelectorAll = function (selector) {
    return selector === ".gb-calc-tab" ? tabs : [];
  };
  doc._ids["gb-calc-root"] = box;
  return { app: app, doc: doc, box: box, angle: angle, hint: hint, pad: pad, sci: sci, more: more };
}

function padValues(padEl) {
  return padEl.children.map(function (child) { return child.getAttribute("data-key"); });
}

// ----- key layouts ---------------------------------------------------------

test("scientific keys keep the complete entry row", function () {
  var sandbox = bootCalculator();
  var sci = keyValues(sandbox.app.SCI_KEYS);
  ["0", ".", "⌫", "=", "±", "1", "9", "/", "*", "-", "+", "C"].forEach(function (key) {
    assert(sci.indexOf(key) !== -1, "scientific keypad is missing " + key);
  });
  assert(keyCount(sandbox.app.SCI_KEYS) >= 30, "scientific keypad is unexpectedly small");
});

test("standard keys do not borrow scientific functions", function () {
  var sandbox = bootCalculator();
  var standard = keyValues(sandbox.app.STANDARD_KEYS);
  ["sin(", "cos(", "tan(", "asin(", "sqrt(", "^", "^2", "π", "!", "abs(", "exp(", "1/"].forEach(function (key) {
    assert(standard.indexOf(key) === -1, "standard keypad leaked scientific key " + key);
  });
  ["0", ".", "⌫", "="].forEach(function (key) {
    assert(standard.indexOf(key) !== -1, "standard keypad lost " + key);
  });
});

// ----- rendered pads and modes --------------------------------------------

test("scientific mode renders its own complete pad and hides the standard one", function () {
  var boot = bootCalculator();
  var app = boot.app;
  app.state.tab = "scientific";
  app.renderPads();
  app.renderTabs();

  var sciValues = padValues(boot.sci);
  ["0", ".", "⌫", "="].forEach(function (key) {
    assert(sciValues.indexOf(key) !== -1, "rendered scientific pad is missing " + key);
  });
  assert(boot.pad.hidden === true, "standard pad must not stack under scientific mode");
  assert(boot.sci.hidden === false, "scientific pad must be visible");

  app.state.tab = "standard";
  app.renderTabs();
  assert(boot.pad.hidden === false, "standard pad must be visible in standard mode");
  assert(boot.sci.hidden === true, "scientific pad must be hidden in standard mode");
});

test("DEG is rendered once, by the toolbar, and never repeated in the hint", function () {
  var boot = bootCalculator();
  var app = boot.app;

  ["standard", "scientific"].forEach(function (mode) {
    app.state.tab = mode;
    app.state.angle = "deg";
    app.renderAngle();
    assert(boot.angle.textContent === "DEG", mode + " mode keeps the toolbar angle label");
    assert(boot.hint.textContent === "", mode + " mode must not repeat the angle in the hint");
    var rendered = boot.angle.textContent + " " + boot.hint.textContent;
    assert((rendered.match(/DEG/g) || []).length === 1, mode + " mode renders DEG twice");
  });
});

test("secondary scientific functions stay in an expandable bank", function () {
  var boot = bootCalculator();
  var app = boot.app;
  var more = keyValues(app.SCI_MORE_KEYS);
  assert(more.length > 0, "the secondary scientific bank is empty");
  ["^", "π", "abs(", "exp(", "1/", "!"].forEach(function (key) {
    assert(more.indexOf(key) !== -1, "secondary bank is missing " + key);
    assert(keyValues(app.STANDARD_KEYS).indexOf(key) === -1, "standard pad leaked " + key);
  });

  app.state.tab = "scientific";
  app.state.sciMore = false;
  app.renderPads();
  app.renderTabs();
  assert(boot.more.hidden === false, "scientific mode exposes the bank toggle");
  assert(boot.more.getAttribute("aria-expanded") === "false", "bank starts collapsed");
  assert(boot.sci.classList.contains("is-expanded") === false, "bank starts collapsed");

  app.state.sciMore = true;
  app.renderTabs();
  assert(boot.more.getAttribute("aria-expanded") === "true", "bank expands");
  assert(boot.sci.classList.contains("is-expanded") === true, "expanded class reaches the pad");
  assert(boot.more.textContent === "Less", "the toggle names the collapse action");
});

// ----- markup, locale keys and touch targets ------------------------------

test("calculator tabs use calculator keys, not Products/XRM keys", function () {
  var html = src("calculator/calculator.html");
  assert(html.indexOf("products-pricelist") === -1, "calculator borrows a Products key");
  assert(html.indexOf("xrm-") === -1, "calculator borrows an XRM key");
  assert(html.indexOf('data-i18n="calculator-mode-standard"') !== -1, "Standard tab has no calculator key");
  assert(html.indexOf('data-i18n="calculator-mode-convert"') !== -1, "Convert tab has no calculator key");
  LOCALES.forEach(function (locale) {
    var catalog = repo("botlib/locales/" + locale + "/apps.ftl");
    ["calculator-mode-standard", "calculator-mode-convert"].forEach(function (key) {
      assert(new RegExp("^" + key + " = .+", "m").test(catalog), locale + " is missing " + key);
    });
  });
});

test("key rows meet the 44px touch target", function () {
  var css = src("calculator/calculator.css");
  function block(selector) {
    var match = new RegExp("\\" + selector + "\\s*\\{([^}]*)\\}").exec(css);
    assert(match, selector + " rule is missing");
    return match[1];
  }
  var standard = block(".gb-calc-standard");
  var sci = block(".gb-calc-sci");
  var key = block(".gb-calc-key");
  assert(/grid-auto-rows:\s*minmax\(44px/.test(standard), "standard key rows are below 44px");
  assert(/grid-auto-rows:\s*minmax\(44px/.test(sci), "scientific key rows are below 44px");
  assert(/min-height:\s*44px/.test(key), "keys do not enforce a 44px minimum height");
});

h.finish();
