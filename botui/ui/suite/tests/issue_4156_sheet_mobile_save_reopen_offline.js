#!/usr/bin/env node
"use strict";

/*
 * #4156 — Mobile Sheets reported "An edit was not saved" for A1 and then showed
 * the same edit when the workbook was reopened in that session.
 *
 * The sequence from the issue: launcher opens a blank draft, the user renames
 * it, types 7231 in A1 via the formula bar, presses Enter and immediately taps
 * Save. Enter and the following blur/change of the same editor submitted the
 * same value twice; the duplicate raced the first write with an older `since`,
 * was rejected as stale, and made Save's flush refuse to send the snapshot.
 * The acknowledged first write stayed in the server session, so a same-session
 * reopen showed A1 while the durable copy never received it. The My Sheets card
 * also claimed 0 sheets because a launcher draft has no loaded model yet.
 *
 * This test runs the shipped constants, SheetAPI, editor commit and sidebar
 * save/reopen modules in the shared Node mini DOM and pins:
 *   1. duplicate Enter/change submissions of one value post one cell write;
 *   2. Save waits for the pending edit, then sends exactly one snapshot;
 *   3. a different value for the same cell is serialized after the first and
 *      sends the version the first acknowledgement advanced (no stale race);
 *   4. flush accepts the acknowledgement shape the cell endpoint actually uses;
 *   5. the saved My Sheets card shows the server's sheet count (1), not 0;
 *   6. a rename of a launcher draft also shows 1 sheet;
 *   7. the server save reply carries worksheet_count and the boot draft keeps it.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_4156_sheet_mobile_save_reopen_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULES = [
  "botui/ui/suite/sheet/js/constants/01_constants.js",
  "botui/ui/suite/sheet/js/constants/04b_collab_version.js",
  "botui/ui/suite/sheet/js/constants/05_sheet_api.js",
  "botui/ui/suite/sheet/js/constants/06_boot.js",
  "botui/ui/suite/sheet/sheet-inline/01_sidebar_a.js",
  "botui/ui/suite/sheet/sheet-inline/01_sidebar_b.js",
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

async function settle(rounds) {
  for (let i = 0; i < (rounds || 80); i += 1) await Promise.resolve();
}

function deferred() {
  let resolve;
  const promise = new Promise((done) => { resolve = done; });
  return { promise, resolve };
}

function jsonResponse(body, ok, status) {
  return {
    ok: ok !== false,
    status: status || (ok === false ? 500 : 200),
    json: () => Promise.resolve(body),
    text: () => Promise.resolve(JSON.stringify(body)),
  };
}

function makeEnvironment() {
  const document = createDocument();
  const storage = {
    getItem() { return null; },
    setItem() {},
    removeItem() {},
  };
  const body = document.createElement("div");
  body.id = "window-body-sheet-1";
  body.dataset.windowId = "sheet-1";
  document.body.appendChild(body);
  // The shipped boot finds its window with `closest('[id^="window-body-"]')`;
  // the mini DOM supports attribute equality only, so answer that selector here.
  const baseClosest = body.closest.bind(body);
  body.closest = (selector) => (String(selector).indexOf('[id^="window-body-"]') >= 0
    ? body : baseClosest(selector));
  document.currentScript = body;

  const sidebar = document.createElement("div");
  sidebar.id = "sheet-sidebar";
  body.appendChild(sidebar);
  const files = document.createElement("div");
  files.id = "sidebar-files";
  body.appendChild(files);

  const nameInput = document.createElement("input");
  nameInput.id = "sheetName";
  nameInput.value = "Untitled Spreadsheet";
  body.appendChild(nameInput);

  const formulaInput = document.createElement("input");
  formulaInput.id = "formulaInput";
  body.appendChild(formulaInput);

  const grid = {
    cells: new Map(),
    selectedRow: 0,
    selectedCol: 0,
    editingCell: null,
    lastRenderedRange: null,
    requestRange() {},
    onCellValueChanged() {},
    announce() {},
  };
  const instance = {
    windowId: "sheet-1",
    body: body,
    sheetId: "draft-4156",
    loadedSheet: null,
    worksheetCount: 1,
    worksheetIndex: 0,
    grid: grid,
  };

  const events = [];
  const cellRequests = [];
  const saveRequests = [];
  let cellDeferred = null;
  let secondDeferred = null;
  let saveReply = null;

  const sandbox = {
    console: console,
    document: document,
    Promise: Promise,
    JSON: JSON,
    Map: Map,
    Set: Set,
    Date: Date,
    Math: Math,
    Object: Object,
    Array: Array,
    String: String,
    Number: Number,
    Boolean: Boolean,
    Error: Error,
    RegExp: RegExp,
    parseInt: parseInt,
    parseFloat: parseFloat,
    isFinite: isFinite,
    encodeURIComponent: encodeURIComponent,
    location: { search: "" },
    localStorage: storage,
    sessionStorage: storage,
    gbT: function (_key, fallback) { return fallback; },
    gbLogError: function () {},
    sheetNotify: function () {},
    setTimeout: function (fn) { Promise.resolve().then(fn); return 0; },
    clearTimeout: function () {},
    addEventListener: function () {},
    dispatchEvent: function () { return true; },
    __SHEET_INSTANCES__: { "sheet-1": instance },
    __SHEET_ACTIVE_WINDOW_ID__: "sheet-1",
    __SHEET_INITIAL_ID: "draft-4156",
    __SHEET_URL_PARAMS: "",
    __SHEET_DATA_MAP: {},
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;

  sandbox.fetch = function (url, options) {
    const address = String(url);
    let payload = null;
    try { payload = options && options.body ? JSON.parse(options.body) : null; } catch (_) { payload = null; }
    if (address === "/api/sheet/cell") {
      cellRequests.push(payload);
      if (cellRequests.length === 1) {
        events.push("cell:" + payload.value);
        cellDeferred = deferred();
        return cellDeferred.promise;
      }
      events.push("cell2:" + payload.value);
      secondDeferred = deferred();
      return secondDeferred.promise;
    }
    if (address === "/api/sheet/save") {
      saveRequests.push(payload);
      events.push(payload && payload.action === "rename" ? "rename" : "save");
      if (payload && payload.action === "rename") {
        return Promise.resolve(jsonResponse({
          id: payload.id,
          name: payload.name,
          success: true,
          worksheet_count: 1,
          message: "Sheet renamed",
        }));
      }
      const reply = saveReply || {
        id: payload && payload.id,
        success: true,
        model_saved: true,
        worksheet_count: 1,
        message: "Saved",
        write_back: { state: "no_target" },
      };
      return Promise.resolve(jsonResponse(reply));
    }
    return Promise.resolve(jsonResponse({ error: "not found" }, false, 404));
  };

  vm.createContext(sandbox);
  MODULES.forEach(function (rel) {
    vm.runInContext(read(rel), sandbox, { filename: rel });
  });
  sandbox.SheetVersion.reset("draft-4156", 3);

  return {
    document,
    sandbox,
    body,
    instance,
    grid,
    nameInput,
    formulaInput,
    events,
    cellRequests,
    saveRequests,
    resolveCell(seq) {
      events.push("cell-ack");
      cellDeferred.resolve(jsonResponse({
        id: "draft-4156", success: true, seq: seq || 4, recalc: { skipped: [] },
      }));
    },
    resolveSecond(seq) {
      secondDeferred.resolve(jsonResponse({
        id: "draft-4156", success: true, seq: seq || 5, recalc: { skipped: [] },
      }));
    },
    setSaveReply(reply) { saveReply = reply; },
  };
}

function cardCount(env, id) {
  const state = env.body.__gbSheetCatalog;
  const items = (state && state.items) || [];
  for (const item of items) {
    if (item.id === id) return item.worksheet_count;
  }
  return null;
}

function cardText(env) {
  const cards = env.body.querySelectorAll(".ss-metadata-card");
  return cards.map(function (card) { return card.textContent; }).join(" | ");
}

async function enterThenSaveOnOneValue() {
  const env = makeEnvironment();
  env.formulaInput.value = "7231";
  // Enter commits the bar; the change fired by the Save tap submits it again.
  env.formulaInput.dispatchEvent({ type: "keydown", key: "Enter", target: env.formulaInput, preventDefault() {} });
  env.formulaInput.dispatchEvent({ type: "change", target: env.formulaInput });
  await settle();
  check(env.cellRequests.length === 1, "Enter plus change posts one cell write",
    JSON.stringify(env.cellRequests));
  check(env.cellRequests[0] && env.cellRequests[0].sheet_id === "draft-4156",
    "the cell write targets the bound launcher draft", JSON.stringify(env.cellRequests[0]));

  const saved = env.sandbox.saveSheet({ body: env.body });
  await settle();
  check(env.saveRequests.length === 0, "Save waits for the pending A1 write before sending");
  check(env.events.join(",") === "cell:7231", "no duplicate write and no early save", env.events.join(","));

  env.resolveCell(4);
  const result = await saved;
  await settle();
  check(result === true, "Save completes after the edit is acknowledged", String(result));
  check(env.saveRequests.length === 1, "Save sends exactly one snapshot", JSON.stringify(env.saveRequests));
  check(env.cellRequests.length === 1, "the duplicate submission never posts a stale second write",
    JSON.stringify(env.cellRequests));
  check(env.events.join(",") === "cell:7231,cell-ack,save",
    "the durable save follows the acknowledged edit", env.events.join(","));
  check(env.saveRequests[0] && env.saveRequests[0].id === "draft-4156",
    "the save names the draft id, never the current sentinel", JSON.stringify(env.saveRequests[0]));
  check(env.sandbox.SheetDefaults.dirtyRevisions.has("draft-4156") === false,
    "the acknowledged edit is no longer pending after Save");

  const text = cardText(env);
  check(cardCount(env, "draft-4156") === 1, "My Sheets shows the server sheet count, not 0", text);
  check(text.indexOf("Untitled Spreadsheet") !== -1, "the card keeps the workbook title/row", text);
}

async function aNewerValueWaitsForTheFirstWrite() {
  const env = makeEnvironment();
  const api = env.sandbox.SheetDefaults.SheetAPI;
  const first = api.updateCell("A1", "1", env.instance);
  const second = api.updateCell("A1", "2", env.instance);
  await settle();
  check(env.cellRequests.length === 1, "a newer value waits instead of racing the first write",
    JSON.stringify(env.cellRequests));
  check(env.cellRequests[0].since === 3, "the first write carries the known version",
    JSON.stringify(env.cellRequests[0]));

  env.resolveCell(4);
  await first;
  await settle();
  check(env.cellRequests.length === 2, "the queued value is sent after the first acknowledgement",
    JSON.stringify(env.cellRequests));
  check(env.cellRequests[1].value === "2", "the queued value is the newer text",
    JSON.stringify(env.cellRequests[1]));
  check(env.cellRequests[1].since === 4, "the queued write uses the version the first one advanced",
    JSON.stringify(env.cellRequests[1]));
  const secondBody = env.cellRequests[1];
  check(secondBody.sheet_id === "draft-4156", "the queued write keeps the same workbook",
    JSON.stringify(secondBody));
  env.resolveSecond(5);
  const secondResult = await second;
  await settle();
  check(secondResult && secondResult.success === true, "both serialized writes are acknowledged",
    JSON.stringify(secondResult));
  check(env.sandbox.SheetDefaults.pendingWrites.has("draft-4156") === false,
    "the pending set drains after both acknowledgements");
}

async function flushAcceptsTheCellAcknowledgement() {
  const env = makeEnvironment();
  const D = env.sandbox.SheetDefaults;
  let resolve;
  const request = new Promise((done) => { resolve = done; });
  D.pendingWrites.set("legacy", new Set([request]));
  const running = D.SheetAPI.flush("legacy");
  await settle();
  D.pendingWrites.delete("legacy");
  resolve({ ok: true, seq: 9 });
  let error = null;
  try {
    await running;
  } catch (caught) {
    error = caught;
  }
  check(error === null, "a cell-style ok acknowledgement is not reported as an unsaved edit",
    error ? error.message : "");
}

async function flushStillRejectsAFailedEdit() {
  const env = makeEnvironment();
  const D = env.sandbox.SheetDefaults;
  let resolve;
  const request = new Promise((done) => { resolve = done; });
  D.pendingWrites.set("draft-4156", new Set([request]));
  const running = D.SheetAPI.flush("draft-4156");
  await settle();
  D.pendingWrites.delete("draft-4156");
  resolve({ ok: false, stale: true });
  let error = null;
  try {
    await running;
  } catch (caught) {
    error = caught;
  }
  check(!!error && String(error.message).indexOf("An edit was not saved") !== -1,
    "a genuinely failed edit still blocks the save with the cell error",
    error ? error.message : "no error");
}

async function renameShowsTheDraftSheetCount() {
  const env = makeEnvironment();
  env.nameInput.value = "GB-QA-Eric-mobile-XLSX";
  await env.sandbox.renameSheet({ body: env.body });
  await settle();
  check(env.saveRequests.length === 1 && env.saveRequests[0].action === "rename",
    "the rename is sent as a rename", JSON.stringify(env.saveRequests));
  const text = cardText(env);
  check(text.indexOf("GB-QA-Eric-mobile-XLSX") !== -1, "the card carries the confirmed name", text);
  check(cardCount(env, "draft-4156") === 1, "a renamed launcher draft shows 1 sheet, not 0", text);
}

async function serverAndBootCarryTheCount() {
  const saveReport = read("botserver/crates/botsheet/src/handlers/save_report.rs");
  const saveHandler = read("botserver/crates/botsheet/src/handlers/crud/handle_save_sheet.rs");
  const boot = read("botui/ui/suite/sheet/sheet-inline/02_boot.js");
  const api = read("botui/ui/suite/sheet/js/constants/05_sheet_api.js");
  check(saveReport.indexOf('"worksheet_count": worksheet_count') !== -1,
    "the save reply names the workbook sheet count");
  check((saveHandler.match(/worksheet_count/g) || []).length >= 7,
    "every save path passes its worksheet count to the reply");
  check(saveHandler.indexOf('saved_count(sheet_id, "Sheet renamed"') !== -1,
    "the rename reply also names the worksheet count");
  check(boot.indexOf("inst.worksheetCount = draft.worksheets.length") !== -1,
    "the launcher draft keeps the first worksheet count");
  check(api.indexOf("pendingCellWrites") !== -1 && api.indexOf("sameInput(pending)") !== -1,
    "the cell write registry coalesces an identical in-flight submission");
}

(async function main() {
  await enterThenSaveOnOneValue();
  await aNewerValueWaitsForTheFirstWrite();
  await flushAcceptsTheCellAcknowledgement();
  await flushStillRejectsAFailedEdit();
  await renameShowsTheDraftSheetCount();
  await serverAndBootCarryTheCount();
  console.log("\n#4156 mobile sheets save/reopen: " + passed + " passed, " + failed + " failed");
  process.exitCode = failed > 0 ? 1 : 0;
})().catch(function (error) {
  console.error("FAIL unexpected error — " + (error && error.stack ? error.stack : error));
  process.exitCode = 1;
});
