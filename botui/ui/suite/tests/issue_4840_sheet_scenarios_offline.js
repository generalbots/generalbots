#!/usr/bin/env node
"use strict";
/*
 * #4840 — offline regression for shared saved scenarios and atomic apply.
 * Covers server-backed save/delete/load transport, local cache replacement and
 * the single-batch commit path used when a scenario is applied.
 * Run: node botui/ui/suite/tests/issue_4840_sheet_scenarios_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
// Keep the shipped planner/worker/client regression in the same UAT entry run.
require("./issue_4840_sheet_scenario_planner_offline.js");
const coreSource = read("botui/ui/suite/sheet/js/modules-sheet-advanced/38_structured_core.js");
const commitSource = read("botui/ui/suite/sheet/js/modules-sheet-advanced/38a_structured_commit.js");
const sharedSource = read("botui/ui/suite/sheet/js/modules-sheet-advanced/42a_structured_scenarios_shared.js");
const scenariosSource = read("botui/ui/suite/sheet/js/modules-sheet-advanced/42_structured_scenarios.js");
const sheetHtml = read("botui/ui/suite/sheet/sheet.html");
const batchApiSource = read("botui/ui/suite/sheet/js/constants/05a4_sheet_api_batch.js");

assert.ok(sharedSource.indexOf("requestJson") >= 0, "scenarios use the shared cookie transport");
assert.ok(!/\bXMLHttpRequest|new\s+WebSocket/.test(sharedSource), "no legacy transports");
assert.ok(sheetHtml.indexOf("42a_structured_scenarios_shared.js") >= 0, "shared helper script is loaded");
assert.ok(batchApiSource.indexOf("/api/sheet/cells/batch") >= 0, "SheetAPI exposes the batch endpoint");
assert.ok(sheetHtml.indexOf("05a4_sheet_api_batch.js") >= 0, "batch SheetAPI script is loaded");
assert.ok(sheetHtml.indexOf("05_sheet_api.js") < sheetHtml.indexOf("05a4_sheet_api_batch.js"), "batch writer loads after SheetAPI");
assert.ok(sheetHtml.indexOf("42a_structured_scenarios_shared.js") < sheetHtml.indexOf("42_structured_scenarios.js"), "scenario helpers load before the dialog");

// Every scenario string key in the UI exists in all ten locale catalogs.
const scenarioKeys = new Set();
for (const source of [sharedSource, scenariosSource]) {
  for (const match of source.matchAll(/["'](sheet-structured-(?:scenario|save)[a-z0-9-]*)["']/g)) {
    scenarioKeys.add(match[1]);
  }
}
const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
for (const locale of locales) {
  const catalog = read("botlib/locales/" + locale + "/sheet-structured.ftl");
  const present = new Set(Array.from(catalog.matchAll(/^([a-z0-9-]+)\s*=/gm), (match) => match[1]));
  for (const key of scenarioKeys) {
    assert.ok(present.has(key), "missing " + key + " in " + locale);
  }
}

const storage = new Map();
const calls = [];
const responses = {
  list: {
    success: true,
    sheet_id: "sheet-1",
    scenarios: [{ id: "scenario-1", name: "Base", description: "", values: [{ ref: "A1", value: "10" }] }],
  },
  saved: {
    success: true,
    sheet_id: "sheet-1",
    scenarios: [
      { id: "scenario-1", name: "Base", description: "", values: [{ ref: "A1", value: "10" }] },
      { id: "scenario-2", name: "High", description: "peak", values: [{ ref: "A1", value: "99" }] },
    ],
  },
  deleted: {
    success: true,
    sheet_id: "sheet-1",
    scenarios: [{ id: "scenario-1", name: "Base", description: "", values: [{ ref: "A1", value: "10" }] }],
  },
  batch: { success: true, id: "sheet-1", seq: 9, recalc: { evaluated: 0, hit_cap: false, skipped: [] } },
};

function responseFor(url) {
  if (url.indexOf("/api/sheet/scenarios?") === 0) return responses.list;
  if (url.indexOf("/api/sheet/scenarios/save") === 0) return responses.saved;
  if (url.indexOf("/api/sheet/scenarios/delete") === 0) return responses.deleted;
  if (url.indexOf("/api/sheet/cells/batch") === 0) return responses.batch;
  return { success: false, error: "unexpected " + url };
}

const statuses = [];
const grid = { cells: new Map(), requestRange() {} };
grid.cells.set("0,0", { value: "1" });
grid.cells.set("1,1", { value: "2" });
const undoCalls = [];
const batchCalls = [];

const sandbox = {
  console, Date, Math, JSON, String, Object, Array, RegExp, Number, Promise, Boolean, Map, Set,
  Error, parseInt, parseFloat, isNaN, isFinite,
  localStorage: {
    getItem: (key) => (storage.has(key) ? storage.get(key) : null),
    setItem: (key, value) => storage.set(key, String(value)),
  },
  sessionStorage: { getItem: () => "0" },
  document: { createElement: () => ({ style: {}, setAttribute() {}, addEventListener() {}, appendChild() {} }) },
  setTimeout: () => 1,
  clearTimeout: () => {},
  window: {},
};
sandbox.window = sandbox;
sandbox.window.GBSession = {
  fetch(url, init) {
    calls.push({ url, init });
    const body = responseFor(url);
    return Promise.resolve({
      ok: body.success !== false,
      status: body.success === false ? 400 : 200,
      json: () => Promise.resolve(body),
    });
  },
};
sandbox.window.__LOADED_SHEET = { id: "sheet-1", worksheets: [{ name: "Sheet1", cells: grid.cells }] };
sandbox.window.SheetVirtualGrid = grid;
sandbox.window.SheetUndo = {
  beforeBulk(label, keys) { undoCalls.push({ label, keys }); },
  recordBulk() {},
  cancelBulk() {},
};
sandbox.window.sheetNotify = () => {};
sandbox.window.SheetAPI = {
  updateCell() { return Promise.resolve({ success: true }); },
  updateCells(cells, ctx) {
    batchCalls.push({ cells: JSON.parse(JSON.stringify(cells)), ctx });
    return Promise.resolve(responses.batch);
  },
};
sandbox.window.gbT = (key, fallback, params) => {
  if (!params) return fallback;
  return Object.keys(params).reduce((text, name) => text.replace("{" + name + "}", String(params[name])), fallback);
};

vm.createContext(sandbox);
vm.runInContext(coreSource, sandbox, { filename: "38_structured_core.js" });
vm.runInContext(commitSource, sandbox, { filename: "38a_structured_commit.js" });
vm.runInContext(sharedSource, sandbox, { filename: "42a_structured_scenarios_shared.js" });
vm.runInContext(scenariosSource, sandbox, { filename: "42_structured_scenarios.js" });

const S = sandbox.window.SheetStructured;
const Shared = sandbox.window.SheetStructuredScenariosShared;
const Scenarios = sandbox.window.SheetStructuredScenarios;
assert.ok(S && S.requestJson && Shared && Scenarios);

const dialog = {
  dialog: { isConnected: true },
  setStatus(message, isError) { statuses.push({ message, isError }); },
};

(async function run() {
  assert.strictEqual(await Shared.loadFromWorkbook(dialog, () => {}), true);
  assert.strictEqual(calls[0].url, "/api/sheet/scenarios?sheet_id=sheet-1");
  assert.strictEqual(S.state().scenarios.length, 1);
  assert.strictEqual(S.state().scenarios[0].name, "Base");

  let savedShared = null;
  const trigger = { disabled: false };
  const persisted = await Shared.persistEntry(dialog, {
    id: "scenario-2", name: "High", description: "peak", values: [{ ref: "A1", value: "99" }],
  }, trigger, {
    onSaved: (_entry, shared) => { savedShared = shared; },
  });
  assert.strictEqual(persisted, true);
  assert.strictEqual(savedShared, true);
  assert.strictEqual(trigger.disabled, false);
  assert.strictEqual(calls[1].url, "/api/sheet/scenarios/save");
  const saveBody = JSON.parse(calls[1].init.body);
  assert.strictEqual(saveBody.sheet_id, "sheet-1");
  assert.strictEqual(saveBody.scenario.name, "High");
  assert.strictEqual(S.state().scenarios.length, 2);

  let removed = false;
  const removeTrigger = { disabled: false };
  assert.strictEqual(await Shared.removeEntry(dialog, S.state().scenarios[1], removeTrigger, () => { removed = true; }), true);
  assert.strictEqual(removed, true);
  assert.strictEqual(calls[2].url, "/api/sheet/scenarios/delete");
  assert.strictEqual(JSON.parse(calls[2].init.body).scenario_id, "scenario-2");
  assert.strictEqual(S.state().scenarios.length, 1);
  assert.strictEqual(removeTrigger.disabled, false);

  const applyTrigger = { disabled: true };
  const applied = await Scenarios.apply(
    { id: "scenario-1", name: "Base", description: "", values: [{ ref: "A1", value: "10" }, { ref: "B2", value: "20" }] },
    dialog,
    applyTrigger,
  );
  assert.strictEqual(applied, true);
  assert.strictEqual(batchCalls.length, 1, "Apply sends exactly one batch request");
  assert.strictEqual(batchCalls[0].cells.length, 2);
  assert.strictEqual(batchCalls[0].cells[0].ref, "A1");
  assert.strictEqual(batchCalls[0].cells[1].ref, "B2");
  assert.strictEqual(undoCalls.length, 1, "one undo snapshot for the whole scenario");
  assert.strictEqual(undoCalls[0].keys.length, 2);
  assert.strictEqual(grid.cells.get("0,0").value, "10");
  assert.strictEqual(grid.cells.get("1,1").value, "20");
  assert.strictEqual(applyTrigger.disabled, false);
  assert.strictEqual(statuses[statuses.length - 1].isError, false);

  // A refused batch changes zero cells and keeps the entries for a retry.
  sandbox.window.SheetAPI.updateCells = () => Promise.resolve({
    ok: false, success: false, code: "sheet_range_protected", error: "Range is protected",
  });
  const refusedTrigger = { disabled: true };
  const refused = await Scenarios.apply(
    { id: "scenario-1", name: "Base", description: "", values: [{ ref: "A1", value: "999" }] },
    dialog,
    refusedTrigger,
  );
  assert.strictEqual(refused, false);
  assert.strictEqual(grid.cells.get("0,0").value, "10", "refused batch leaves the grid untouched");
  assert.strictEqual(refusedTrigger.disabled, false);
  assert.strictEqual(refusedTrigger.__gbPending.length, 1);
  assert.strictEqual(statuses[statuses.length - 1].isError, true);
  assert.ok(statuses[statuses.length - 1].message.indexOf("protected") >= 0);

  // An unsaved draft stays browser-local and never calls the server.
  const callsBeforeDraft = calls.length;
  sandbox.window.__LOADED_SHEET.id = "current";
  let draftShared = null;
  assert.strictEqual(await Shared.persistEntry(dialog, {
    id: "scenario-draft", name: "Draft", description: "", values: [{ ref: "A1", value: "5" }],
  }, null, {
    onSaved: (_entry, shared) => { draftShared = shared; },
  }), true);
  assert.strictEqual(draftShared, false);
  assert.strictEqual(calls.length, callsBeforeDraft);
  assert.ok(S.state().scenarios.some((entry) => entry.name === "Draft"));

  console.log("issue 4840 sheet scenarios offline: PASS");
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
