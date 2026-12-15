#!/usr/bin/env node
"use strict";

/*
 * #3781 follow-up — translating the Slides Find panel must keep its controls.
 *
 * Live UAT found the panel broken as shipped: the shared element translator
 * set textContent on every [data-i18n] node, so the Match case and Whole words
 * labels lost their nested checkboxes. readInputs() then threw on missing
 * #slides-fr-case / #slides-fr-whole and Find returned no matches.
 *
 * This offline contract runs the shipped i18n-elements.js, 20_outline_shared.js
 * and 22_find_replace.js over a DOM with real text nodes and pins:
 *   1. translating a label with a nested checkbox updates its text and keeps
 *      the checkbox (the general shared-module fix);
 *   2. data-i18n-html cannot replace a subtree that holds a control;
 *   3. the opened panel still has both option checkboxes after the same
 *      translatePage pass the suite MutationObserver runs;
 *   4. Find works after translation (the UAT report's 0 matches);
 *   5. Replace one uses the current replacement, Undo restores exact text;
 *   6. Replace all writes once and a second pass is idempotent.
 *
 * No browser, server, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3781_slides_find_i18n_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const CATALOG = {
  "test-option-label": "Option traduite",
  "slides-outline-fr-case": "Diferenciar maiúsculas",
  "slides-outline-fr-whole": "Palavras inteiras",
};

let passed = 0;
let failed = 0;

function test(name, fn) {
  try {
    fn();
    passed += 1;
    console.log("[PASS] " + name);
  } catch (error) {
    failed += 1;
    console.log("[FAIL] " + name + " — " + error.message);
  }
}

function read(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

const I18N_SOURCE = read("js/i18n-elements.js");
const OUTLINE_SOURCE = read("slides/modules/20_outline_shared.js");
const FIND_SOURCE = read("slides/modules/22_find_replace.js");

function t(key, fallback, params) {
  const value = Object.prototype.hasOwnProperty.call(CATALOG, key) ? CATALOG[key] : key;
  if (!params) return value;
  return value.replace(/\{(\w+)\}/g, (full, name) =>
    Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : full);
}

function boot(text) {
  const document = createDocument();
  const storage = new Map();
  const timers = [];
  const sandbox = {
    document: document,
    console: { log() {}, warn() {}, error() {}, debug() {} },
    localStorage: {
      getItem(key) { return storage.has(String(key)) ? storage.get(String(key)) : null; },
      setItem(key, value) { storage.set(String(key), String(value)); },
      removeItem(key) { storage.delete(String(key)); },
      clear() { storage.clear(); },
    },
    setTimeout(fn) { timers.push(fn); return timers.length; },
    clearTimeout() {},
    getSlidesPresentationId() { return "deck-3781"; },
    htmx: { ajax() {}, process() {} },
  };
  sandbox.window = sandbox;
  sandbox.__gbI18nShared = { t: t };
  sandbox.i18n = { translatePage() {}, translateElement() {} };
  vm.createContext(sandbox);
  vm.runInContext(I18N_SOURCE, sandbox, { filename: "js/i18n-elements.js" });
  vm.runInContext(OUTLINE_SOURCE, sandbox, { filename: "slides/modules/20_outline_shared.js" });
  vm.runInContext(FIND_SOURCE, sandbox, { filename: "slides/modules/22_find_replace.js" });

  const app = document.createElement("div");
  app.setAttribute("id", "slides-app");
  document.body.appendChild(app);

  const host = document.createElement("div");
  host.setAttribute("id", "sidebar-thumbs");
  const thumb = document.createElement("div");
  thumb.className = "sl-thumb";
  thumb.setAttribute("data-index", "0");
  const element = document.createElement("div");
  element.className = "sl-element";
  element.setAttribute("data-type", "text");
  element.setAttribute("data-id", "x0");
  const paragraph = document.createElement("p");
  paragraph.textContent = text;
  element.appendChild(paragraph);
  thumb.appendChild(element);
  host.appendChild(thumb);
  app.appendChild(host);

  const canvas = document.createElement("div");
  canvas.setAttribute("id", "slide-canvas");
  canvas.setAttribute("data-slide-id", "0");
  app.appendChild(canvas);

  return {
    document: document,
    sandbox: sandbox,
    app: app,
    thumb: thumb,
    translate() { sandbox.__gbI18nShared.translatePage(document.body); },
  };
}

function byKey(document, key) {
  const nodes = Array.prototype.slice.call(document.querySelectorAll("[data-i18n]"));
  return nodes.filter((node) => node.getAttribute("data-i18n") === key)[0] || null;
}

function sourceText(context) {
  return context.thumb.querySelector("p").textContent;
}

function openFind(context, find, replace, whole) {
  context.sandbox.GBSlidesFindReplace.open();
  // The suite MutationObserver translates each node added to the document,
  // including the freshly opened panel.
  context.translate();
  const document = context.document;
  document.getElementById("slides-fr-find").value = find;
  document.getElementById("slides-fr-replace").value = replace || "";
  document.getElementById("slides-fr-whole").checked = !!whole;
  byKey(document, "slides-outline-fr-find-btn").click();
}

function matchRows(context) {
  return context.document.querySelectorAll(".slides-fr-match");
}

function replaceOne(context, index) {
  const buttons = matchRows(context)[index].querySelectorAll("button");
  buttons[1].click();
}

test("[RUNTIME] translating a label keeps its nested checkbox", function () {
  const context = boot("EU contract");
  const document = context.document;
  const label = document.createElement("label");
  label.setAttribute("data-i18n", "test-option-label");
  label.textContent = "Match case";
  const box = document.createElement("input");
  box.type = "checkbox";
  box.setAttribute("id", "standalone-case");
  box.checked = true;
  label.appendChild(box);
  context.app.appendChild(label);

  context.translate();

  assert(document.getElementById("standalone-case") === box, "checkbox was not deleted");
  assert(box.checked === true, "checkbox state was not reset");
  assert(label.textContent === "Option traduite", "label text was not translated");
});

test("[RUNTIME] data-i18n-html does not replace a subtree holding a control", function () {
  const context = boot("EU contract");
  const document = context.document;
  const label = document.createElement("label");
  label.setAttribute("data-i18n-html", "test-option-label");
  label.innerHTML = "<b>Match case</b>";
  const box = document.createElement("input");
  box.type = "checkbox";
  box.setAttribute("id", "html-case");
  label.appendChild(box);
  context.app.appendChild(label);

  context.translate();

  const kept = document.getElementById("html-case");
  assert(kept === box, "html translation deleted the control");
  assert(label.querySelector("b") !== null, "html translation replaced the safe subtree");
});

test("[RUNTIME] the Find panel keeps both option checkboxes after translation", function () {
  const context = boot("EU contract");
  const document = context.document;
  context.sandbox.GBSlidesFindReplace.open();
  context.translate();

  const cases = document.getElementById("slides-fr-case");
  const whole = document.getElementById("slides-fr-whole");
  assert(cases !== null, "#slides-fr-case was deleted by translation");
  assert(whole !== null, "#slides-fr-whole was deleted by translation");
  cases.checked = true;
  whole.checked = true;
  assert(cases.checked === true && whole.checked === true, "checkbox state is usable");
  const casesText = byKey(document, "slides-outline-fr-case");
  assert(casesText !== null && casesText.textContent === "Diferenciar maiúsculas",
    "option label is still translatable");
  assert(casesText.closest("label") !== null, "label still wraps the option text");
});

test("[RUNTIME] Find returns a match after the panel translation pass", function () {
  const context = boot("EU contract");
  const document = context.document;
  openFind(context, "EU", "", true);
  assert(matchRows(context).length === 1, "Find must report the real match, not 0");
  assert(document.getElementById("slides-fr-case") !== null &&
    document.getElementById("slides-fr-whole") !== null, "option checkboxes survived");
});

test("[RUNTIME] Replace one writes the current value and Undo restores the text", function () {
  const context = boot("EU contract");
  openFind(context, "EU", "OLD", true);
  context.document.getElementById("slides-fr-replace").value = "NEW";
  replaceOne(context, 0);
  assert(sourceText(context) === "NEW contract", "current replacement was not written");
  context.sandbox.GBSlidesOutline.undo();
  assert(sourceText(context) === "EU contract", "Undo did not restore the exact text");
});

test("[RUNTIME] Replace all writes once and a second pass is idempotent", function () {
  const context = boot("EU contract");
  const document = context.document;
  openFind(context, "EU", "", true);
  document.getElementById("slides-fr-replace").value = "NEW";
  byKey(document, "slides-outline-fr-all").click();
  assert(sourceText(context) === "NEW contract", "Replace all did not write the match");

  byKey(document, "slides-outline-fr-all").click();
  assert(sourceText(context) === "NEW contract", "second Replace all changed the text again");
  const status = document.getElementById("slides-tools-status");
  assert(status !== null && status.textContent.length > 0, "status still reports the outcome");
});

const rule = "-".repeat(66);
console.log(rule);
console.log("TOTAL: " + (passed + failed) + " | PASS: " + passed + " | FAIL: " + failed);
console.log("MODE: RUNTIME (shipped i18n-elements.js + Slides outline/find modules)");
console.log(rule);
process.exitCode = failed > 0 ? 1 : 0;
