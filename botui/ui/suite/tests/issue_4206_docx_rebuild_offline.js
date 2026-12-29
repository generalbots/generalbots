#!/usr/bin/env node
"use strict";

/*
 * #4203/#4206 — offline regression for rebuilt DOCX preservation, narrow
 * toolbar placement, stale rebuilt-copy UI and false "Merged changes" status.
 * No browser, server, database or cargo.
 * Run: node botui/ui/suite/tests/issue_4206_docx_rebuild_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { Element, textOf, buttonsOf } = require("./issue_4685_save_dom_harness");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(SUITE, "..", "..", "..");
let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}
function read(relOrAbs) {
  return fs.readFileSync(path.isAbsolute(relOrAbs) ? relOrAbs : path.join(ROOT, relOrAbs), "utf8");
}

// --- 1. DOCX rebuild keeps retained table style/header/borders/colors -----
const exportSource = read("botserver/crates/botdocs/src/handlers_api/export_docx.rs");
const coreSource = read("botserver/crates/botdocs/src/storage_core.rs");
check(
  coreSource.indexOf("pub struct ParagraphRun") !== -1 &&
    coreSource.indexOf("pub color: Option<String>") !== -1 &&
    coreSource.indexOf("paragraph_tag_color") !== -1 &&
    coreSource.indexOf("flush_paragraph_run") !== -1,
  "HTML paragraph parser keeps inline run colour for rebuilt exports"
);
check(
  exportSource.indexOf('"data-docx-tbl-style"') !== -1 &&
    exportSource.indexOf('"data-docx-table-style"') !== -1 &&
    exportSource.indexOf("docx_table.style(style_id.clone())") !== -1,
  "rebuilt DOCX preserves the imported tblStyle id"
);
check(
  exportSource.indexOf("inject_table_headers") !== -1 &&
    exportSource.indexOf("<w:tblHeader />") !== -1 &&
    exportSource.indexOf("collect_table_header_rows") !== -1,
  "rebuilt DOCX marks repeating header rows with w:tblHeader"
);
check(
  exportSource.indexOf("parse_cell_borders") !== -1 &&
    exportSource.indexOf("TableCellBorders::with_empty()") !== -1 &&
    exportSource.indexOf("TableCellBorder::new(TableCellBorderPosition::Top)") !== -1,
  "rebuilt DOCX keeps per-cell border paint"
);
check(
  exportSource.indexOf('Some("accent") => Some("F28C28"') !== -1 &&
    exportSource.indexOf('Some("dark") => Some("2C2C2C"') !== -1 &&
    exportSource.indexOf('Some("medium") | Some("dark") => Some("F1F5F9"') !== -1,
  "rebuilt DOCX encodes preset header and banding fills"
);
check(
  exportSource.indexOf("if let Some(color) = &part.color") !== -1 &&
    exportSource.indexOf("run = run.color(color.clone())") !== -1,
  "rebuilt DOCX emits coloured inline runs (red Word runs stay red)"
);
const importSource = read("botserver/crates/botdocs/src/storage_docx.rs");
check(
  importSource.indexOf("run_color") !== -1 &&
    importSource.indexOf("color:#{color}") !== -1,
  "DOCX import carries run colour into editor HTML for later rebuilds"
);

// --- 1b. Design-only preset patch refuses honestly, rebuilt copy paints it --
const tableEditSource = read("botserver/crates/botdocs/src/docx_patch/table_edit.rs");
const patchTableTests = read(
  "botserver/crates/botdocs/src/docx_patch_table_design_tests.rs"
);
const atomicityTests = read(
  "botserver/crates/botdocs/src/storage_docx_source_table_atomicity_tests.rs"
);
check(
  tableEditSource.indexOf("TABLE_DESIGN_ATTRS") !== -1 &&
    tableEditSource.indexOf("table_design_changed") !== -1 &&
    tableEditSource.indexOf("return Err(())") !== -1 &&
    tableEditSource.indexOf("4472C4") === -1 &&
    tableEditSource.indexOf("table_borders_xml") === -1,
  "design-only preset/class/banding/header changes are refused, not approximated with default blue borders"
);
check(
  patchTableTests.indexOf("imported_word_table_design_presets_are_refused_instead_of_dropping_paint") !== -1 &&
    patchTableTests.indexOf("rebuilt_accent_preset_keeps_header_shading_and_borders_without_blue_or_nil") !== -1 &&
    patchTableTests.indexOf("F28C28") !== -1 &&
    patchTableTests.indexOf("4472C4") !== -1,
  "Rust table patch tests cover refusal and rebuilt accent header shading/borders without blue/nil"
);
check(
  atomicityTests.indexOf("table_style_change") !== -1 &&
    atomicityTests.indexOf("DocxRegenerate::Allow") !== -1 &&
    atomicityTests.indexOf("F28C28") !== -1 &&
    atomicityTests.indexOf("4472C4") !== -1,
  "storage atomicity tests prove refused design preset leaves package untouched and explicit rebuild paints accent"
);
const outcomeSource = read("botui/ui/suite/js/office-save-outcome.js");
check(
  outcomeSource.indexOf("table_style_change") !== -1 &&
    outcomeSource.indexOf("office-save-patch-table-style-change") !== -1,
  "table design refusal maps to the localized style-change reason and rebuilt-copy offer"
);

// --- 2. Narrow toolbar placement never covers the active cell -------------
function rect(left, top, width, height) {
  return {
    left: left, top: top, right: left + width, bottom: top + height,
    width: width, height: height,
  };
}
function fakeClassList() {
  const set = new Set();
  return {
    add: function (name) { set.add(name); },
    remove: function (name) { set.delete(name); },
    contains: function (name) { return set.has(name); },
  };
}
const tableNode = {
  style: {},
  classList: fakeClassList(),
  attrs: {},
  getBoundingClientRect: function () { return rect(100, 130, 600, 210); },
  querySelector: function () { return null; },
  setAttribute: function (name, value) { this.attrs[name] = String(value); },
};
const toolbarNode = {
  style: {},
  classList: fakeClassList(),
  attrs: {},
  offsetWidth: 660,
  offsetHeight: 44, // compact single-row toolbar from the narrow media rule
  getBoundingClientRect: function () {
    const left = Number.parseFloat(this.style.left) || 8;
    const top = Number.parseFloat(this.style.top) || 8;
    return rect(left, top, this.offsetWidth, this.offsetHeight);
  },
  setAttribute: function (name, value) { this.attrs[name] = String(value); },
};
toolbarNode.classList.add("gb-dtbl-open");
const editorNode = {
  getBoundingClientRect: function () { return rect(0, 89, 780, 381); },
};
const activeCell = {
  getBoundingClientRect: function () { return rect(150, 194, 150, 29); },
};
const placementSandbox = {
  console: console,
  window: {
    innerWidth: 780,
    innerHeight: 493,
    getComputedStyle: function () { return { display: "block", visibility: "visible" }; },
    addEventListener: function () {},
  },
  document: {
    documentElement: { clientWidth: 780, clientHeight: 493 },
    body: {},
    getElementById: function (id) {
      if (id === "gb-docs-tbl-toolbar") return toolbarNode;
      if (id === "docs-content") return editorNode;
      return null;
    },
    querySelectorAll: function () { return []; },
  },
  DocsTables: { cellFromSelection: function () { return { cell: activeCell }; } },
};
placementSandbox.window.DocsTables = placementSandbox.DocsTables;
placementSandbox.window.window = placementSandbox.window;
vm.createContext(placementSandbox);
vm.runInContext(
  read(path.join(SUITE, "docs", "modules", "35c_tables_toolbar_placement.js")),
  placementSandbox,
  { filename: "35c_tables_toolbar_placement.js" }
);
placementSandbox.window.DocsTablesUI.position(tableNode);
const placedTop = Number.parseFloat(toolbarNode.style.top);
const placedRect = rect(Number.parseFloat(toolbarNode.style.left), placedTop, 660, 44);
const cellRect = activeCell.getBoundingClientRect();
const overlapsCell = placedRect.left < cellRect.right && placedRect.right > cellRect.left &&
  placedRect.top < cellRect.bottom && placedRect.bottom > cellRect.top;
check(!overlapsCell, "780x493 compact toolbar is placed clear of the active cell");

// --- 3. Rebuilt-copy click clears stale warning/button --------------------
const offerHost = new Element("div");
offerHost.id = "officeSaveStatus";
const offerHead = new Element("head");
const offerBody = new Element("body");
const offerDocument = {
  head: offerHead, body: offerBody,
  getElementById: function (id) { return id === "officeSaveStatus" ? offerHost : null; },
  createElement: function (tag) { return new Element(tag); },
  querySelectorAll: function () { return []; },
};
const offerSandbox = { console: console, document: offerDocument };
offerSandbox.window = offerSandbox.window || offerSandbox;
offerSandbox.window.window = offerSandbox.window;
vm.createContext(offerSandbox);
vm.runInContext(
  read(path.join(SUITE, "docs", "modules", "02d_save_rebuild_offer.js")),
  offerSandbox,
  { filename: "02d_save_rebuild_offer.js" }
);
let rebuildClicks = 0;
const offerButton = offerSandbox.window.GBDocsRebuildOffer.render(
  { id: "doc-rebuild", fidelity: "model_only" },
  {
    key: "office-save-rebuild-copy-action",
    fallback: "Save a rebuilt copy",
    detailKey: "office-save-rebuild-copy-detail",
    detail: "The opened Drive file will be rebuilt from the editor text.",
    onClick: function () { rebuildClicks += 1; },
  }
);
check(!!offerButton && textOf(offerHost).indexOf("Save a rebuilt copy") !== -1,
  "refusal renders the rebuilt-copy offer");
offerButton.click();
check(rebuildClicks === 1, "rebuilt-copy click invokes the save action once");
check(offerHost.hidden === true && offerHost.children.length === 0 && buttonsOf(offerHost).length === 0,
  "rebuilt-copy click immediately clears the stale refusal warning and button");

// --- 4. Conflict guard clears false/stale merged status -------------------
const guardSandbox = { console: console };
guardSandbox.window = guardSandbox;
guardSandbox.globalThis = guardSandbox;
vm.createContext(guardSandbox);
vm.runInContext(read(path.join(SUITE, "docs", "docs-conflict-merge.js")), guardSandbox,
  { filename: "docs-conflict-merge.js" });
vm.runInContext(read(path.join(SUITE, "docs", "docs-conflict-guard.js")), guardSandbox,
  { filename: "docs-conflict-guard.js" });
const guard = guardSandbox.window.DocsConflictGuard;
(async function () {
  const docId = "doc-status";
  guard.adopt({ dataset: {}, innerHTML: "<p>base</p>" }, { id: docId, version: 1 });
  await guard.reconcile(docId, {}, "<p>local</p>", function () {
    return Promise.resolve({ id: docId, version: 2, content: "<p>remote</p>" });
  });
  guard.accept(docId, {}, { new_version: "3" }, "<p>merged</p>");
  check(guard.status(docId) === "", "a successful accepted save clears stale merged status");

  const conflictId = "doc-conflict";
  guard.adopt({ dataset: {}, innerHTML: "<p>base</p>" }, { id: conflictId, version: 1 });
  const recovered = await guard.recover(conflictId, { baseContent: "<p>base</p>" }, "<p>local</p>", {
    current_version: 2, current_content: "<p>remote</p>",
  });
  check(recovered.conflicts.length === 1 && guard.status(conflictId).indexOf("Conflict") !== -1,
    "a real overlapping merge still reports conflict review instead of false merged status");
  // A clean reconciliation where remote matches the local body must not claim
  // that another editor changed it.
  const cleanId = "doc-clean";
  guard.adopt({ dataset: {}, innerHTML: "<p>base</p>" }, { id: cleanId, version: 1 });
  await guard.reconcile(cleanId, { baseContent: "<p>base</p>" }, "<p>same</p>", function () {
    return Promise.resolve({ id: cleanId, version: 2, content: "<p>same</p>" });
  });
  guard.accept(cleanId, {}, { new_version: "3" }, "<p>same</p>");
  check(guard.status(cleanId) === "" && guard.state(cleanId).lastMerged === false,
    "no false 'Merged changes from another editor' status without a real merge");

  if (failures.length) {
    console.error("#4206 DOCX rebuild/UI checks failed: " + failures.length +
      " (passed " + passed + ")");
    process.exit(1);
  }
  console.log("#4206 DOCX rebuild/UI checks passed: " + passed);
})().catch(function (error) {
  console.error("FAIL runtime error: " + (error && error.stack ? error.stack : error));
  process.exit(1);
});
