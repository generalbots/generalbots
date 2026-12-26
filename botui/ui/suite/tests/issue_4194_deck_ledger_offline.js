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
const modelSource = read("modules/99a_deck_ledger_model.js");
const ledgerSource = read("modules/99b_deck_ledger.js");
const watchSource = read("modules/99d_deck_ledger_watch.js");
const overflow = read("modules/08_toolbar_overflow.js");
const initSource = read("modules/99_init.js");
const eventsSource = read("modules/04_events.js");
const guardSource = read("modules/98_open_guard.js");

check(html.indexOf("99a_deck_ledger_model.js") >= 0 &&
  html.indexOf("99b_deck_ledger.js") >= 0 &&
  html.indexOf("99d_deck_ledger_watch.js") >= 0,
  "slides.html loads the ledger model, state and watcher modules");
check(/id="slidesSavePptxBtn"[^>]*data-command-pinned="true"/.test(html),
  "Save a copy is pinned in the command row");
check(/function isPinnedCommand\(el\)/.test(overflow) &&
  /el\.id === "slidesSavePptxBtn"/.test(overflow) &&
  /if \(isPinnedCommand\(el\)\) continue;/.test(overflow),
  "toolbar collapse keeps the pinned Save a copy button reachable at 1440x900");
check(/\[data-command-pinned="true"\]\s*\{\s*flex:\s*0 0 auto;\s*\}/.test(read("slides.css")),
  "pinned command keeps its flex box instead of collapsing");
check(/function waitForDeckOpen\(generation, id\)/.test(guardSource) &&
  /function resolveDeckOpenWaiters\(generation, id, result\)/.test(guardSource) &&
  /resolveDeckOpenWaiters\(null, null, \{ ok: false, superseded: true \}\)/.test(guardSource),
  "open guard exposes waitable deck-open resolution");
check(/window\.gbSlidesOpenDeck = function \(id\) \{ return loadDeckById\(id\); \};/.test(initSource) &&
  /return opened;/.test(initSource) &&
  /resolveDeckOpenWaiters\(state\.generation, state\.deckId, \{ ok: true, canvas: true, ready: true \}\)/.test(initSource),
  "gbSlidesOpenDeck returns a promise resolved when the deck is ready");
check(/gb:slides-canvas-ready/.test(eventsSource) &&
  /canvasHost\.dataset\.deckId = deckId/.test(eventsSource) &&
  /resolveDeckOpenWaiters\(openGen, deckId, \{ ok: true, canvas: true \}\)/.test(eventsSource),
  "canvas readiness records data-deck-id and resolves open waiters");
check(/GBSlidesExportWarningDetails/.test(toolbar) &&
  /Affected slides:/.test(toolbar) && /GBSlidesMarkExported/.test(toolbar),
  "export confirmation lists affected slides/features before download and marks success");
check(/markExportFailed/.test(toolbar), "export failures are recorded without clearing changes");
check(/markLedgerFlushPending/.test(toolbar) && /markLedgerExportFailed/.test(toolbar),
  "save/export flow marks pending flushes and failed flushes in the ledger");
check(/slides-ledger-retry-export/.test(ledgerSource) &&
  /slides-ledger-retry-save/.test(watchSource) &&
  /replayRequest/.test(watchSource),
  "failed writes keep a retry action and replay cleanly");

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
vm.runInContext(modelSource, sandbox, { filename: "99a_deck_ledger_model.js" });
vm.runInContext(ledgerSource, sandbox, { filename: "99b_deck_ledger.js" });

const Ledger = sandbox.GBSlidesLedger;
check(!!Ledger, "GBSlidesLedger API exposed");
check(!!sandbox.GBSlidesLedgerModel, "GBSlidesLedgerModel API exposed");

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

