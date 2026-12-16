#!/usr/bin/env node
"use strict";

/*
 * #3900 — enabling Undo wrapped SheetAPI.updateCell with a two-argument
 * recorder, dropping the explicit workbook/worksheet context. A write addressed
 * to workbook B / worksheet 4 then fell back to the active workbook A /
 * worksheet 1, and the recorded undo stepped on A as well.
 *
 * This regression loads the shipped SheetAPI, anchor/owner resolver, history
 * module and the recorder in a Node vm with workbook A active. It proves:
 *   1. the explicit B/4 write still reaches B/4 after Undo is wired;
 *   2. the recorded step keeps its owner, so undo writes B/4 and nothing else;
 *   3. the active A/1 grid is never mutated and no A request is sent.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3900_sheet_undo_explicit_target_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULES = [
  "botui/ui/suite/js/collab-undo.js",
  "botui/ui/suite/js/collab-anchors.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/04_undo_anchors.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/04_undo.js",
  "botui/ui/suite/sheet/js/constants/01_constants.js",
  "botui/ui/suite/sheet/js/constants/05_sheet_api.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/04a_undo_keys.js",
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

function memoryStorage() {
  const map = new Map();
  return {
    getItem(key) { return map.has(String(key)) ? map.get(String(key)) : null; },
    setItem(key, value) { map.set(String(key), String(value)); },
    removeItem(key) { map.delete(String(key)); },
  };
}

function grid(cells) {
  return {
    cells: new Map(cells || []),
    lastRenderedRange: null,
    bodyInner: null,
    requestRange() {},
  };
}

function makeEnvironment() {
  const document = createDocument();
  const timers = [];
  const requests = [];

  function node(windowId) {
    const body = document.createElement("div");
    body.id = "window-body-" + windowId;
    body.dataset.windowId = windowId;
    document.body.appendChild(body);
    return body;
  }

  const gridA = grid([["0,0", { value: "A keeps" }]]);
  const gridB = grid([]);
  const instances = {
    "sheet-A": {
      windowId: "sheet-A", body: node("sheet-A"), grid: gridA,
      sheetId: "A", loadedSheet: { id: "A", name: "Workbook A" }, worksheetIndex: 1,
    },
    "sheet-B": {
      windowId: "sheet-B", body: node("sheet-B"), grid: gridB,
      sheetId: "B", loadedSheet: { id: "B", name: "Workbook B" }, worksheetIndex: 4,
    },
  };

  const sandbox = {
    console,
    JSON,
    Date,
    Math,
    Promise,
    Map,
    Set,
    Object,
    Array,
    String,
    Number,
    Boolean,
    Error,
    RegExp,
    parseInt,
    parseFloat,
    isNaN,
    document,
    localStorage: memoryStorage(),
    sessionStorage: memoryStorage(),
    setTimeout(fn) { timers.push(fn); return timers.length; },
    clearTimeout() {},
    gbLogError() {},
    GBCollab: { getUser() { return { id: "alice" }; }, isConnected() { return false; } },
    fetch(url, init) {
      let body = null;
      try { body = init && init.body ? JSON.parse(init.body) : null; } catch (_) { body = null; }
      requests.push({ url: String(url), body });
      return Promise.resolve({
        ok: true,
        status: 200,
        json() { return Promise.resolve({ success: true, seq: requests.length }); },
      });
    },
    __SHEET_INSTANCES__: instances,
    __SHEET_ACTIVE_WINDOW_ID__: "sheet-A",
    alert() {},
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  sandbox.addEventListener = function () {};
  sandbox.removeEventListener = function () {};

  const context = vm.createContext(sandbox);
  MODULES.forEach(function (rel) {
    vm.runInContext(fs.readFileSync(path.join(ROOT, rel), "utf8"), context, { filename: rel });
  });
  sandbox.window.SheetAPI = sandbox.window.SheetDefaults.SheetAPI;
  sandbox.SheetVirtualGrid = gridA;
  sandbox.SheetDefaults.WORKSHEET_INDEX = 1;

  function drain() {
    for (let guard = 0; guard < 50 && timers.length; guard += 1) timers.shift()();
  }

  return { box: sandbox, gridA, gridB, requests, drain };
}

async function main() {
  const run = makeEnvironment();
  const box = run.box;
  const writer = box.SheetAPI;
  const target = { sheetId: "B", worksheetIndex: 4 };

  const beforeWrap = await writer.updateCell("A1", "Test", target);
  check(beforeWrap && beforeWrap.success === true, "the explicit write is acknowledged");
  check(run.requests.length === 1, "one request before Undo is wired");
  check(run.requests[0].body.sheet_id === "B" && run.requests[0].body.worksheet_index === 4,
    "before Undo the request targets B/worksheet 4",
    JSON.stringify(run.requests[0].body));

  // Undo's recorder installs on the first timer after the sheet API exists.
  run.drain();
  check(writer.__undoWrapped === true, "enabling Undo installed the edit recorder");

  const afterWrap = await writer.updateCell("A1", "Test", target);
  check(afterWrap && afterWrap.success === true, "the targeted write still succeeds");
  const wrapped = run.requests[run.requests.length - 1];
  check(wrapped.body.sheet_id === "B" && wrapped.body.worksheet_index === 4,
    "after Undo the request still targets B/worksheet 4",
    JSON.stringify(wrapped.body));
  check(wrapped.body.row === 0 && wrapped.body.col === 0 && wrapped.body.value === "Test",
    "the cell row/col/value are preserved");

  // The grid editor applies the acknowledged value to B before undo runs.
  run.gridB.cells.set("0,0", { value: "Test" });

  const undone = box.SheetUndo.undo();
  check(undone === true, "the recorded step is undoable");
  const inverse = run.requests[run.requests.length - 1];
  check(inverse.body.sheet_id === "B" && inverse.body.worksheet_index === 4,
    "undo writes B/worksheet 4, never the active A/worksheet 1",
    JSON.stringify(inverse.body));
  check(inverse.body.value === "", "undo sends the previous empty value");

  check(run.gridA.cells.get("0,0").value === "A keeps", "the active A/1 cell is untouched");
  const wrongTarget = run.requests.some(function (request) {
    return request.body && (request.body.sheet_id === "A" || request.body.worksheet_index === 1);
  });
  check(!wrongTarget, "no request was ever addressed to A/worksheet 1");

  // The grid editor passes its instance instead of a literal context. The
  // owner then also carries B's grid, so undo repaints B while A stays put.
  const instanceRun = makeEnvironment();
  const instanceWriter = instanceRun.box.SheetAPI;
  instanceRun.drain();
  const targetInstance = instanceRun.box.__SHEET_INSTANCES__["sheet-B"];
  await instanceWriter.updateCell("A1", "Test", targetInstance);
  instanceRun.gridB.cells.set("0,0", { value: "Test" });
  check(instanceRun.box.SheetUndo.undo() === true, "the instance-targeted edit is undoable");
  const instanceInverse = instanceRun.requests[instanceRun.requests.length - 1];
  check(instanceInverse.body.sheet_id === "B" && instanceInverse.body.worksheet_index === 4,
    "instance undo keeps B/worksheet 4", JSON.stringify(instanceInverse.body));
  check(instanceRun.gridB.cells.get("0,0").value === "",
    "the inverse repaints workbook B's own grid");
  check(instanceRun.gridA.cells.get("0,0").value === "A keeps",
    "the active A/1 grid is untouched by the instance undo");

  if (failed) {
    console.error("\n" + failed + " of " + (passed + failed) + " checks failed");
    process.exitCode = 1;
  } else {
    console.log("\nAll " + passed + " checks passed");
  }
}

main().catch(function (error) {
  console.error("FAIL uncaught — " + (error && error.stack ? error.stack : error));
  process.exitCode = 1;
});
