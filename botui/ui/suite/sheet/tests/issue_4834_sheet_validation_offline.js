#!/usr/bin/env node
"use strict";
/*
 * #4834 — offline regression for shared cell-validation rules, worker/client
 * fallback safety, preflight and refusal wiring.
 * Run: node botui/ui/suite/sheet/tests/issue_4834_sheet_validation_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SHEET = path.resolve(__dirname, "..");
const ROOT = path.resolve(SHEET, "../../../..");
const rules = require(path.join(SHEET, "js/sheet-validation-rules.js"));
const clientApi = require(path.join(SHEET, "js/sheet-validation-client.js"));
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

function listRule(allowBlank) {
  return {
    validation_type: "list",
    allowed_values: ["Open", "Closed"],
    list_source: "literal",
    allow_blank: !!allowBlank
  };
}
function numberRule() {
  return {
    validation_type: "number",
    operator: "between",
    value1: "1",
    value2: "10"
  };
}

// --- native parity fixture: Open, Pending, blank policies, 1, 10, 11 ---
assert.strictEqual(rules.evaluateRule(listRule(false), "Open").status, "accepted");
assert.strictEqual(rules.evaluateRule(listRule(false), "Closed").status, "accepted");
const pending = rules.evaluateRule(listRule(false), "Pending", "B2");
assert.strictEqual(pending.status, "rejected");
assert.strictEqual(pending.reason, "not_in_list");
assert.strictEqual(pending.address, "B2");
assert.strictEqual(pending.saved, undefined, "a preview never carries a saved flag");
assert.strictEqual(rules.evaluateRule(listRule(false), "").reason, "blank_not_allowed");
assert.strictEqual(rules.evaluateRule(listRule(true), "").status, "accepted");
assert.strictEqual(rules.evaluateRule(listRule(false), "=A1").status, "unresolved");
assert.strictEqual(rules.evaluateRule(listRule(false), "=A1").reason, "formula_requires_native");
assert.strictEqual(rules.evaluateRule(numberRule(), "1").status, "accepted");
assert.strictEqual(rules.evaluateRule(numberRule(), "10").status, "accepted");
assert.strictEqual(rules.evaluateRule(numberRule(), "11").reason, "out_of_range");
assert.strictEqual(rules.evaluateRule(numberRule(), "NaN").reason, "not_a_number");
assert.strictEqual(rules.evaluateRule(numberRule(), "").reason, "blank_not_allowed");
const formula = rules.evaluateRule(numberRule(), "=5+6");
assert.strictEqual(formula.status, "unresolved");
assert.strictEqual(formula.reason, "formula_requires_native");
const unsupported = rules.evaluateRule({ validation_type: "custom" }, "x");
assert.strictEqual(unsupported.status, "unresolved");
assert.strictEqual(unsupported.reason, "unsupported_rule_kind");
const missingList = rules.evaluateRule({ validation_type: "list" }, "x");
assert.strictEqual(missingList.status, "unresolved");
assert.strictEqual(missingList.reason, "list_unresolved");
const advisory = rules.evaluateRule(Object.assign(listRule(false), { advisory: true }), "Pending");
assert.strictEqual(advisory.status, "rejected");
assert.strictEqual(advisory.advisory, true);
assert.strictEqual(rules.evaluateRule({ validation_type: "number", operator: "between",
  value1: "1", value2: "10", allow_blank: true }, "", "C2").status, "accepted");

// The wasm text codec carries the same fixture values deterministically.
const batch = [
  { address: "B2", value: "Open", rule: listRule(false) },
  { address: "B2", value: "Pending", rule: listRule(false) },
  { address: "C2", value: "10", rule: numberRule() },
  { address: "C2", value: "11", rule: numberRule() }
];
const encoded = rules.encodeBatch(batch);
assert(encoded.startsWith(rules.HEADER + "\n"));
assert.strictEqual(encoded.split("\n").filter(Boolean).length, 5);
assert.strictEqual(encoded, rules.encodeBatch(batch), "encoding is deterministic");
assert.strictEqual(encoded.indexOf("E\tB2\t0\t0\tlist\t\t\tany\t\t\t\tOpen\u001eClosed\ttext\tPending") >= 0, true);
const decoded = rules.decodeBatch([
  rules.HEADER,
  "B2\trejected\tnot_in_list\t0\tInvalid value",
  "C2\taccepted\t\t0\t"
].join("\n"));
assert.strictEqual(decoded.length, 2);
assert.strictEqual(decoded[0].status, "rejected");
assert.strictEqual(decoded[0].reason, "not_in_list");
assert.strictEqual(decoded[1].status, "accepted");

// --- worker client: preview only, late/stale rejected, fallback preserves input ---
function fakeWorker() {
  return {
    messages: [],
    listeners: {},
    postMessage(message) { this.messages.push(message); },
    addEventListener(type, fn) { this.listeners[type] = fn; }
  };
}
const worker = fakeWorker();
const client = clientApi.createClient({ worker, revision: 7 });
let calls = 0;
const record = client.preview(batch, 7, () => { calls += 1; });
assert.strictEqual(worker.messages.length, 1);
assert.strictEqual(worker.messages[0].type, "gb-sheet-validation-evaluate");
assert.strictEqual(worker.messages[0].revision, 7);
assert.strictEqual(record.saved, false);
assert.strictEqual(record.done, false);
const results = rules.evaluateBatch(batch);
const response = client.receive({
  type: "gb-sheet-validation-response", requestId: record.requestId, revision: 7,
  results, saved: true, mode: "wasm"
});
assert.strictEqual(response, record);
assert.strictEqual(response.source, "wasm");
assert.strictEqual(response.saved, false, "worker response cannot report a saved write");
assert.strictEqual(calls, 1);
assert.strictEqual(response.results[1].status, "rejected");

const late = client.preview(batch, 8);
const lateResponse = client.receive({
  type: "gb-sheet-validation-response", requestId: record.requestId, revision: 7, results
});
assert.strictEqual(lateResponse, null, "late/unknown response ignored");
const current = client.receive({
  type: "gb-sheet-validation-response", requestId: late.requestId, revision: 8,
  results: rules.evaluateBatch(batch), saved: false
});
assert.strictEqual(current, late);
assert.strictEqual(current.saved, false);

const pendingRecord = client.preview(batch, 9);
client.disable();
assert.strictEqual(pendingRecord.done, true);
assert.strictEqual(pendingRecord.source, "fallback");
assert.strictEqual(pendingRecord.saved, false);
assert.strictEqual(pendingRecord.input[1].value, "Pending", "fallback preserves user input");
assert.strictEqual(pendingRecord.results[1].status, "rejected");
const afterDisable = client.receive({
  type: "gb-sheet-validation-response", requestId: pendingRecord.requestId, revision: 9,
  results, saved: true
});
assert.strictEqual(afterDisable, null, "late response after disable is ignored");
assert.strictEqual(pendingRecord.saved, false);

const errorWorker = fakeWorker();
const errorClient = clientApi.createClient({ worker: errorWorker, revision: 4 });
const errored = errorClient.preview(batch, 4);
errorClient.receive({
  type: "gb-sheet-validation-error", requestId: errored.requestId, revision: 4,
  code: "worker-unavailable"
});
assert.strictEqual(errored.source, "fallback");
assert.strictEqual(errored.done, true);
assert.strictEqual(errored.saved, false);
assert.strictEqual(errored.input[1].value, "Pending");
assert.strictEqual(errored.results[1].status, "rejected");
const workerless = clientApi.createClient({ disabled: true }).preview(batch, 1);
assert.strictEqual(workerless.source, "fallback");
assert.strictEqual(workerless.saved, false);

// --- preflight from the real worksheet model: invalid batch blocks, no write ---
const notices = [];
const preflightContext = {
  console, Promise, setTimeout, clearTimeout, Date, Math, JSON, Array, Object, String,
  __LOADED_SHEET: {
    id: "sheet-1",
    worksheets: [{
      validations: {
        "1,1": listRule(false),
        "2,1": listRule(false),
        "1,2": numberRule()
      }
    }]
  },
  SheetCore: { wsIndex: () => 0, colName: (c) => String.fromCharCode(65 + c) },
  SheetDefaults: { WORKSHEET_INDEX: 0 },
  sheetNotify: (message, isError) => notices.push({ message, isError })
};
preflightContext.window = preflightContext;
preflightContext.globalThis = preflightContext;
preflightContext.GBSheetValidationRules = rules;
preflightContext.GBSheetValidationClient = clientApi;
preflightContext.SheetVirtualGrid = { cells: new Map(), bodyInner: { querySelector: () => null } };
vm.createContext(preflightContext);
vm.runInContext(read("botui/ui/suite/sheet/js/modules-sheet-advanced/09a_validation_preflight.js"), preflightContext,
  { filename: "09a_validation_preflight.js" });
(async () => {
  const blocked = await preflightContext.SheetValidationPreflight.evaluateBatch([
    { row: 1, col: 1, absolute: false, address: "B2", value: "Open" },
    { row: 1, col: 2, address: "C2", value: "Pending" }
  ]);
  assert.strictEqual(blocked.ok, false);
  assert.strictEqual(blocked.blocked.address, "C2");
  assert.strictEqual(blocked.blocked.result.reason, "not_a_number");
  assert.strictEqual(blocked.saved, false);
  assert(notices.some((entry) => entry.isError && entry.message.includes("C2")));
  const deferred = preflightContext.SheetValidationPreflight.blockedOf(
    [{ row: 1, col: 2, address: "C2" }],
    [{ status: "unresolved", reason: "formula_requires_native", message: "native" }]
  );
  assert.notStrictEqual(deferred, null, "unresolved formulas fail closed in local preflight");
  assert.strictEqual(deferred.result.reason, "formula_requires_native");
  const unresolvedBatch = await preflightContext.SheetValidationPreflight.evaluateBatch([
    { row: 1, col: 2, address: "C2", value: "=5+6" }
  ]);
  assert.strictEqual(unresolvedBatch.ok, false);
  assert.strictEqual(unresolvedBatch.saved, false);
  assert.strictEqual(unresolvedBatch.blocked.address, "C2");
  assert.strictEqual(unresolvedBatch.blocked.result.status, "unresolved");
  assert.strictEqual(unresolvedBatch.blocked.result.reason, "formula_requires_native");
  assert.strictEqual(preflightContext.SheetVirtualGrid.cells.size, 0, "preflight never mutates cells");

  // WASM-facing encoding keeps formulas unresolved even if the WASM build
  // coerces raw formula text; decode restores the canonical outcome.
  const formulaOnly = rules.evaluateBatch([{ address: "C2", value: "=5+6", rule: numberRule() }]);
  assert.strictEqual(formulaOnly[0].status, "unresolved");
  assert.strictEqual(formulaOnly[0].reason, "formula_requires_native");
  const wasmFormula = rules.decodeBatch([
    rules.HEADER,
    "C2\trejected\tnot_a_number\t0\tInvalid value"
  ].join("\n"));
  assert.strictEqual(wasmFormula[0].reason, "not_a_number", "distinct WASM reason still decodes");
  assert.strictEqual(rules.decodeBatch([
    rules.HEADER,
    "C2\tunresolved\tformula_requires_native\t0\tValidation rule cannot be evaluated"
  ].join("\n"))[0].reason, "formula_requires_native");

  // --- source contracts: worker ABI, paste rollback, refusal fields, locales ---
  const workerSource = read("botui/ui/suite/sheet/js/sheet-validation-worker.js");
  assert(workerSource.includes("gb_sheet_validation_eval") && workerSource.includes("saved: false"));
  const html = read("botui/ui/suite/sheet/sheet.html");
  assert(html.indexOf("sheet-validation-rules.js") >= 0 &&
    html.indexOf("sheet-validation-client.js") >= 0 &&
    html.indexOf("09a_validation_preflight.js") >= 0 &&
    html.indexOf("05b_clipboard_paste.js") >= 0);
  assert(html.indexOf("sheet-validation-rules.js") < html.indexOf("07_conditional_render.js"));
  const paste = read("botui/ui/suite/sheet/js/modules-sheet-advanced/05b_clipboard_paste.js");
  assert(paste.includes("SheetValidationPreflight") && paste.includes("snapshots.forEach"));
  assert(read("botui/ui/suite/sheet/js/constants/06_boot.js").includes('msg.msg_type === "cell_refusal"'));
  assert(read("botui/ui/suite/sheet/js/constants/05_sheet_api.js").includes("body.violations"));
  const locales = ["en", "pt-BR", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-CN"];
  for (const locale of locales) {
    const ftl = read("botlib/locales/" + locale + "/sheet-validation.ftl");
    assert(ftl.includes("sheet-validation-refused"), "missing refusal key in " + locale);
  }
  console.log("#4834 offline checks passed");
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
