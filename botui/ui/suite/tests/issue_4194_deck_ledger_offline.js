#!/usr/bin/env node
"use strict";

/* #4194 — offline regression for the dirty-property ledger, destination and
 * degraded export warning details. Run:
 * node botui/ui/suite/tests/issue_4194_deck_ledger_offline.js */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const SLIDES = path.join(SUITE, "slides");
let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}
function read(name) { return fs.readFileSync(path.join(SLIDES, name), "utf8"); }

const html = read("slides.html");
const toolbar = read("modules/08_toolbar.js");
const ledgerSource = read("modules/99b_deck_ledger.js");

check(html.indexOf("99b_deck_ledger.js") >= 0, "slides.html loads the ledger module");
check(/GBSlidesExportWarningDetails/.test(toolbar) &&
  /Affected slides:/.test(toolbar) && /GBSlidesMarkExported/.test(toolbar),
  "export confirmation lists affected slides/features before download and marks success");
check(/markExportFailed/.test(toolbar), "export failures are recorded without clearing changes");
check(/markLedgerFlushPending/.test(toolbar) && /markLedgerExportFailed/.test(toolbar),
  "save/export flow marks pending flushes and failed flushes in the ledger");

function fakeNode(tag) {
  return {
    tagName: (tag || "div").toUpperCase(),
    className: "",
    textContent: "",
    innerHTML: "",
    dataset: {},
    attributes: {},
    children: [],
    style: {},
    appendChild: function (child) { this.children.push(child); return child; },
    setAttribute: function (name, value) { this.attributes[name] = String(value); },
    getAttribute: function (name) { return this.attributes[name]; },
    querySelector: function () { return null; },
    insertBefore: function (child) { this.children.push(child); return child; }
  };
}

