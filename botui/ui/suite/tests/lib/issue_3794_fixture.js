"use strict";

/*
 * Shared fixture for issue_3794_sheet_rename_note_dialogs_offline.js.
 *
 * Loads the shipped tab renderer (#3794 rename), notes module (#3794 note),
 * GBModal and the sheet API adapter in a vm sandbox over the shared mini-DOM.
 * Exposes the gestures and recorders each scenario needs: openTab, rename,
 * noteAction, dialog/input/accept/cancel, Escape, the note context menu, and
 * deferred resolvers for the rename and note writes.
 */
const assert = require("assert").strict;
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../../..");
const { createDocument } = require(path.join(ROOT, "botui/tests/lib/mini_dom.js"));
const SRC = {
  tabs: "botui/ui/suite/sheet/js/modules-sheet-advanced/06_tabs.js",
  notes: "botui/ui/suite/sheet/js/modules-sheet-advanced/19_notes.js",
  modal: "botui/ui/suite/js/gb-modal.js",
  api: "botui/ui/suite/sheet/js/constants/05_sheet_api.js",
};

const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const tick = () => new Promise((resolve) => setTimeout(resolve, 0));
const settle = async (rounds = 6) => {
  for (let i = 0; i < rounds; i += 1) await tick();
};

function memoryStorage() {
  const map = new Map();
  return {
    getItem: (key) => (map.has(String(key)) ? map.get(String(key)) : null),
    setItem: (key, value) => map.set(String(key), String(value)),
    removeItem: (key) => map.delete(String(key)),
    clear: () => map.clear(),
  };
}

const response = (ok, status, error) => ({
  ok: ok,
  status: status,
  json: () => Promise.resolve(error ? { error: error } : { success: true }),
});

