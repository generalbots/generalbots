#!/usr/bin/env node
"use strict";

/*
 * #3871 — “Ready” only with real, editable master/theme fields.
 *
 * Runs the shipped masters modules in a Node vm over the offline slides DOM
 * stub. Regression coverage:
 *   - a populated local deck renders the theme/layout controls and only then
 *     reports Ready (also under a getter-only HTMLLabelElement.control, the
 *     DOM shape that used to abort the panel build in Chromium)
 *   - a construction failure shows a localized explanation plus a reload
 *     action and never reports Ready
 *   - a builder that renders no editable field is treated the same way
 *   - the reload action recovers the editor once construction works again
 *
 * Run: node botui/ui/suite/tests/issue_3871_slides_masters_status_offline.js
 */

var assert = require("assert");
var fs = require("fs");
var path = require("path");
var vm = require("vm");
var dom = require("./webtest-slides-outline/00_dom");

var DOC = dom.document;
var realCreateElement = DOC.createElement;
var SUITE_DIR = path.resolve(__dirname, "..");
var MODULE_RELS = [
  "60_masters_state.js",
  "61_masters_cascade.js",
  "62_masters_dialog.js",
  "63_masters_panels_a.js",
  "64_masters_panels_b.js",
  "64b_masters_review.js",
  "64c_masters_review_dom.js",
  "65_masters_init.js"
];

var passed = 0;
var failed = 0;
var results = [];

function noop() {}

function test(name, fn) {
  try {
    fn();
    passed += 1;
    results.push({ status: "PASS", name: name });
  } catch (error) {
    failed += 1;
    results.push({ status: "FAIL", name: name, error: error.message });
  }
}

function read(rel) {
  return fs.readFileSync(path.join(SUITE_DIR, rel), "utf8");
}

function readonlyLabel(tag) {
  var label = realCreateElement(tag);
  Object.defineProperty(label, "control", {
    enumerable: true,
    get: function () {
      var found = null;
      label.childNodes.forEach(function (child) {
        if (!found && child.tagName && /^(INPUT|SELECT|TEXTAREA)$/.test(child.tagName)) found = child;
      });
      return found;
    }
  });
  return label;
}

function makeWorld(readonlyControl) {
  DOC.body.textContent = "";
  DOC.activeElement = null;
  DOC.readyState = "complete";
  DOC.addEventListener = noop;
  DOC.removeEventListener = noop;
  DOC.createElement = function (tag) {
    if (readonlyControl && String(tag).toLowerCase() === "label") return readonlyLabel(tag);
    return realCreateElement(tag);
  };

  var button = DOC.createElement("button");
  button.id = "slMastersBtn";
  button.type = "button";
  DOC.body.appendChild(button);

  var storage = new Map();
  var win = {
    gbT: function (key, fallback) { return fallback == null ? key : fallback; },
    localStorage: {
      getItem: function (key) { return storage.has(String(key)) ? storage.get(String(key)) : null; },
      setItem: function (key, value) { storage.set(String(key), String(value)); },
      removeItem: function (key) { storage.delete(String(key)); },
      clear: function () { storage.clear(); }
    },
    __SLIDES_PRESENTATION_ID: "deck-3871",
    getSlidesPresentationId: function () { return "deck-3871"; }
  };
  var context = vm.createContext({
    window: win,
    document: DOC,
    console: { log: noop, warn: noop, error: noop, debug: noop },
    Date: Date,
    Math: Math,
    JSON: JSON
  });
  MODULE_RELS.forEach(function (rel) {
    vm.runInContext(read("slides/modules/" + rel), context, { filename: rel });
  });
  return { win: win, masters: win.GBSlidesMasters, button: button };
}

function statusOf(dialog) {
  return dialog.querySelector(".sm-dialog-status");
}

function assertReady(dialog) {
  var status = statusOf(dialog);
  assert(status, "status region missing");
  assert.strictEqual(status.getAttribute("data-state"), "ready", "status is not ready");
  assert.strictEqual(status.textContent, "Ready", "Ready status text missing");
}

