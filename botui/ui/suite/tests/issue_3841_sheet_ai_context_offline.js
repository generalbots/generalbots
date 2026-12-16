#!/usr/bin/env node
"use strict";

/*
 * #3841 — the Sheets AI dialog lost workbook identity and omitted the selected
 * cells; this regression drives the shipped request module with the same htmx
 * events the suite emits and proves: (1) opening snapshots the workbook,
 * worksheet and B2 selection; (2) submitting sends sheet_id, worksheet_index,
 * selection.range and the selected formula; (3) unsaved edits are refreshed;
 * (4) a workbook switch refuses the stale dialog; (5) two windows keep
 * independent snapshots and the Advanced Actions card binds the same one;
 * (6) "Alterar intervalo" opens the range picker, guides the pick, is
 * idempotent, rewrites the AI target from the grid and a typed A1 range, and
 * Cancel restores the old target; (7) the new keys exist in all ten catalogs.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3841_sheet_ai_context_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULE = "botui/ui/suite/sheet/sheet-inline/01c_ai_request.js";
const RANGE_MODULE = "botui/ui/suite/sheet/sheet-inline/01f_ai_range.js";
const TRANSPORT_MODULE = "botui/ui/suite/sheet/sheet-inline/01g_ai_transport.js";
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const I18N_KEYS = [
  "sheet-ai-change-range",
  "sheet-ai-range-use",
  "sheet-ai-range-cancel",
  "sheet-ai-select-cells",
  "sheet-ai-range-updated",
  "sheet-ai-range-invalid",
  "sheet-ai-waiting",
  "sheet-ai-cancel-request",
  "sheet-ai-request-cancelled",
  "sheet-ai-offline",
  "sheet-ai-request-error",
];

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

const PLAN = {
  id: "s1",
  name: "Budget",
  worksheets: [
    {
      name: "Plan",
      data: {
        "0,0": cell("1"),
        "0,1": cell("2"),
        "1,0": cell("3"),
        "1,1": cell("4"),
      },
    },
    {
      id: "ws-actual",
      name: "Actual",
      data: {
        "0,0": cell("10"),
        "0,1": cell("20"),
        "1,0": cell("30"),
        "1,1": cell("60", "=SUM(A1:A2)"),
      },
    },
  ],
};

const OTHER = {
  id: "s2",
  name: "Other",
  worksheets: [
    {
      name: "Plan",
      data: { "1,1": cell("1", "=0+1") },
    },
    {
      name: "Actual",
      data: { "1,1": cell("7", "=1+6") },
    },
  ],
};

function makeWindow(document, instance, book) {
  const body = document.createElement("div");
  body.id = "window-body-" + instance.windowId;
  body.dataset.windowId = instance.windowId;
  document.body.appendChild(body);

  const button = document.createElement("button");
  button.id = "sheetAiBtn";
  button.setAttribute("hx-post", "/suite/sheet/modals/ai");
  body.appendChild(button);

  const host = document.createElement("div");
  host.id = "sheet-modal-container";
  body.appendChild(host);

  instance.body = body;
  instance.grid = instance.grid || {
    cells: new Map(),
    selectedRow: 1,
    selectedCol: 1,
  };
  instance.loadedSheet = book;
  instance.sheetId = book.id;
  instance.worksheetIndex = 1;
  return { body, button, host };
}

function openDialog(app) {
  app.button.dispatchEvent({
    type: "htmx:beforeRequest",
    detail: {
      elt: app.button,
      target: app.host,
      pathInfo: { requestPath: "/suite/sheet/modals/ai" },
    },
  });
  app.host.innerHTML =
    '<div class="ss-panel" id="ai-panel">' +
    '<form hx-post="/api/sheet/ai" hx-swap="none">' +
    '<textarea name="command">Explain Alpha</textarea>' +
    '<button type="submit">Ask AI</button>' +
    "</form>" +
    '<div id="ai-response"></div>' +
    "</div>";
  app.host.dispatchEvent({
    type: "htmx:afterSwap",
    detail: {
      target: app.host,
      pathInfo: { requestPath: "/suite/sheet/modals/ai" },
    },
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
      path: "/api/sheet/ai",
      pathInfo: { requestPath: "/api/sheet/ai" },
      parameters,
    },
    preventDefault() {
      this.defaultPrevented = true;
    },
  };
  form.dispatchEvent(event);
  return { event, parameters };
}

function click(node) {
  node.dispatchEvent({ type: "click", target: node, preventDefault() { this.defaultPrevented = true; }, stopPropagation() { this._stopped = true; } });
}

function select(document, bounds) {
  document.dispatchEvent({ type: "gb-sheet-selection", detail: bounds, bubbles: true });
}

function press(document, node, key) {
  node.dispatchEvent({
    type: "keydown", target: node, key: key,
    preventDefault() { this.defaultPrevented = true; },
    stopPropagation() { this._stopped = true; },
    stopImmediatePropagation() { this._stopped = true; },
  });
}

function makeEnvironment() {
  const document = createDocument();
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
    __SHEET_INSTANCES__: {},
    SheetDefaults: {
      getActiveSheetInstance: () => sandbox.__ACTIVE__,
    },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(read(MODULE), sandbox, { filename: path.basename(MODULE) });
  vm.runInContext(read(RANGE_MODULE), sandbox, { filename: path.basename(RANGE_MODULE) });
  vm.runInContext(read(TRANSPORT_MODULE), sandbox, { filename: path.basename(TRANSPORT_MODULE) });
  return { document, sandbox };
}

function addWindow(env, book, windowId) {
  const instance = {
    windowId: windowId,
    worksheetIndex: 1,
    grid: {
      cells: new Map(),
      selectedRow: 1,
      selectedCol: 1,
    },
  };
  Object.entries(book.worksheets[1].data).forEach(([key, value]) => {
    instance.grid.cells.set(key, value);
  });
  const parts = makeWindow(env.document, instance, book);
  env.sandbox.__SHEET_INSTANCES__[windowId] = instance;
  env.sandbox.__ACTIVE__ = instance;
  env.sandbox.__LOADED_SHEET = book;
  env.sandbox.__SHEET_INITIAL_ID = book.id;
  return Object.assign(parts, { instance });
}

function main() {
  const env = makeEnvironment();
  const first = addWindow(env, PLAN, "sheet-1");

  /* 1-2. Open on Actual, submit B2 with its formula and unsaved value. */
  let form = openDialog(first);
  const range = first.host.querySelector("[data-sheet-ai-range]");
  check(range && range.textContent === "Actual \u00b7 B2", "dialog shows worksheet and range", range && range.textContent);

  let request = submit(form);
  check(request.event.defaultPrevented === false, "a live dialog is allowed to submit");
  check(request.parameters.sheet_id === "s1", "request carries the workbook id", request.parameters.sheet_id);
  check(request.parameters.id === "s1", "legacy id is rewritten to the snapshot, not 'current'", request.parameters.id);
  check(request.parameters.worksheet_index === 1, "request carries worksheet_index 1", request.parameters.worksheet_index);
  check(request.parameters.worksheet_id === "ws-actual", "request carries the worksheet id", request.parameters.worksheet_id);
  check(request.parameters.worksheet_name === "Actual", "request carries the worksheet name", request.parameters.worksheet_name);
  check(request.parameters.selection && request.parameters.selection.range === "B2", "request carries selection.range B2", request.parameters.selection && request.parameters.selection.range);
  check(request.parameters.selection.sheet_id === "s1", "selection is scoped to the workbook");
  check(request.parameters.selection.worksheet_index === 1, "selection is scoped to worksheet 1");
  check(
    request.parameters.selection.cells.length === 1 &&
      request.parameters.selection.cells[0].address === "B2" &&
      request.parameters.selection.cells[0].formula === "=SUM(A1:A2)",
    "selection carries B2's displayed value and formula",
    JSON.stringify(request.parameters.selection.cells)
  );
  check(
    request.parameters.active_cell && request.parameters.active_cell.address === "B2",
    "active_cell names B2",
    JSON.stringify(request.parameters.active_cell)
  );

  // 3. An edit made while the dialog is open is part of the request.
  first.instance.grid.cells.set("1,1", cell("99", "=SUM(A1:A2)+39"));
  request = submit(form);
  check(
    request.parameters.selection.cells[0].value === "99" &&
      request.parameters.selection.cells[0].formula === "=SUM(A1:A2)+39",
    "unsaved edits are refreshed at submit",
    JSON.stringify(request.parameters.selection.cells[0])
  );

  // 4. Switching workbook under the open dialog refuses the stale request.
  first.instance.loadedSheet = OTHER;
  first.instance.sheetId = OTHER.id;
  env.sandbox.__LOADED_SHEET = OTHER;
  env.sandbox.__SHEET_INITIAL_ID = OTHER.id;
  request = submit(form);
  check(request.event.defaultPrevented === true, "a stale dialog is refused before transport");
  check(request.parameters.sheet_id === undefined, "no stale workbook id is emitted", String(request.parameters.sheet_id));
  const response = first.host.querySelector("#ai-response");
  check(
    response && /another workbook/i.test(response.textContent),
    "the panel explains why the dialog was refused",
    response && response.textContent
  );

  // 5a. Two windows keep independent snapshots.
  const second = addWindow(env, OTHER, "sheet-2");
  first.instance.loadedSheet = PLAN;
  first.instance.sheetId = PLAN.id;
  env.sandbox.__LOADED_SHEET = PLAN;
  env.sandbox.__SHEET_INITIAL_ID = PLAN.id;

  const firstAgain = openDialog(first);
  const secondForm = openDialog(second);
  const firstRequest = submit(firstAgain);
  const secondRequest = submit(secondForm);
  check(firstRequest.parameters.sheet_id === "s1", "window 1 keeps its own workbook", firstRequest.parameters.sheet_id);
  check(secondRequest.parameters.sheet_id === "s2", "window 2 keeps its own workbook", secondRequest.parameters.sheet_id);
  check(
    secondRequest.parameters.selection.cells[0].formula === "=1+6",
    "window 2 captures its own formula",
    JSON.stringify(secondRequest.parameters.selection.cells)
  );

  // 5b. The Advanced Actions card fetches the same fragment outside htmx; the
  // click snapshot must still bind the workbook and worksheet.
  const card = env.document.createElement("button");
  card.setAttribute("data-sheet-action", "ai");
  card.setAttribute("data-sheet-action-label", "AI Assistant");
  const panel = env.document.createElement("div");
  panel.className = "ss-advanced-actions";
  panel.appendChild(card);
  second.body.appendChild(panel);
  card.dispatchEvent({ type: "click", target: card, preventDefault() {}, stopPropagation() {} });
  second.host.innerHTML =
    '<div class="ss-panel" id="ai-panel"><form hx-post="/api/sheet/ai">' +
    '<textarea name="command">Explain Beta</textarea></form>' +
    '<div id="ai-response"></div></div>';
  const cardForm = second.host.querySelector("form");
  const cardRequest = submit(cardForm);
  check(
    cardRequest.parameters.sheet_id === "s2" && cardRequest.parameters.worksheet_index === 1,
    "Advanced Actions card binds the same snapshot",
    JSON.stringify({ sheet_id: cardRequest.parameters.sheet_id, worksheet_index: cardRequest.parameters.worksheet_index })
  );

  // 6. Alterar intervalo: opens the picker, guides the pick, is idempotent,
  // rewrites the AI target from the grid and from a typed range, and cancels
  // back to the previous target.
  const rangeForm = openDialog(first);
  // The grid selection belongs to the window the user is working in.
  env.sandbox.__ACTIVE__ = first.instance;
  let change = first.host.querySelector("[data-sheet-ai-change-range]");
  check(change && /change range/i.test(change.textContent),
    "the dialog offers the Alterar intervalo control", change && change.textContent);

  click(change);
  let picker = first.host.querySelector("[data-sheet-ai-picker]");
  check(!!picker, "Alterar intervalo opens the range picker");
  let hint = picker && picker.querySelector("[data-sheet-ai-range-hint]");
  check(hint && /select the cells/i.test(hint.textContent),
    "the picker asks for the cells (Selecione as células…)", hint && hint.textContent);
  let input = picker && picker.querySelector("[data-sheet-ai-range-input]");
  check(input && input.value === "B2", "the picker starts from the current AI target", input && input.value);
  check(env.sandbox.SheetAIRange.open(rangeForm) === false,
    "a second activation of Alterar intervalo is refused");
  click(change);
  check(first.host.querySelectorAll("[data-sheet-ai-picker]").length === 1,
    "repeated activation never stacks a second picker");

  select(env.document, { startRow: 0, startCol: 0, endRow: 1, endCol: 1 });
  check(picker.getAttribute("data-state") === "picked", "the picker reports the picked range",
    picker.getAttribute("data-state"));
  check(/ai target updated to a1:b2/i.test(hint.textContent),
    "the picker confirms the new AI target", hint.textContent);
  let rangeLine = first.host.querySelector("[data-sheet-ai-range]");
  check(rangeLine && rangeLine.textContent === "Actual \u00b7 A1:B2",
    "the panel line follows the picked range", rangeLine && rangeLine.textContent);

  let picked = submit(rangeForm);
  check(picked.parameters.selection && picked.parameters.selection.range === "A1:B2",
    "the request carries the picked range", picked.parameters.selection && picked.parameters.selection.range);
  check(picked.parameters.selection.cells.length === 4,
    "the picked range refreshes every cell", String(picked.parameters.selection.cells.length));
  check(picked.parameters.selection.cells.some((entry) => entry.address === "B2" && entry.value === "99"),
    "the picked range keeps unsaved edits", JSON.stringify(picked.parameters.selection.cells));

  input.value = "C3:D4";
  press(env.document, input, "Enter");
  check(!first.host.querySelector("[data-sheet-ai-picker]"), "Use range closes the picker");
  picked = submit(rangeForm);
  check(picked.parameters.selection && picked.parameters.selection.range === "C3:D4",
    "a typed A1 range becomes the AI target", picked.parameters.selection && picked.parameters.selection.range);

  change = first.host.querySelector("[data-sheet-ai-change-range]");
  click(change);
  picker = first.host.querySelector("[data-sheet-ai-picker]");
  hint = picker.querySelector("[data-sheet-ai-range-hint]");
  check(/select the cells/i.test(hint.textContent), "reopening the picker asks for the cells again");
  input = picker.querySelector("[data-sheet-ai-range-input]");
  input.value = "not-a-range";
  press(env.document, input, "Enter");
  check(picker.getAttribute("data-state") === "invalid" && /valid range/i.test(hint.textContent),
    "an unreadable range keeps the picker open with guidance", hint.textContent);

  select(env.document, { startRow: 0, startCol: 0, endRow: 1, endCol: 1 });
  click(picker.querySelector("[data-sheet-ai-range-cancel]"));
  check(!first.host.querySelector("[data-sheet-ai-picker]"), "Cancel selection closes the picker");
  picked = submit(rangeForm);
  check(picked.parameters.selection && picked.parameters.selection.range === "C3:D4",
    "Cancel restores the previous AI target", picked.parameters.selection && picked.parameters.selection.range);

  // 7. Every key this dialog adds exists in all ten locale catalogs.
  const missing = [];
  LOCALES.forEach((locale) => {
    const catalog = read("botlib/locales/" + locale + "/ui-apps-runtime.ftl");
    const absent = I18N_KEYS.filter((key) => !new RegExp("^" + key + " = ", "m").test(catalog));
    if (absent.length) missing.push(locale + " [" + absent.join(", ") + "]");
  });
  check(missing.length === 0, "all ten catalogs carry the new keys", missing.join(" | "));
  const pt = read("botlib/locales/pt-BR/ui-apps-runtime.ftl");
  check(/^sheet-ai-change-range = Alterar intervalo$/m.test(pt),
    "the control is translated as Alterar intervalo");
  check(/^sheet-ai-select-cells = Selecione as células…$/m.test(pt),
    "the guidance is translated as Selecione as células…");

  console.log("\n" + passed + " passed, " + failed + " failed");
  process.exit(failed ? 1 : 0);
}

main();
