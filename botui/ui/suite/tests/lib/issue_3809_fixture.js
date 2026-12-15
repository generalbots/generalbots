"use strict";

/*
 * Shared fixture for issue_3809_sheet_preview_no_write_offline.js.
 * Loads the shipped structured modules plus the real undo and clipboard
 * modules in a vm sandbox and exposes a fake workbook adapter whose behaviour
 * (online, refused, one-of-two, stale, hanging) is switched per case.
 */
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../../..");
const { createDocument } = require(path.join(ROOT, "botui/tests/lib/mini_dom.js"));
const MODULES = [
  "botui/ui/suite/sheet/js/modules-sheet-advanced/04_undo.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/05_clipboard.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/37a_structured_geometry.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/38_structured_core.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/38a_structured_commit.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/41a_structured_goalseek_solver.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/41_structured_goalseek.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/42_structured_scenarios.js",
];

function memoryStorage() {
  const map = new Map();
  return {
    getItem(key) { return map.has(String(key)) ? map.get(String(key)) : null; },
    setItem(key, value) { map.set(String(key), String(value)); },
    removeItem(key) { map.delete(String(key)); },
    clear() { map.clear(); },
  };
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function flush() {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function interpolate(text, params) {
  let out = String(text == null ? "" : text);
  Object.keys(params || {}).forEach(function (key) {
    out = out.split("{" + key + "}").join(String(params[key]));
  });
  return out;
}

function makeEnvironment(options) {
  const settings = options || {};
  const document = createDocument();
  const sandbox = {
    console, JSON, Date, Math, Object, Array, String, Number, Boolean, Error, RegExp,
    Promise, Map, Set, parseInt, parseFloat, isNaN, setTimeout, clearTimeout, document,
    localStorage: memoryStorage(), sessionStorage: memoryStorage(),
    gbT: (key, fallback, params) => interpolate(fallback == null ? key : fallback, params),
    sheetNotify: () => {},
    __LOADED_SHEET: { id: "sheet-1", name: "Budget 2027", worksheets: [{ name: "Q1" }] },
    __gbStructuredWriteTimeoutMs: 12,
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  sandbox.sessionStorage.setItem("sheet_active_index", "0");
  const listeners = Object.create(null);
  sandbox.addEventListener = (type, handler) => {
    (listeners[type] || (listeners[type] = [])).push(handler);
  };
  sandbox.removeEventListener = (type, handler) => {
    listeners[type] = (listeners[type] || []).filter((item) => item !== handler);
  };
  sandbox.dispatchEvent = (event) => {
    if (!event.target) event.target = sandbox;
    (listeners[event.type] || []).slice().forEach((handler) => handler.call(sandbox, event));
    return true;
  };
  sandbox.SheetAdvanced = { getSelection: () => ({ startRow: 0, startCol: 0, endRow: 0, endCol: 0 }) };
  sandbox.SheetUndo = null;
  const cells = new Map();
  const grid = { cells, lastRenderedRange: null, requestRange: () => {} };
  sandbox.SheetVirtualGrid = grid;
  vm.createContext(sandbox);
  for (const rel of MODULES) vm.runInContext(read(rel), sandbox, { filename: path.basename(rel) });

  const counters = { mutations: 0, saves: 0, refs: [], offline: false, partial: false, stale: false, hang: false };
  const originalSet = cells.set.bind(cells);
  cells.set = (key, value) => {
    counters.mutations += 1;
    return originalSet(key, value);
  };
  sandbox.SheetAPI = undefined;
  if (settings.writer !== false) {
    sandbox.SheetAPI = {
      updateCell(ref) {
        counters.saves += 1;
        counters.refs.push(String(ref));
        if (counters.hang) return new Promise(() => {});
        if (counters.stale) return Promise.resolve({ ok: false, success: false, stale: true });
        if (counters.partial && counters.saves > 1) {
          return Promise.resolve({ ok: false, success: false, error: "cell is locked" });
        }
        if (counters.offline) return Promise.resolve({ ok: false, success: false, queued: true });
        return Promise.resolve({ ok: true, success: true, seq: counters.saves, id: "sheet-1" });
      },
    };
  }
  return { sandbox, cells, counters, document, originalSet };
}

function cell(env, ref, data) {
  const pos = env.sandbox.SheetStructured.parseRef(ref);
  env.cells.set(pos.row + "," + pos.col, data);
}

function value(env, ref) {
  const pos = env.sandbox.SheetStructured.parseRef(ref);
  const data = env.cells.get(pos.row + "," + pos.col);
  return data && data.value != null ? String(data.value) : "";
}

function button(dialog, text) {
  const found = dialog.querySelectorAll("button").filter((node) => node.textContent.trim() === text);
  if (!found.length) throw new Error("button not found: " + text);
  return found[0];
}

function dialogFor(document, title) {
  const found = document.querySelectorAll(".ss-structured-dialog").filter((node) => {
    const heading = node.querySelector("h2");
    return heading && heading.textContent === title;
  });
  if (!found.length) throw new Error("dialog not found: " + title);
  return found[found.length - 1];
}

function status(dialog) {
  return dialog.querySelector(".ss-structured-status").textContent;
}

function scope(dialog) {
  return dialog.querySelector(".ss-structured-scope").textContent;
}

function solve(env, target, goal, changing) {
  cell(env, "A1", { value: "3", bold: true });
  cell(env, "B1", { formula: "=A1*2", value: "6" });
  env.counters.mutations = 0;
  env.counters.saves = 0;
  env.sandbox.SheetStructuredGoalSeek.open();
  const dialog = dialogFor(env.document, "Goal Seek");
  const inputs = dialog.querySelectorAll(".ss-structured-input");
  inputs[0].value = target;
  inputs[1].value = goal;
  inputs[2].value = changing;
  button(dialog, "Solve").click();
  return dialog;
}

function saveScenario(env, name, refs) {
  env.sandbox.SheetStructuredScenarios.open();
  const dialog = dialogFor(env.document, "Scenarios");
  const inputs = dialog.querySelectorAll(".ss-structured-input");
  inputs[0].value = name;
  // The dialog already starts from the A1 selection; add only the extra cells.
  String(refs).split(",").filter((ref) => ref.trim() && ref.trim() !== "A1").forEach((ref) => {
    inputs[2].value = ref.trim();
    button(dialog, "Add").click();
  });
  button(dialog, "Save scenario").click();
  return dialog;
}

module.exports = {
  makeEnvironment, cell, value, button, dialogFor, status, scope, solve, saveScenario,
  flush, sleep, read,
};