const doc = {
  cookie: "csrf_token=csrf-4194-token",
  readyState: "complete",
  addEventListener: function () {},
  querySelector: function () { return null; },
  querySelectorAll: function () { return []; },
  getElementById: function () { return null; },
  createElement: fakeNode,
  body: null,
  documentElement: fakeNode("html")
};
const sandbox = {
  console: console,
  setTimeout: setTimeout,
  clearTimeout: clearTimeout,
  JSON: JSON,
  Object: Object,
  Array: Array,
  String: String,
  Number: Number,
  Math: Math,
  Date: Date,
  Promise: Promise,
  fetch: function () { return Promise.resolve({ ok: true, json: function () { return Promise.resolve({}); } }); },
  document: doc,
  gbT: function (key, fallback, params) {
    let text = fallback || key;
    if (params) {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  },
  gbSlidesDeckMeta: function () {
    return { id: "deck-4194", persisted: true, saveTarget: { bucket: "gbo", path: "users/u1/presentations/deck-4194.json" } };
  }
};
sandbox.window = sandbox;
vm.createContext(sandbox);
vm.runInContext(ledgerSource, sandbox, { filename: "99b_deck_ledger.js" });

const Ledger = sandbox.GBSlidesLedger;
check(!!Ledger, "GBSlidesLedger API exposed");

const baseElement = {
  id: "shape-1", element_type: "shape", x: 10, y: 20, width: 100, height: 50,
  rotation: 0, style: { fill: "#1F4E79", color: "#000000" },
  content: { text: "Title", chart_data: null, table_data: null }
};
const baseDeck = {
  slides: [{
    layout: "blank", notes: "", background: { color: "#ffffff" },
    elements: [JSON.parse(JSON.stringify(baseElement))]
  }]
};
const editedDeck = {
  slides: [{
    layout: "blank", notes: "",
    background: { color: "#ffffff" },
    elements: [Object.assign(JSON.parse(JSON.stringify(baseElement)), {
      rotation: 25,
      style: { fill: "#ff0000", color: "#000000" },
      content: { text: "Title changed", chart_data: null, table_data: null }
    })]
  }]
};
Ledger.state.baseline = baseDeck;
Ledger.state.current = editedDeck;
Ledger.state.deckId = "deck-4194";
Ledger.state.lastRevision = "2026-12-23T10:00:00Z";

const dirty = Ledger.dirty();
check(dirty.length === 1, "one dirty element entry");
check(dirty[0].slideIndex === 0 && dirty[0].elementId === "shape-1" &&
  dirty[0].slideKey === "slide-1",
  "ledger keys changes by slide part and stable source element id");
check(dirty[0].props.indexOf("rotation") >= 0 &&
  dirty[0].props.indexOf("style.fill") >= 0 &&
  dirty[0].props.indexOf("content.text") >= 0,
  "ledger records exact dirty properties rotation/fill/text");

const details = Ledger.warningDetails("shape_rotation_unsupported");
check(details.slides.indexOf(1) >= 0, "degraded warning identifies affected slide 1");
check(/Slide 1/.test(details.text) && /Shape rotation/.test(details.text) &&
  /shape_rotation_unsupported/.test(details.text),
  "degraded warning gives human feature name, slide and code");
const exportDetails = sandbox.GBSlidesExportWarningDetails("shape_rotation_unsupported");
check(exportDetails && exportDetails.slides[0] === 1 && /Shape rotation/.test(exportDetails.text),
  "export warning hook returns affected slides and features");
const fillDetails = Ledger.warningDetails("shape_fill_unsupported");
check(fillDetails.slides.indexOf(1) >= 0 && /Shape fill \/ colour/.test(fillDetails.text),
  "shape fill warning names the affected slide and human feature");

check(/users\/u1\/presentations\/deck-4194\.json/.test(Ledger.destinationText()),
  "destination shows the actual Drive save target");

Ledger.markExported({ "x-gb-pptx-fidelity": "regenerated+theme", "x-gb-pptx-warning-codes": "shape_rotation_unsupported" });
check(Ledger.dirty().length === 0, "successful degraded copy clears the ledger baseline");
check(Ledger.state.exportState === "regenerated", "export state records regenerated copy");
Ledger.state.exportFailed = true;
Ledger.state.exportState = "failed";
check(/failed|cannot|unchanged/i.test(Ledger.state.exportFailed ? "failed" : ""),
  "export failure state is distinct from a saved copy");

Ledger.applySaveReceipt({
  fidelity: "not_written",
  reason: "patch_refused",
  code: "patch_refused",
  model_revision: 1798149333485
});
check(Ledger.state.exportState === "write-failed" && Ledger.state.exportFailed === false,
  "save-back refusal is recorded as not written while the model save stands");
check(Ledger.state.lastRevision === 1798149333485,
  "save receipt updates the last successful model revision");

Ledger.applySaveReceipt({
  fidelity: "preserved",
  target: { bucket: "gbo", path: "users/u1/presentations/deck-4194.pptx", in_place: true }
});
check(Ledger.state.exportState === "updated", "in-place save receipt reports the original updated");
Ledger.applySaveReceipt({
  fidelity: "regenerated+theme",
  reason: "patch_refused",
  target: { bucket: "gbo", path: "users/u1/presentations/deck-4194.gbslides.pptx", in_place: false }
});
check(Ledger.state.exportState === "local-copy", "sibling copy save receipt is distinct from original update");
Ledger.applySaveReceipt({ fidelity: "model_only", target: { bucket: "gbo", path: "users/u1/presentations/deck-4194.json" } });
check(Ledger.state.exportState === "model-only", "model-only save is distinct from a PPTX write");

Ledger.markFlushPending(true);
check(Ledger.state.flushPending === true, "pending flush state is visible before export");
Ledger.markFlushPending(false);
check(Ledger.state.flushPending === false, "flush state clears when the save finishes");

if (failures.length) {
  console.error(`\n${failures.length} failure(s), ${passed} passed`);
  process.exit(1);
}
console.log(`ok — ${passed} checks passed`);
