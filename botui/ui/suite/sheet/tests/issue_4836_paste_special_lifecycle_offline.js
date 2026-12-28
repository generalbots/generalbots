#!/usr/bin/env node
"use strict";
/*
 * #4836 — Paste Special offline lifecycle checks: Ctrl+Alt+V dispatch,
 * Escape cancels the dialog without a server request, and one undo/redo step
 * restores the pasted text, style and number format together.
 * Run: node botui/ui/suite/sheet/tests/issue_4836_paste_special_lifecycle_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SHEET = path.resolve(__dirname, "..");
const ROOT = path.resolve(SHEET, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const P = require(path.join(SHEET, "js/sheet-paste-special.js"));
const payload = P.serializeRange([
  { row: 1, col: 1, value: "99", formula: null, style: { font_style: "italic" }, format: null },
], { startRow: 1, startCol: 1, endRow: 1, endCol: 1 });
const dialog = read("botui/ui/suite/sheet/js/modules-sheet-advanced/05c_paste_special.js");

// --- keyboard shortcut + accessible dialog cancel (Escape) ---
const keyboard = read("botui/ui/suite/sheet/js/constants/04a_grid_keyboard.js");
assert(keyboard.includes("SheetPasteSpecial") && keyboard.includes("e.altKey || shift"));
assert(keyboard.includes('key.toLowerCase() === "v"'));

const keyListeners = [];
const fetchCalls = [];
function fakeNode(tag) {
  return {
    tagName: String(tag || "").toUpperCase(), className: "", textContent: "", type: "",
    style: { cssText: "" }, children: [], parentNode: null, attrs: {}, listeners: {},
    setAttribute(name, value) { this.attrs[name] = value; },
    appendChild(child) {
      if (child.parentNode && child.parentNode.removeChild) child.parentNode.removeChild(child);
      child.parentNode = this;
      this.children.push(child);
      return child;
    },
    removeChild(child) {
      const index = this.children.indexOf(child);
      if (index >= 0) this.children.splice(index, 1);
      child.parentNode = null;
      return child;
    },
    addEventListener(type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); },
    removeEventListener() {},
    focus() {},
    querySelector() { return null; },
    classList: { toggle() {} },
    remove() { if (this.parentNode) this.parentNode.removeChild(this); },
  };
}
const dialogDocument = {
  body: fakeNode("body"),
  querySelector() { return null; },
  getElementById() { return null; },
  createElement(tag) { return fakeNode(tag); },
  addEventListener(type, fn) { if (type === "keydown") keyListeners.push(fn); },
  removeEventListener(type, fn) {
    if (type !== "keydown") return;
    const index = keyListeners.indexOf(fn);
    if (index >= 0) keyListeners.splice(index, 1);
  },
};
const dialogContext = {
  console, Promise, Date, Math, JSON, Array, Object, String, Number, RegExp, Error, Map,
  setTimeout, clearTimeout, document: dialogDocument, navigator: {},
  __gbClipboardPayload: payload, __gbClipboard: payload.tsv,
  GBSheetPasteSpecial: P,
  SheetCore: { colName: P.colName, currentSheetId: () => "sheet-4836", wsIndex: () => 0 },
  SheetAdvanced: { getSelection: () => ({ startRow: 1, startCol: 1, endRow: 1, endCol: 1 }) },
  SheetVirtualGrid: { cells: new Map(), totalRows: 100, totalCols: 26 },
  SheetDefaults: { WORKSHEET_INDEX: 0 },
  fetch: function () { fetchCalls.push(arguments); return Promise.reject(new Error("no network")); },
};
dialogContext.window = dialogContext;
dialogContext.globalThis = dialogContext;
vm.createContext(dialogContext);
vm.runInContext(read("botui/ui/suite/sheet/js/sheet-paste-host.js"), dialogContext,
  { filename: "sheet-paste-host.js" });
vm.runInContext(read("botui/ui/suite/sheet/js/sheet-paste-apply.js"), dialogContext,
  { filename: "sheet-paste-apply.js" });
vm.runInContext(dialog, dialogContext, { filename: "05c_paste_special.js" });
const opened = dialogContext.SheetPasteSpecial.open();
assert(opened && typeof opened.setStatus === "function");
assert(keyListeners.length >= 1, "Escape listener registered while the dialog is open");
let prevented = false;
keyListeners.slice().forEach((fn) => fn({
  key: "Escape", preventDefault() { prevented = true; }, stopPropagation() {},
}));
assert(prevented, "Escape is handled by the Paste Special dialog");
assert.strictEqual(dialogDocument.body.children.length, 0, "Escape closes the dialog");
assert.strictEqual(fetchCalls.length, 0, "cancelling sends no server request");

// --- style-aware Paste Special undo/redo restores text + format in one step ---
const undoCalls = { updates: [], formats: [] };
const undoGrid = {
  cells: new Map([["1,1", { value: "99", style: { font_style: "italic" } }]]),
  lastRenderedRange: null,
  requestRange() { undoCalls.repaint = (undoCalls.repaint || 0) + 1; },
};
const undoApi = {
  updateCell(ref, value) { undoCalls.updates.push([ref, value]); return Promise.resolve({ ok: true }); },
  format(body) { undoCalls.formats.push(body); return Promise.resolve({ ok: true }); },
};
const undoContext = {
  console, Promise, Date, Math, JSON, Array, Object, String, Number, RegExp, Error, Map,
  isNaN, parseInt,
  document: { getElementById: () => null },
  SheetCore: { colName: P.colName },
  SheetAPI: undoApi,
  SheetDefaults: { SheetAPI: undoApi, currentSheetId: () => "sheet-4836", WORKSHEET_INDEX: 0 },
  SheetVirtualGrid: undoGrid,
  SheetFormatUndo: {
    apply(target, previous) { undoCalls.formats.push({ target, previous }); return Promise.resolve([]); },
  },
};
undoContext.window = undoContext;
undoContext.globalThis = undoContext;
vm.createContext(undoContext);
vm.runInContext(read("botui/ui/suite/sheet/js/modules-sheet-advanced/04d_undo_paste.js"), undoContext,
  { filename: "04d_undo_paste.js" });
vm.runInContext(read("botui/ui/suite/sheet/js/modules-sheet-advanced/04_undo.js"), undoContext,
  { filename: "04_undo.js" });
const undoBefore = undoContext.SheetPasteUndo.snapshot(["1,1"]);
undoGrid.cells.set("1,1", {
  value: "10", formula: "=A2*2", style: { font_weight: "bold" }, format: "0.00",
});
const undoAfter = undoContext.SheetPasteUndo.snapshot(["1,1"]);
undoContext.SheetUndo.recordPaste("Paste Special", undoBefore, undoAfter);
assert.strictEqual(undoContext.SheetUndo.canUndo(), true);
assert.strictEqual(undoContext.SheetUndo.undo(), true);
let restored = undoGrid.cells.get("1,1");
assert.strictEqual(restored.value, "99");
assert.strictEqual(restored.formula, undefined);
assert.strictEqual(JSON.stringify(restored.style), JSON.stringify({ font_style: "italic" }));
assert.strictEqual(restored.format, undefined);
assert.deepStrictEqual(undoCalls.updates[undoCalls.updates.length - 1], ["B2", "99"]);
assert(undoCalls.formats.length >= 1, "format undo is issued with the text restore");
assert.strictEqual(undoContext.SheetUndo.canRedo(), true);
assert.strictEqual(undoContext.SheetUndo.redo(), true);
restored = undoGrid.cells.get("1,1");
assert.strictEqual(restored.formula, "=A2*2");
assert.strictEqual(JSON.stringify(restored.style), JSON.stringify({ font_weight: "bold" }));
assert.strictEqual(restored.format, "0.00");
assert.deepStrictEqual(undoCalls.updates[undoCalls.updates.length - 1], ["B2", "=A2*2"]);

// --- HTML paste posts the shared plan and records mixed undo only on success ---
const sourcePayload = P.serializeRange([
  { row: 0, col: 1, value: "10", formula: "=A1*2", style: { font_weight: "bold" }, format: null },
], { startRow: 0, startCol: 1, endRow: 0, endCol: 1 });
const pasteCalls = [];
let undoRecord = null;
const applyGrid = {
  cells: new Map([["1,1", { value: "99", style: { font_style: "italic" } }]]),
  totalRows: 100, totalCols: 26, lastRenderedRange: null,
  invalidateAllCells() { this.cells.clear(); },
  requestRange() {}, render() {},
};
const applyApi = {
  getRange(startRow, startCol, endRow, endCol) {
    assert.deepStrictEqual([startRow, startCol, endRow, endCol], [1, 1, 1, 1]);
    return Promise.resolve({
      cells: { "1,1": { value: "10", formula: null, style: { font_style: "italic" }, format: null } },
    });
  },
};
const applyContext = {
  console, Promise, Date, Math, JSON, Array, Object, String, Number, RegExp, Error, Map,
  setTimeout, clearTimeout, document: { querySelector: () => null },
  navigator: {},
  __gbClipboardPayload: sourcePayload,
  GBSheetPasteSpecial: P,
  SheetCore: {
    getGrid: () => applyGrid, api: () => applyApi,
    colName: P.colName, currentSheetId: () => "sheet-4836", wsIndex: () => 0,
  },
  SheetAdvanced: { getSelection: () => ({ startRow: 1, startCol: 1, endRow: 1, endCol: 1 }) },
  SheetDefaults: { WORKSHEET_INDEX: 0 },
  SheetPasteUndo: {
    snapshot(keys) {
      const out = {};
      keys.forEach((key) => {
        const cell = applyGrid.cells.get(key);
        out[key] = cell ? {
          value: cell.value != null ? String(cell.value) : "",
          formula: cell.formula || "",
          style: cell.style ? Object.assign({}, cell.style) : null,
          format: cell.format != null ? String(cell.format) : "",
        } : null;
      });
      return out;
    },
  },
  SheetUndo: { recordPaste(label, before, after) { undoRecord = { label, before, after }; } },
  fetch(url, options) {
    pasteCalls.push({ url, body: JSON.parse(options.body) });
    return Promise.resolve({
      ok: true,
      json: () => Promise.resolve({ success: true, message: "Pasted 1 cells", seq: 7 }),
    });
  },
};
applyContext.window = applyContext;
applyContext.globalThis = applyContext;
vm.createContext(applyContext);
for (const rel of [
  "botui/ui/suite/sheet/js/sheet-paste-host.js",
  "botui/ui/suite/sheet/js/sheet-paste-apply.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/05c_paste_special.js",
]) {
  vm.runInContext(read(rel), applyContext, { filename: path.basename(rel) });
}
(async function () {
  const result = await applyContext.SheetPasteSpecial.applyMode(
    "values", { startRow: 1, startCol: 1, endRow: 1, endCol: 1 }
  );
  assert.strictEqual(result.count, 1);
  assert.strictEqual(pasteCalls.length, 1);
  assert.strictEqual(pasteCalls[0].url, "/api/sheet/paste");
  assert.strictEqual(pasteCalls[0].body.mode, "values");
  assert(pasteCalls[0].body.html.includes(">10</td>"));
  assert(!pasteCalls[0].body.html.includes("data-formula"));
  assert(undoRecord, "successful paste records one undo step");
  assert.strictEqual(undoRecord.label, "Paste Special");
  assert.strictEqual(undoRecord.before["1,1"].value, "99");
  assert.strictEqual(undoRecord.after["1,1"].value, "10");
  assert.strictEqual(JSON.stringify(undoRecord.after["1,1"].style), JSON.stringify({ font_style: "italic" }));
  console.log("#4836 paste-special lifecycle checks passed");
})().catch(function (error) {
  console.error(error);
  process.exit(1);
});
