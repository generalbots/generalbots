#!/usr/bin/env node
"use strict";
/*
 * #4838 — offline preview bridge/engine wiring and shipped source contracts
 * for the typed pivot-cache worker/WASM path.
 * Run: node botui/ui/suite/sheet/tests/issue_4838_pivot_preview_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SHEET = path.resolve(__dirname, "..");
const ROOT = path.resolve(SHEET, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const plain = (value) => JSON.parse(JSON.stringify(value));
const planner = require(path.join(SHEET, "js/pivot-cache-plan.js"));

const v = {
  text: (value) => ({ kind: "text", value }),
  num: (value) => ({ kind: "number", value })
};

// --- preview bridge + engine consume the shared cache plan ---
async function testPreviewBridge() {
  const context = {
    console, Map, Set, Math, JSON, Array, Object, String, Number, isFinite,
    RegExp, Promise, setTimeout, clearTimeout, Intl, Date, Error
  };
  context.window = context;
  context.globalThis = context;
  vm.createContext(context);
  for (const name of [
    "22a_pivot_fields.js", "22a2_pivot_estimate.js", "22b_pivot_engine.js",
    "22b2_pivot_plan_preview.js"
  ]) {
    vm.runInContext(
      read("botui/ui/suite/sheet/js/modules-sheet-advanced/" + name),
      context, { filename: name });
  }
  context.GBSheetPivotPlan = planner;
  // Re-run the bridge after exposing the planner global.
  vm.runInContext(
    read("botui/ui/suite/sheet/js/modules-sheet-advanced/22b2_pivot_plan_preview.js"),
    context, { filename: "22b2_pivot_plan_preview.js" });

  const ws = {
    name: "Data",
    data: {
      "0,0": { value: "Code" }, "0,1": { value: "Amount" },
      "1,0": { value: "001", typed: { t: "text", v: "001" } },
      "1,1": { value: "10", typed: { t: "number", v: 10 } },
      "2,0": { value: "1", typed: { t: "text", v: "1" } },
      "2,1": { value: "20", typed: { t: "number", v: 20 } },
      "3,0": { value: "001", typed: { t: "text", v: "001" } },
      "3,1": { value: "5", typed: { t: "number", v: 5 } }
    }
  };
  const F = context.SheetPivotFields;
  const bounds = F.parseRange("A1:B4");
  const request = context.SheetPivotPlanPreview.buildRequest(ws, bounds);
  assert.strictEqual(request.columns, 2);
  assert.strictEqual(request.rows.length, 3, "complete range, not a partial viewport");
  assert.deepStrictEqual(plain(request.rows[0]), [v.text("001"), v.num(10)]);
  assert.strictEqual(context.SheetPivotPlanPreview.buildRequest(ws, F.parseRange("A1:A5002")), null,
    "over-budget range defers to service");

  const record = await context.SheetPivotPlanPreview.preview(ws, bounds, 1);
  assert.strictEqual(record.done, true);
  assert.strictEqual(record.saved, false);
  assert.strictEqual(record.source, "fallback");
  assert.deepStrictEqual(plain(record.input), plain(request));
  assert.strictEqual(record.outcome.ok, true);
  assert.deepStrictEqual(plain(record.plan.fields[0].sharedItems), [v.text("001"), v.text("1")]);
  assert.deepStrictEqual(plain(record.plan.records.map((row) => row.cells)), [[0, 0], [1, 1], [0, 2]]);

  const deferred = await context.SheetPivotPlanPreview.preview(ws, F.parseRange("A1:A5002"), 2);
  assert.strictEqual(deferred.source, "service");
  assert.strictEqual(deferred.deferred, true);
  assert.strictEqual(deferred.saved, false);
  assert.strictEqual(deferred.plan, null);

  const fields = F.extractFields(ws, bounds);
  const definition = F.normalizeDefinition({
    rows: [{ fieldId: "col:0", field: "Code" }],
    cols: [],
    values: [{ fieldId: "col:1", field: "Amount", agg: "SUM" }],
    filters: []
  }, fields);
  const result = context.SheetPivotModel.computeSync(ws, bounds, definition, {
    fields, definition, cachePlan: record.plan, planSource: record.source
  });
  assert.strictEqual(result.ok, true);
  assert.strictEqual(result.cachePlanApplied, true);
  assert.strictEqual(result.planSource, "fallback");
  assert.strictEqual(result.meta.accepted, 3);
  assert.strictEqual(result.rowTotals['["text","001"]'], 15);
  assert.strictEqual(result.rowTotals['["text","1"]'], 20);
  assert.strictEqual(result.grandTotal, 35);

  // Blank source rows are skipped by the cache record planner but must not
  // shift later records onto the wrong worksheet rows.
  const wsBlank = {
    name: "Data",
    data: {
      "0,0": { value: "Code" }, "0,1": { value: "Amount" },
      "1,0": { value: "001", typed: { t: "text", v: "001" } },
      "1,1": { value: "10", typed: { t: "number", v: 10 } },
      "3,0": { value: "1", typed: { t: "text", v: "1" } },
      "3,1": { value: "20", typed: { t: "number", v: 20 } },
      "4,0": { value: "001", typed: { t: "text", v: "001" } },
      "4,1": { value: "5", typed: { t: "number", v: 5 } }
    }
  };
  const blankBounds = F.parseRange("A1:B5");
  const blankRecord = await context.SheetPivotPlanPreview.preview(wsBlank, blankBounds, 3);
  assert.deepStrictEqual(plain(blankRecord.plan.recordByRow), [0, null, 1, 2]);
  const blankFields = F.extractFields(wsBlank, blankBounds);
  const blankDefinition = F.normalizeDefinition({
    rows: [{ fieldId: "col:0", field: "Code" }],
    cols: [],
    values: [{ fieldId: "col:1", field: "Amount", agg: "SUM" }],
    filters: []
  }, blankFields);
  const blankResult = context.SheetPivotModel.computeSync(wsBlank, blankBounds, blankDefinition, {
    fields: blankFields, definition: blankDefinition, cachePlan: blankRecord.plan, planSource: "fallback"
  });
  assert.strictEqual(blankResult.meta.accepted, 4);
  assert.strictEqual(blankResult.rowTotals['["text","001"]'], 15);
  assert.strictEqual(blankResult.rowTotals['["text","1"]'], 20);
  assert.strictEqual(blankResult.grandTotal, 35);
  const planWithoutMap = plain(blankRecord.plan);
  delete planWithoutMap.recordByRow;
  const mappedResult = context.SheetPivotModel.computeSync(wsBlank, blankBounds, blankDefinition, {
    fields: blankFields, definition: blankDefinition, cachePlan: planWithoutMap, planSource: "fallback"
  });
  assert.strictEqual(mappedResult.rowTotals['["text","001"]'], 15);
  assert.strictEqual(mappedResult.rowTotals['["text","1"]'], 20);
  assert.strictEqual(mappedResult.grandTotal, 35);

  // Superseding a pending preview cancels the old record, settles it as stale
  // with saved:false, and applies only the current response.
  const sent = [];
  const fakeClient = {
    disabled: false,
    plan(request, revision, onDone) {
      const rec = {
        requestId: "fake-" + revision, kind: "plan", revision: revision,
        input: request, request: request, outcome: null, plan: null,
        source: "", done: false, saved: false, stale: false, error: null, onDone: onDone
      };
      sent.push(rec);
      return rec;
    },
    cancel(rec) { rec.cancelled = true; return true; },
    disable() { this.disabled = true; },
    reset() {},
    init() { return Promise.resolve("plan"); }
  };
  context.GBSheetPivotClient = { createWorker() { return fakeClient; } };
  const state = { previewSeq: 4, planRecord: null, cachePlan: null, planSource: "" };
  const token1 = { cancelled: false };
  const firstRun = context.SheetPivotPlanPreview.run(ws, bounds, 4, token1, state);
  state.previewSeq = 5;
  const token2 = { cancelled: false };
  const secondRun = context.SheetPivotPlanPreview.run(ws, bounds, 5, token2, state);
  assert.strictEqual(await firstRun, null);
  assert.strictEqual(sent[0].cancelled, true);
  assert.strictEqual(sent[0].stale, true);
  assert.strictEqual(sent[0].saved, false);
  assert.strictEqual(state.cachePlan, null, "superseded preview cannot apply its plan");
  const current = sent[1];
  current.outcome = { ok: true, plan: plain(blankRecord.plan) };
  current.plan = current.outcome.plan;
  current.done = true;
  current.source = "worker";
  current.saved = true;
  current.onDone(current);
  await secondRun;
  assert.strictEqual(state.planRecord, current);
  assert.strictEqual(current.saved, false, "worker response cannot report a saved edit");
  assert.strictEqual(state.planSource, "worker");
  assert.deepStrictEqual(plain(state.cachePlan.recordByRow), [0, 1, 2]);
}

async function testSourceContracts() {
  const html = read("botui/ui/suite/sheet/sheet.html");
  assert(html.includes('name="gb-pivot-cache-wasm-url"'));
  assert(html.includes("GB_SHEET_PIVOT_WASM_URL"));
  assert(html.indexOf("pivot-cache-values.js") >= 0);
  assert(html.indexOf("pivot-cache-plan.js") >= 0);
  assert(html.indexOf("pivot-cache-values.js") < html.indexOf("pivot-cache-plan.js"));
  assert(html.indexOf("pivot-cache-client.js") >= 0);
  assert(html.indexOf("pivot-cache-plan.js") < html.indexOf("pivot-cache-client.js"));
  assert(html.indexOf("pivot-cache-client.js") <
    html.indexOf("22b2_pivot_plan_preview.js"));
  assert(html.indexOf("22b2_pivot_plan_preview.js") <
    html.indexOf("22c_pivot_dialog.js"));
  const dialog = read("botui/ui/suite/sheet/js/modules-sheet-advanced/22c_pivot_dialog.js");
  assert(dialog.includes("SheetPivotPlanPreview"));
  assert(dialog.includes("function cancelPreview(modal)"));
  assert(dialog.includes("SheetPivotPlanPreview.cancel(state)"));
  assert(dialog.includes("SheetPivotPlanPreview.run"));
  assert(dialog.includes("SheetPivotPlanPreview.mark"));
  assert(dialog.includes("cachePlan: state.cachePlan"));
  const engine = read("botui/ui/suite/sheet/js/modules-sheet-advanced/22b_pivot_engine.js");
  assert(engine.includes("function sourceCell(r, c)"));
  assert(engine.includes("cachePlanApplied"));
  const clientSource = read("botui/ui/suite/sheet/js/pivot-cache-client.js");
  assert(clientSource.includes("saved: false"));
  assert(clientSource.includes("never reports a saved edit"));
  assert(clientSource.includes("pivot-cache-worker.js"));
  const bridge = read("botui/ui/suite/sheet/js/modules-sheet-advanced/22b2_pivot_plan_preview.js");
  assert(bridge.includes("COMPLETE loaded source range"));
  assert(bridge.includes("worker-budget"));
  assert(bridge.includes("saved: false"));
  assert(bridge.includes("data-pivot-plan-source"));
  assert(bridge.includes("data-pivot-plan-saved"));
  assert(bridge.includes("record.saved = false"));
  const wasmLib = read("botserver/crates/botsheet-core/pivot-wasm/src/lib.rs");
  assert(wasmLib.includes("gb_sheet_pivot_eval"));
  assert(wasmLib.includes("gb_sheet_pivot_protocol_version"));
  assert(wasmLib.includes("pivot_cache_codec"));
  const codec = read("botserver/crates/botsheet-core/src/pivot_cache_codec.rs");
  assert(codec.includes("plan_pivot_items"));
  assert(codec.includes("process_pivot_text"));
  const workflow = read(".github/workflows/botooxml-wasm-artifact.yml");
  assert(workflow.includes("botsheet-core/pivot-wasm/Cargo.toml"));
  assert(workflow.includes("sheet-pivot.wasm"));
  const inventory = read("security/audit/dependency-inventory.json");
  assert(inventory.includes("botserver/crates/botsheet-core/pivot-wasm/Cargo.toml"));
  const smoke = read("botserver/crates/botsheet-core/pivot-wasm/scripts/wasm_runtime_smoke.js");
  assert(smoke.includes("gb_sheet_pivot_eval"));
  assert(smoke.includes("unresolved-item-index"));
  assert(smoke.includes("issue_4838_pivot_cache.json"));
  const refresh = read("botserver/crates/botsheet/src/storage/xlsx_pivot_refresh.rs");
  assert(refresh.includes("cannot be verified offline"));
  assert(refresh.includes("refusing to preserve a stale cache"));
  const refreshTests = read("botserver/crates/botsheet/src/storage/xlsx_pivot_refresh_tests.rs");
  assert(refreshTests.includes("external_or_missing_pivot_source_is_refused_instead_of_left_stale"));
}


(async function main() {
  await testPreviewBridge();
  await testSourceContracts();
  console.log("#4838 preview/source offline checks passed");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
