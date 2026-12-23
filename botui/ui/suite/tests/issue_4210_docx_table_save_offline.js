#!/usr/bin/env node
"use strict";

/*
 * #4210 — offline regression for the Docs table-save refusal UI.
 *
 * When a table style or structure edit cannot be patched, the save notice must
 * name the exact unsupported change (never the raw machine code), keep the
 * warning state, and offer the clearly described rebuilt-copy action
 * (`allow_regenerate`, only after the user clicks it). All ten locale catalogs
 * must carry the strings. No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_4210_docx_table_save_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(SUITE, "..", "..", "..");
const OUTCOME = path.join(SUITE, "js", "office-save-outcome.js");
const NOTICE = path.join(SUITE, "js", "office-save-notice.js");
const DOCS_SAVE = path.join(SUITE, "docs", "modules", "02_save.js");
const DOCS_CONFLICT = path.join(SUITE, "docs", "modules", "02a_save_conflict.js");
const DOCS_OFFER = path.join(SUITE, "docs", "modules", "02d_save_rebuild_offer.js");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

let passed = 0;
const failures = [];

function check(condition, label) {
  if (condition) {
    passed += 1;
    return;
  }
  failures.push(label);
  console.error("FAIL " + label);
}

function read(abs) {
  return fs.readFileSync(abs, "utf8");
}

// --- static contracts -----------------------------------------------------
const outcomeSource = read(OUTCOME);
const noticeSource = read(NOTICE);
const saveSource = read(DOCS_SAVE);
const conflictSource = read(DOCS_CONFLICT);
const offerSource = read(DOCS_OFFER);

check(
  outcomeSource.indexOf("table_style_change") !== -1 &&
    outcomeSource.indexOf("table_structure_change") !== -1,
  "office-save-outcome maps both table refusal codes",
);
check(
  outcomeSource.indexOf("office-save-patch-table-style-change") !== -1 &&
    outcomeSource.indexOf("office-save-patch-table-structure-change") !== -1,
  "table refusal codes map to catalog keys",
);
check(
  saveSource.indexOf("allow_regenerate") !== -1 &&
    saveSource.indexOf("entry.allowRegenerate === true") !== -1 &&
    saveSource.indexOf("function docsSaveRebuildAction") !== -1 &&
    conflictSource.indexOf("allow_regenerate") !== -1 &&
    conflictSource.indexOf("entry.allowRegenerate === true") !== -1,
  "Docs sends allow_regenerate only after the explicit rebuilt-copy action",
);
check(
  saveSource.indexOf("saved.fidelity_reason") !== -1 &&
    saveSource.indexOf("doc_save_fidelity_refused") !== -1 &&
    saveSource.indexOf("docx_patch_refused") !== -1 &&
    saveSource.indexOf("office-save-rebuild-copy-action") !== -1 &&
    saveSource.indexOf("office-save-rebuild-copy-detail") !== -1 &&
    saveSource.indexOf("GBDocsRebuildOffer.render") !== -1 &&
    offerSource.indexOf("office-save-rebuild-copy") === -1 &&
    offerSource.indexOf("docsSaveReceiptHost") !== -1,
  "the rebuilt-copy offer covers fidelity and package patch refusals and names the copy",
);
check(
  read(path.join(SUITE, "docs", "docs.html")).indexOf("02d_save_rebuild_offer.js") !== -1,
  "docs.html loads the rebuilt-copy offer module",
);

LOCALES.forEach(function (locale) {
  const catalog = read(path.join(ROOT, "botlib", "locales", locale, "office-save.ftl"));
  [
    "office-save-patch-table-style-change = ",
    "office-save-patch-table-structure-change = ",
    "office-save-rebuild-copy-action = ",
    "office-save-rebuild-copy-detail = ",
  ].forEach(function (key) {
    check(catalog.indexOf(key) !== -1, locale + " catalog has " + key);
  });
});

// --- minimal DOM + notice runtime ----------------------------------------
function Element(tag) {
  this.tagName = String(tag || "div").toUpperCase();
  this.nodeType = 1;
  this.children = [];
  this.attributes = {};
  this.listeners = {};
  this.className = "";
  this.textContent = "";
  this.hidden = false;
  this.id = "";
  this.isConnected = true;
}
Element.prototype.setAttribute = function (name, value) {
  this.attributes[name] = String(value);
  if (name === "id") this.id = String(value);
};
Element.prototype.getAttribute = function (name) {
  return Object.prototype.hasOwnProperty.call(this.attributes, name)
    ? this.attributes[name]
    : null;
};
Element.prototype.removeAttribute = function (name) {
  delete this.attributes[name];
};
Element.prototype.appendChild = function (child) {
  child.parentNode = this;
  this.children.push(child);
  return child;
};
Element.prototype.removeChild = function (child) {
  const index = this.children.indexOf(child);
  if (index >= 0) this.children.splice(index, 1);
  return child;
};
Object.defineProperty(Element.prototype, "firstChild", {
  get: function () { return this.children[0] || null; },
});
Element.prototype.addEventListener = function (type, handler) {
  this.listeners[type] = this.listeners[type] || [];
  this.listeners[type].push(handler);
};
Element.prototype.click = function () {
  (this.listeners.click || []).forEach(function (handler) { handler(); });
};
Element.prototype.querySelector = function () { return null; };

function textOf(node) {
  if (!node) return "";
  let text = node.textContent || "";
  (node.children || []).forEach(function (child) { text += "\n" + textOf(child); });
  return text;
}

const host = new Element("div");
host.id = "officeSaveStatus";
host.hidden = true;
const head = new Element("head");
const body = new Element("body");
const document = {
  head: head,
  body: body,
  getElementById: function (id) {
    return id === host.id ? host : null;
  },
  querySelectorAll: function () { return []; },
  createElement: function (tag) { return new Element(tag); },
};
const sandbox = { window: { gbT: null }, document: document, console: console };
sandbox.window.window = sandbox.window;
vm.createContext(sandbox);
vm.runInContext(read(OUTCOME), sandbox, { filename: "office-save-outcome.js" });
vm.runInContext(read(NOTICE), sandbox, { filename: "office-save-notice.js" });
vm.runInContext(read(DOCS_OFFER), sandbox, { filename: "02d_save_rebuild_offer.js" });
const outcome = sandbox.window.GBOfficeOutcome;
const notice = sandbox.window.GBOfficeSaveNotice;
const offer = sandbox.window.GBDocsRebuildOffer;

function refusal(warning, reason) {
  return {
    id: "doc-4210",
    success: true,
    target: { bucket: "u.gbai", path: "docs/u/doc-4210.json", in_place: false },
    fidelity: "model_only",
    fidelity_reason: reason || "doc_save_fidelity_refused",
    untouched_source: { bucket: "u.gbai", path: "report.docx", in_place: false },
    docx_patch: { preserved: 0, re_emitted: 0, warnings: [warning] },
    message: "Saved to docs/u/doc-4210.json (the opened file report.docx was left untouched)",
  };
}

let clicks = 0;
const styleResponse = refusal({ code: "table_style_change", table: 0 });
const styleState = outcome.normalize(styleResponse, { app: "docs" });
check(styleState.ok === true, "a refused Drive write-back still saved the Docs model");
check(outcome.isDegraded(styleState) === true, "a table refusal is a degraded save");
notice.show(styleResponse, { app: "docs" });
offer.render(styleResponse, {
  key: "office-save-rebuild-copy-action",
  fallback: "Save a rebuilt copy",
  detailKey: "office-save-rebuild-copy-detail",
  detail: "The opened Drive file will be rebuilt from the editor text; unsupported table formatting will not be preserved.",
  onClick: function () { clicks += 1; },
});
const styleText = textOf(host);
check(!host.hidden, "the refusal notice is visible");
check(host.className.indexOf("is-warn") !== -1, "the refusal notice is a warning, not success");
check(styleText.indexOf("Saved with a warning") !== -1, "the title is not a false clean save");
check(styleText.indexOf("Table 0 changed its style or formatting") !== -1, "exact table style change shown");
check(styleText.indexOf("table_style_change") === -1, "raw machine code is not shown");
check(styleText.indexOf("left untouched: report.docx") !== -1, "the untouched Drive file is named");
check(styleText.indexOf("Save a rebuilt copy") !== -1, "the rebuilt-copy action is offered");
check(
  styleText.indexOf("unsupported table formatting will not be preserved") !== -1,
  "the rebuilt-copy action describes what is lost",
);
check(clicks === 0, "the rebuild is not triggered before the user clicks");
const button = host.children
  .reduce(function (all, child) { return all.concat(child.children || []); }, [])
  .find(function (node) { return node.className === "gb-office-save-action"; });
check(!!button, "the action button is rendered in the notice body");
if (button) {
  button.click();
  check(clicks === 1, "clicking the action invokes the callback");
}

const structureResponse = refusal({ code: "table_structure_change", table: 1 });
notice.show(structureResponse, { app: "docs" });
const structureText = textOf(host);
check(
  structureText.indexOf("Table 1 changed its rows, columns, spans or cells") !== -1,
  "exact table structure change shown",
);
check(structureText.indexOf("table_structure_change") === -1, "raw structure code is not shown");
check(
  structureText.indexOf("Save a rebuilt copy") === -1,
  "a response without an action renders no stale button",
);

// --- rebuilt-copy action runtime (both refusal reasons) ------------------
const saveSandbox = {
  window: { addEventListener: function () {} },
  document: {
    hidden: false,
    addEventListener: function () {},
    getElementById: function () { return null; }
  },
  console: console,
  setTimeout: setTimeout,
  clearTimeout: clearTimeout,
  Blob: Blob,
  Map: Map,
  Promise: Promise,
  fetch: function () { return Promise.reject(new Error("unexpected fetch")); }
};
saveSandbox.window.window = saveSandbox.window;
vm.createContext(saveSandbox);
vm.runInContext(read(DOCS_SAVE), saveSandbox, { filename: "02_save.js" });
const rebuildAction = saveSandbox.docsSaveRebuildAction;
check(typeof rebuildAction === "function", "Docs save module exposes docsSaveRebuildAction");
let rebuiltSchedules = 0;
saveSandbox.scheduleSave = function () { rebuiltSchedules += 1; };
const rebuildEntry = { title: "Report" };
["doc_save_fidelity_refused", "docx_patch_refused"].forEach(function (reason) {
  const response = refusal({ code: "table_structure_change", table: 0 }, reason);
  const action = rebuildAction(response, "doc-4210", "<p>x</p>", rebuildEntry);
  check(!!action, reason + " offers a rebuilt-copy action");
  check(!!action && action.key === "office-save-rebuild-copy-action", reason + " action has the rebuilt-copy key");
  if (action) {
    action.onClick();
    check(rebuildEntry.allowRegenerate === true, reason + " action sets allowRegenerate");
    check(rebuiltSchedules === (reason === "doc_save_fidelity_refused" ? 1 : 2), reason + " action reschedules the save");
  }
});
check(
  rebuildAction(refusal({ code: "table_structure_change" }, "source_unreadable"), "doc-4210", "<p>x</p>", {}) === null,
  "unrelated refusal reasons do not offer a rebuilt copy",
);
check(
  rebuildAction(refusal({ code: "table_structure_change" }, "docx_patch_refused"), "doc-4210", "<p>x</p>", null) === null,
  "a missing save entry does not offer a rebuilt copy",
);

if (failures.length) {
  console.error("#4210 offline checks failed: " + failures.length + " (passed " + passed + ")");
  process.exit(1);
}
console.log("#4210 offline checks passed: " + passed);