function assertUnavailable(dialog) {
  var status = statusOf(dialog);
  assert(status, "status region missing");
  assert.strictEqual(status.getAttribute("data-state"), "unavailable",
    "empty construction was not reported as unavailable");
  assert(status.textContent.indexOf("Ready") < 0, "empty construction still says Ready");
  assert(status.textContent.indexOf("nothing was changed") >= 0,
    "status does not explain that nothing changed");
  var empty = dialog.querySelector(".sm-empty");
  assert(empty, "empty state block missing");
  assert(empty.querySelector(".sm-empty-title"), "localized explanation title missing");
  assert(empty.querySelector(".sm-empty-hint"), "localized explanation body missing");
  assert(empty.querySelector(".sm-empty-retry"), "reload action missing");
  assert.strictEqual(dialog.querySelectorAll(".sm-theme-select").length, 0,
    "empty state should not pretend to have theme controls");
}

test("[#3871] populated deck renders editable theme fields before Ready", function () {
  var world = makeWorld(true);
  var M = world.masters;
  M.state = M.fresh();
  world.button.click();

  var dialog = DOC.querySelector(".sm-dialog");
  assert(dialog, "dialog missing");
  assertReady(dialog);
  assert(dialog.querySelector(".sm-theme-select"), "theme select missing");
  assert(dialog.querySelector(".sm-token-input"), "theme token input missing");
  assert(dialog.querySelector(".sm-layout-select"), "layout select missing");
  assert.strictEqual(M.hasEditableFields(dialog.querySelector(".sm-dialog-body")), true,
    "editable fields not detected");
  dialog.querySelector(".sm-dialog-close").click();
});

test("[#3871] status stays empty while the editor is still being built", function () {
  var world = makeWorld(false);
  var M = world.masters;
  M.state = M.fresh();
  var duringBuild = null;
  var api = M.openDialog({
    onBuild: function (dialog) {
      duringBuild = statusOf(dialog.root).textContent;
      var box = M.section("slides-masters-section-theme", "Theme tokens");
      var input = DOC.createElement("input");
      input.type = "text";
      input.className = "sm-token-input";
      box.appendChild(input);
      dialog.body.appendChild(box);
    }
  });
  assert.strictEqual(duringBuild, "", "Ready leaked into the status before the build finished");
  assertReady(api.root);
  api.close();
  assert.strictEqual(DOC.querySelectorAll(".sm-overlay").length, 0, "dialog did not close");
});

test("[#3871] failed construction shows an explanation and a reload action, never Ready", function () {
  var world = makeWorld(false);
  var M = world.masters;
  M.state = M.fresh();
  var original = M.buildThemePanel;
  M.buildThemePanel = function () { throw new Error("panel build failed"); };
  world.button.click();

  var dialog = DOC.querySelector(".sm-dialog");
  assert(dialog, "dialog missing after failure");
  assertUnavailable(dialog);
  assert.strictEqual(dialog.querySelector(".sm-local-note"), null,
    "partial build fragments left behind");

  M.buildThemePanel = original;
  dialog.querySelector(".sm-empty-retry").click();
  assertReady(dialog);
  assert(dialog.querySelector(".sm-theme-select"), "reload did not restore the editor");
  assert.strictEqual(dialog.querySelector(".sm-empty"), null, "empty state did not clear");
  dialog.querySelector(".sm-dialog-close").click();
});

test("[#3871] a build with zero editable fields is unavailable, not Ready", function () {
  var world = makeWorld(false);
  var M = world.masters;
  var api = M.openDialog({ onBuild: function () {} });
  assertUnavailable(api.root);
  api.close();
});

var rule = "=".repeat(72);
console.log("\n" + rule);
console.log("SLIDES #3871 — MASTERS STATUS / EMPTY EDITOR (OFFLINE)");
console.log(rule);
results.forEach(function (result) {
  console.log("[" + result.status + "] " + result.name +
    (result.error ? " — " + result.error : ""));
});
console.log(rule);
console.log("TOTAL: " + (passed + failed) + " | PASS: " + passed + " | FAIL: " + failed);
console.log("MODE: vm sandbox + offline DOM stub; real modules 60-65 + 64b/64c");
console.log(rule);

process.exitCode = failed > 0 ? 1 : 0;