// Boot tabs + notes + modal over one workbook ("Alpha", "Beta").
function boot() {
  const document = createDocument();
  const native = { prompts: [], alerts: [], answers: [] };
  const sandbox = {
    console, JSON, Date, Math, Object, Array, String, Number, Boolean, Error, RegExp,
    Promise, Map, Set, parseInt, isNaN, setTimeout, clearTimeout, document,
    localStorage: memoryStorage(), sessionStorage: memoryStorage(),
    gbT: (key, fallback) => fallback,
    gbLogError() {},
    CustomEvent: function (type, init) { this.type = type; this.detail = init && init.detail; },
    alert: (message) => native.alerts.push(String(message)),
    prompt(message, value) {
      native.prompts.push({ message: message, value: value });
      return native.answers.length ? native.answers.shift() : null;
    },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  sandbox.addEventListener = function () {};
  sandbox.dispatchEvent = function () {};
  vm.createContext(sandbox);

  const worksheets = [
    { name: "Alpha", data: { "1,1": { value: "keep" } } },
    { name: "Beta", data: {} },
  ];
  const sheet = { id: "wb-3794", name: "QA", worksheets: worksheets };
  sandbox.__LOADED_SHEET = sheet;
  sandbox.__SHEET_INITIAL_ID = sheet.id;

  let activeIndex = 0;
  const tabBar = document.createElement("div");
  tabBar.className = "ss-tabs";
  document.body.appendChild(tabBar);

  const grid = {
    cells: new Map(),
    bodyInner: document.createElement("div"),
    lastRenderedRange: null,
    requestRange() {},
  };
  grid.bodyInner.className = "vg-body";
  document.body.appendChild(grid.bodyInner);

  const renames = [];
  let renameResolve = null;
  const api = {
    renameWorksheet(index, name, instance) {
      renames.push({ index: index, name: name, instance: instance });
      return new Promise((resolve) => { renameResolve = resolve; });
    },
    load: (id) => Promise.resolve({ id: id, name: "QA", worksheets: worksheets }),
  };

  let renders = 0;
  sandbox.SheetCore = {
    getGrid: () => grid,
    api: () => api,
    currentSheetId: () => sheet.id,
    wsIndex: () => activeIndex,
    getTabBar: () => tabBar,
    conditionalRender: () => { renders += 1; },
  };

  const noteRequests = [];
  const noteResolvers = [];
  sandbox.fetch = (url, options) => {
    noteRequests.push({ url: url, body: JSON.parse(options.body), options: options });
    return new Promise((resolve) => { noteResolvers.push(resolve); });
  };

  vm.runInContext(read(SRC.modal), sandbox, { filename: "gb-modal.js" });
  vm.runInContext(read(SRC.tabs), sandbox, { filename: "06_tabs.js" });
  vm.runInContext(read(SRC.notes), sandbox, { filename: "19_notes.js" });
  sandbox.SheetTabs.render();
  sandbox.SheetNotes.wire();

  const tabLabel = (index) => {
    const tab = tabBar.children.filter((child) =>
      String(child.className).split(/\s+/).includes("ss-tab"))[index];
    assert.ok(tab, "worksheet tab " + index + " was not rendered");
    const label = tab.children.find((child) => child.tagName === "SPAN");
    assert.ok(label, "worksheet tab " + index + " has no label");
    return label;
  };
  const openTab = (index) => {
    const label = tabLabel(index);
    label.dispatchEvent({ type: "dblclick", target: label, preventDefault() {}, stopPropagation() {} });
  };
  const dialog = (kind) => document.body.children.filter((child) =>
    child.getAttribute("data-gb-modal") === kind).slice(-1)[0] || null;
  const input = (kind = "prompt") => {
    const found = dialog(kind);
    return found ? found.querySelector("[data-gb-modal-input]") : null;
  };
  const accept = (kind = "prompt") => {
    const found = dialog(kind);
    assert.ok(found, "no " + kind + " dialog is open");
    found.querySelector("[data-gb-modal-accept]").click();
  };
  const cancelDialog = () => {
    const found = dialog("prompt");
    assert.ok(found, "no prompt dialog is open");
    found.querySelector("[data-gb-modal-cancel]").click();
  };
  const escape = () => document.dispatchEvent({
    type: "keydown", key: "Escape", target: document,
    preventDefault() {}, stopPropagation() {},
  });
  const noteButton = (row, col, label) => {
    const cell = document.createElement("div");
    cell.className = "vg-cell";
    cell.dataset.row = String(row);
    cell.dataset.col = String(col);
    grid.bodyInner.appendChild(cell);
    let prevented = false;
    grid.bodyInner.dispatchEvent({
      type: "contextmenu", target: cell, clientX: 20, clientY: 20,
      preventDefault() { prevented = true; }, stopPropagation() {},
    });
    assert.equal(prevented, true, "the context menu did not claim the gesture");
    const menu = document.body.children.filter((child) =>
      String(child.className).includes("ss-cell-menu")).slice(-1)[0];
    assert.ok(menu, "the cell context menu did not open");
    const found = menu.children.filter((child) => child.tagName === "BUTTON")
      .find((button) => button.textContent === label);
    assert.ok(found, "the cell menu has no \"" + label + "\" entry");
    return found;
  };

  return {
    sandbox, sheet, state: { worksheets: worksheets }, grid, renames, noteRequests,
    native, tabLabel, openTab, dialog, input, accept, cancelDialog, escape, noteButton,
    setActive(index) { activeIndex = index; },
    renders: () => renders,
    resolveRename(result) {
      assert.ok(renameResolve, "no rename request is pending");
      const resolve = renameResolve;
      renameResolve = null;
      resolve(result);
    },
    resolveNote(result) {
      assert.ok(noteResolvers.length, "no note request is pending");
      noteResolvers.shift()(result);
    },
  };
}

// Open rename on tab 0, optionally type a new name, accept, and let the
// handler reach its write or its rejection.
async function rename(env, value) {
  env.openTab(0);
  await settle();
  if (value !== undefined) env.input().value = value;
  env.accept();
  await settle();
}

// Open the note menu entry, optionally type, accept, and let the adapter run.
async function noteAction(env, label, value) {
  env.noteButton(0, 0, label).click();
  await settle();
  if (value !== undefined) env.input().value = value;
  env.accept();
  await settle();
}

// Load only the shipped sheet API adapter behind a controllable fetch. The
// caller switches the reply and the transport between the three outcomes.
function openRenameApi(getReply) {
  const sandbox = {
    console, JSON, Promise, String, Object, Array, Error, RegExp, parseInt, isNaN,
    document: createDocument(),
    sessionStorage: memoryStorage(),
    gbLogError() {},
    fetch: () => Promise.resolve(getReply()),
    SheetDefaults: {
      parseCellRef: () => null,
      getActiveSheetInstance: () => null,
      getSheetInstance: () => null,
      currentSheetId: () => "wb-3794",
      WORKSHEET_INDEX: 0,
      SheetAPI: null,
    },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  sandbox.addEventListener = function () {};
  vm.createContext(sandbox);
  vm.runInContext(read(SRC.api), sandbox, { filename: "05_sheet_api.js" });
  return { sandbox: sandbox, api: sandbox.SheetDefaults.SheetAPI };
}

module.exports = { boot, rename, noteAction, openRenameApi, settle, response, memoryStorage };