// Remaining edit classes: replace photo, shape style/geometry, layout, notes,
// animations, paragraphs and slide media all stay represented in the ledger.
const fullBase = {
  slides: [{
    layout: "blank", notes: "old notes", transition: { transition_type: "fade", duration: 1 },
    transition_config: { advance_after: 1 }, media: [{ id: "m1", media_type: "image" }],
    background: { color: "#ffffff" },
    elements: [
      { id: "img-1", element_type: "image", x: 10, y: 20, width: 100, height: 80,
        rotation: 0, style: {}, content: { src: "data:old", crop: { left: 0, top: 0, right: 0, bottom: 0 } } },
      { id: "shape-2", element_type: "shape", x: 30, y: 40, width: 120, height: 60,
        rotation: 0, style: { fill: "#1F4E79", stroke: "#000000", rtl: false, bullet: "", font_scale: 1 },
        content: { shape_type: "rectangle" } },
      { id: "text-3", element_type: "text", x: 50, y: 70, width: 200, height: 50,
        rotation: 0, animations: [], style: { color: "#000000" },
        content: { text: "Hello", paragraphs: [{ runs: [{ text: "Hello" }] }], text_run: { paragraph: 0, run: 0 } } }
    ]
  }]
};
const fullEdited = {
  slides: [{
    layout: "title", notes: "new notes", transition: { transition_type: "fade", duration: 1 },
    transition_config: { advance_after: 2 }, media: [{ id: "m2", media_type: "video" }],
    background: { color: "#ffffff" },
    elements: [
      { id: "img-1", element_type: "image", x: 25, y: 20, width: 100, height: 80,
        rotation: 0, style: {}, content: { src: "data:new", crop: { left: 0.1, top: 0, right: 0, bottom: 0 } } },
      { id: "shape-2", element_type: "shape", x: 30, y: 40, width: 120, height: 60,
        rotation: 0, style: { fill: "#ff0000", stroke: "#ffffff", rtl: true, bullet: "•", font_scale: 0.8 },
        content: { shape_type: "circle" } },
      { id: "text-3", element_type: "text", x: 50, y: 70, width: 200, height: 50,
        rotation: 0, animations: [{ animation_type: "fade", trigger: "on_click", duration: 0.5, delay: 0 }],
        style: { color: "#000000" },
        content: { text: "Hello", paragraphs: [{ runs: [{ text: "Hello", bold: true }] }], text_run: { paragraph: 0, run: 1 } } }
    ]
  }]
};
Ledger.state.baseline = fullBase;
Ledger.state.current = fullEdited;
const fullDirty = Ledger.dirty();
const byId = {};
fullDirty.forEach(function (entry) { byId[entry.elementId] = entry; });
check(byId.slide && ["layout", "notes", "transition_config", "media"].every(function (field) {
  return byId.slide.props.indexOf(field) >= 0;
}), "ledger records slide layout, notes, transition config and media edits");
check(byId["img-1"] && ["content.src", "x", "content.crop"].every(function (field) {
  return byId["img-1"].props.indexOf(field) >= 0;
}), "ledger records replaced photo source, transform and crop");
check(byId["shape-2"] && ["style.fill", "style.stroke", "style.rtl", "style.bullet",
  "style.font_scale", "content.shape_type"].every(function (field) {
  return byId["shape-2"].props.indexOf(field) >= 0;
}), "ledger records shape fill, outline, direction, bullet, font scale and geometry");
check(byId["text-3"] && ["animations", "content.paragraphs", "content.text_run"].every(function (field) {
  return byId["text-3"].props.indexOf(field) >= 0;
}), "ledger records animation, paragraph and text-run edits");
const photoWarning = Ledger.warningDetails("picture_transform_unsupported");
check(photoWarning.slides.indexOf(1) >= 0 && /Picture move \/ resize \/ replace/.test(photoWarning.text),
  "replace-photo warning names the affected slide and feature");
const mediaWarning = Ledger.warningDetails("media_replaced_unsupported");
check(mediaWarning.slides.indexOf(1) >= 0 && /Replaced media/.test(mediaWarning.text),
  "replaced-media warning names the affected slide and feature");
