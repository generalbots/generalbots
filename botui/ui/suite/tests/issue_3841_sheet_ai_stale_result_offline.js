#!/usr/bin/env node
"use strict";

/*
 * #3841 — the Sheets AI dialog must stay bound to the workbook, worksheet and
 * range it captured when it opened, in both directions:
 *   1. submit sends sheet_id + selection.range + the selected cell's formula;
 *   2. an answer that arrives after a worksheet or workbook switch is refused
 *      instead of rendering an Apply proposal against the new surface.
 *
 * This offline Node/VM regression runs the shipped request module together with
 * the shipped result handler and drives the same htmx events the suite emits.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3841_sheet_ai_stale_result_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const MODAL_PATH = "/suite/sheet/modals/ai";
const REQUEST_PATH = "/api/sheet/ai";
const REQUEST_MODULE = "botui/ui/suite/sheet/sheet-inline/01c_ai_request.js";
const RESULT_MODULE = "botui/ui/suite/sheet/sheet-inline/01_sidebar_a.js";

let passed = 0;
let failed = 0;

function check(condition, message, detail) {
  if (condition) {
    passed += 1;
    console.log("PASS " + message);
    return;
  }
  failed += 1;
  console.error("FAIL " + message + (detail ? " — " + detail : ""));
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function cell(value, formula) {
  const entry = { value: value };
  if (formula) entry.formula = formula;
  return entry;
}

const BOOK = {
  id: "s1",
  name: "Budget",
  worksheets: [
    { name: "Plan", data: { "1,1": cell("4") } },
    { id: "ws-actual", name: "Actual", data: { "1,1": cell("60", "=SUM(A1:A2)") } },
  ],
};

const OTHER = {
  id: "s2",
  name: "Other",
  worksheets: [{ name: "Plan", data: { "1,1": cell("1", "=0+1") } }],
};

function makeWindow(document, instance) {
  const body = document.createElement("div");
  body.id = "window-body-" + instance.windowId;
  body.dataset.windowId = instance.windowId;
  document.body.appendChild(body);

  const button = document.createElement("button");
  button.setAttribute("hx-post", MODAL_PATH);
  body.appendChild(button);

  const host = document.createElement("div");
  host.id = "sheet-modal-container";
  body.appendChild(host);

  instance.body = body;
  instance.grid = instance.grid || { cells: new Map(), selectedRow: 1, selectedCol: 1 };
  instance.loadedSheet = BOOK;
  instance.sheetId = BOOK.id;
  instance.worksheetIndex = 1;
  Object.entries(BOOK.worksheets[1].data).forEach(([key, value]) => instance.grid.cells.set(key, value));
  return { body, button, host };
}

function makeEnvironment() {
  const document = createDocument();
  const instances = Object.create(null);
  const writes = [];
  let active = null;
  const sandbox = {
    console,
    JSON,
    Date,
    Math,
    Object,
    Array,
    String,
    Number,
    Boolean,
    Error,
    RegExp,
    Promise,
    Map,
    Set,
    parseInt,
    parseFloat,
    isFinite,
    setTimeout,
    clearTimeout,
    document,
    gbT: (key, fallback) => fallback,
    SheetAdvanced: {
      getSelection: () => ({ startRow: 1, startCol: 1, endRow: 1, endCol: 1 }),
    },
    __SHEET_INSTANCES__: instances,
    SheetDefaults: {
      getActiveSheetInstance: () => active,
      getSheetInstance: (id) => instances[id] || null,
    },
    SheetAPI: {
      updateCell(ref, value) {
        writes.push({ ref, value });
        return Promise.resolve({ success: true, ref, value });
      },
    },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(read(RESULT_MODULE), sandbox, { filename: "01_sidebar_a.js" });
  vm.runInContext(read(REQUEST_MODULE), sandbox, { filename: "01c_ai_request.js" });

  function addInstance(book, windowId) {
    const instance = { windowId, worksheetIndex: 1 };
    const parts = makeWindow(document, instance);
    if (book !== BOOK) {
      instance.loadedSheet = book;
      instance.sheetId = book.id;
      instance.grid.cells = new Map();
      Object.entries(book.worksheets[0].data).forEach(([key, value]) => instance.grid.cells.set(key, value));
    }
    instances[windowId] = instance;
    active = instance;
    sandbox.__LOADED_SHEET = book;
    sandbox.__SHEET_INITIAL_ID = book.id;
    return Object.assign(parts, { instance });
  }

  return { document, sandbox, instances, writes, addInstance };
}

function openDialog(app) {
  app.button.dispatchEvent({
    type: "htmx:beforeRequest",
    detail: { elt: app.button, target: app.host, pathInfo: { requestPath: MODAL_PATH } },
  });
  app.host.innerHTML =
    '<div class="ss-panel" id="ai-panel">' +
    '<form hx-post="' + REQUEST_PATH + '" hx-swap="none">' +
    '<textarea name="command">Explain Alpha</textarea>' +
    '<button type="submit">Ask AI</button>' +
    "</form>" +
    '<div id="ai-response"></div>' +
    "</div>";
  app.host.dispatchEvent({
    type: "htmx:afterSwap",
    detail: { target: app.host, pathInfo: { requestPath: MODAL_PATH } },
  });
  return app.host.querySelector("form");
}

function submit(form) {
  const parameters = { command: "Explain Alpha", id: "current" };
  const event = {
    type: "htmx:configRequest",
    defaultPrevented: false,
    detail: {
      elt: form,
      path: REQUEST_PATH,
      pathInfo: { requestPath: REQUEST_PATH },
      parameters,
    },
    preventDefault() {
      this.defaultPrevented = true;
    },
  };
  form.dispatchEvent(event);
  return { event, parameters };
}

function deliver(form, payload) {
  form.dispatchEvent({
    type: "htmx:afterRequest",
    detail: {
      elt: form,
      successful: true,
      pathInfo: { requestPath: REQUEST_PATH },
      xhr: { responseText: JSON.stringify(payload) },
    },
  });
}

function response(app) {
  return app.host.querySelector("#ai-response");
}

function main() {
  /* 1. Identity, selection and formula travel with the request. */
  const env = makeEnvironment();
  const first = env.addInstance(BOOK, "sheet-1");
  let form = openDialog(first);

  let request = submit(form);
  check(request.event.defaultPrevented === false, "a live dialog may submit");
  check(request.parameters.sheet_id === "s1" && request.parameters.id === "s1",
    "request carries the workbook id", JSON.stringify({ id: request.parameters.id, sheet_id: request.parameters.sheet_id }));
  check(request.parameters.worksheet_index === 1 && request.parameters.worksheet_id === "ws-actual",
    "request carries the worksheet identity", JSON.stringify(request.parameters.worksheet_id));
  const selection = request.parameters.selection;
  check(selection && selection.range === "B2", "request carries selection.range B2", selection && selection.range);
  check(selection && selection.cells.length === 1 && selection.cells[0].formula === "=SUM(A1:A2)",
    "selection carries B2's formula", selection && JSON.stringify(selection.cells));

  /* 2. Switching worksheet while the model runs discards the answer. */
  first.instance.worksheetIndex = 0;
  deliver(form, { response: "Set B2 to 42", action: "sheet.cell.set", data: { cell: "B2", value: 42 } });
  let target = response(first);
  check(!target.querySelector("[data-sheet-ai-proposal]"),
    "a result from the previous worksheet renders no Apply proposal");
  check(target.getAttribute("data-state") === "stale" && /another workbook/i.test(target.textContent),
    "the panel explains the stale result", target.textContent);
  check(env.writes.length === 0, "a stale result writes nothing", JSON.stringify(env.writes));

  /* 3. Switching workbook likewise discards the answer. */
  form = openDialog(first);
  request = submit(form);
  check(request.parameters.worksheet_index === 0, "the reopened dialog captures Plan",
    String(request.parameters.worksheet_index));
  first.instance.loadedSheet = OTHER;
  first.instance.sheetId = OTHER.id;
  env.sandbox.__LOADED_SHEET = OTHER;
  env.sandbox.__SHEET_INITIAL_ID = OTHER.id;
  deliver(form, { response: "Set A1 to 9", action: "sheet.cell.set", data: { cell: "A1", value: 9 } });
  target = response(first);
  check(!target.querySelector("[data-sheet-ai-proposal]"),
    "a result from the previous workbook renders no Apply proposal");
  check(target.getAttribute("data-state") === "stale", "the workbook switch is reported as stale");
  check(env.writes.length === 0, "no stale result is applied after a workbook switch");

  console.log("\n" + passed + " passed, " + failed + " failed");
  process.exit(failed ? 1 : 0);
}

main();