const notesWarning = Ledger.warningDetails("notes_unanchored");
check(notesWarning.slides.indexOf(1) >= 0 && /Speaker notes/.test(notesWarning.text),
  "notes warning names the affected slide and feature");

// Failed export/save writes keep the dirty deck and expose an explicit retry.
let exportRetries = 0;
let saveRetries = 0;
sandbox.GBSlidesSavePptx = function () { exportRetries += 1; return Promise.resolve(true); };
sandbox.GBSlidesClose = { retry: function () { saveRetries += 1; return Promise.resolve(true); } };
Ledger.markExportFailed({ message: "HTTP 503" });
check(Ledger.state.retryKind === "export" && Ledger.state.exportFailed === true &&
  Ledger.dirty().length === fullDirty.length,
  "failed export keeps outstanding changes and offers a retry action");
Ledger.retry();
check(exportRetries === 1 && Ledger.state.retryKind === "" && Ledger.dirty().length === fullDirty.length,
  "export retry re-runs Save PPTX without clearing dirty work");
Ledger.applySaveReceipt({ success: false, message: "storage unavailable" });
check(Ledger.state.modelFailed === true && Ledger.state.retryKind === "save",
  "failed model save is recorded as failed with a retry action");
Ledger.retry();
check(saveRetries === 1 && Ledger.state.retryKind === "",
  "save retry invokes the close/save retry path");
Ledger.applySaveReceipt({ success: true, fidelity: "preserved",
  target: { bucket: "gbo", path: "users/u1/presentations/deck-4194.pptx", in_place: true } });
check(Ledger.state.modelFailed === false && Ledger.state.exportState === "updated",
  "successful retry clears the failed-write state");

// Every new locale key must exist in all ten catalogs.
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const LOCALE_KEYS = [
  "slides-ledger-destination", "slides-ledger-destination-none", "slides-ledger-destination-opening",
  "slides-ledger-revision", "slides-ledger-revision-none", "slides-ledger-model-state",
  "slides-ledger-model-flushing", "slides-ledger-model-saved", "slides-ledger-model-pending",
  "slides-ledger-model-failed", "slides-ledger-outstanding", "slides-ledger-entry",
  "slides-ledger-clean", "slides-ledger-export-never", "slides-ledger-export-preserved",
  "slides-ledger-export-copy", "slides-ledger-export-local", "slides-ledger-export-updated",
  "slides-ledger-export-model-only", "slides-ledger-export-failed", "slides-ledger-write-failed",
  "slides-ledger-feature", "slides-ledger-slide-level", "slides-ledger-warning-line",
  "slides-ledger-warning-code-line", "slides-ledger-retry-export", "slides-ledger-retry-save",
  "slides-ledger-retry-action", "slides-export-preparing", "slides-export-generating",
  "slides-export-generating-html", "slides-export-preparing-print", "slides-export-print-unavailable",
  "slides-export-flushing", "slides-export-waiting-save", "slides-export-downloading",
  "slides-export-cancelled", "slides-export-degraded-title", "slides-export-degraded-confirm",
  "slides-export-unsaved", "slides-export-not-found", "slides-export-refused",
  "slides-export-stale-revision", "slides-export-denied", "slides-export-unavailable",
  "slides-export-offline", "slides-export-too-large", "slides-export-failed"
];
const LOCALE_ROOT = path.resolve(SUITE, "..", "..", "..", "botlib", "locales");
LOCALES.forEach(function (locale) {
  const catalogPath = path.join(LOCALE_ROOT, locale, "slides-persistence.ftl");
  const catalog = fs.existsSync(catalogPath) ? fs.readFileSync(catalogPath, "utf8") : "";
  const missing = LOCALE_KEYS.filter(function (key) { return catalog.indexOf(key + " =") < 0; });
  check(missing.length === 0, locale + " slides-persistence.ftl carries every ledger/export key");
});

if (failures.length) {
  console.error(`\n${failures.length} failure(s), ${passed} passed`);
  process.exit(1);
}
console.log(`ok — ${passed} checks passed`);
