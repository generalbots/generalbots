#!/usr/bin/env node
"use strict";
/*
 * #4836 — offline regression for Paste Special modes, clipboard HTML/TSV
 * serialization, formula translation, dialog wiring and locale catalogs.
 * Run: node botui/ui/suite/sheet/tests/issue_4836_paste_special_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SHEET = path.resolve(__dirname, "..");
const ROOT = path.resolve(SHEET, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const P = require(path.join(SHEET, "js/sheet-paste-special.js"));

// --- mode parsing: four independent modes plus combinations ---
assert.deepStrictEqual(P.parseMode(""), { mode: "all", contents: "formulas", formats: true });
assert.deepStrictEqual(P.parseMode("all"), { mode: "all", contents: "formulas", formats: true });
assert.deepStrictEqual(P.parseMode("values"), { mode: "values", contents: "values", formats: false });
assert.deepStrictEqual(P.parseMode("formulas"), { mode: "formulas", contents: "formulas", formats: false });
assert.deepStrictEqual(P.parseMode("formats"), { mode: "formats", contents: null, formats: true });
assert.deepStrictEqual(P.parseMode("values+formats"), { mode: "values+formats", contents: "values", formats: true });
assert.deepStrictEqual(P.parseMode("formulas+formats"), { mode: "formulas+formats", contents: "formulas", formats: true });
assert.strictEqual(P.parseMode("mystery"), null);

// --- formula translation: relative refs, anchors, sheets, strings, functions ---
assert.strictEqual(P.translateFormula("=B2*2", 2, 1), "=C4*2");
assert.strictEqual(P.translateFormula("=$B$2+B2", 1, 1), "=$B$2+C3");
assert.strictEqual(P.translateFormula("=SUM(B2:B3)", 1, 0), "=SUM(B3:B4)");
assert.strictEqual(P.translateFormula("=Sheet1!B2+'Bob''s Data'!B2", 1, 1), "=Sheet1!C3+'Bob''s Data'!C3");
assert.strictEqual(P.translateFormula("=\"B2\"&B2", 1, 1), "=\"B2\"&C3");
assert.strictEqual(P.translateFormula("=LOG10(B2)", 1, 1), "=LOG10(C3)");
assert.strictEqual(P.translateFormula("=B2", 0, 0), "=B2");

// --- clipboard serialization keeps all three flavors, not flattened values ---
const source = [
  { row: 1, col: 1, value: "5", formula: "=B1+1", style: { font_weight: "bold", background: "#ff0000" }, format: "0.00" },
  { row: 1, col: 2, value: "plain", formula: null, style: null, format: null }
];
const payload = P.serializeRange(source, { startRow: 1, startCol: 1, endRow: 1, endCol: 2 });
assert.strictEqual(payload.version, 1);
assert.strictEqual(payload.type, "gb-sheet-clipboard");
assert.deepStrictEqual(payload.range, { start_row: 1, start_col: 1, end_row: 1, end_col: 2 });
assert.strictEqual(payload.cells.length, 2);
assert.strictEqual(payload.cells[0].formula, "=B1+1");
assert.strictEqual(payload.cells[0].format, "0.00");
assert.strictEqual(payload.cells[0].style.font_weight, "bold");
assert.strictEqual(payload.tsv, "5\tplain");
assert(payload.html.includes("data-formula=\"=B1+1\""));
assert(payload.html.includes("data-format=\"0.00\""));
assert(payload.html.includes("font-weight:bold"));
assert(payload.html.includes("background-color:#ff0000"));
assert(payload.html.includes(">5</td>"));
assert(payload.html.includes(">plain</td>"));

// TSV quoting round-trips tabs/newlines/quotes; blank trailing rows drop.
assert.deepStrictEqual(P.parseTsv("a\t\"b\tc\"\n\"x\ny\"\tz\n"), [["a", "b\tc"], ["x\ny", "z"]]);
assert.deepStrictEqual(P.parseTsv("\"a\"\"b\"\t1"), [["a\"b", "1"]]);

// --- plans: values drop formulas, formulas keep them, formats only presentation ---
const range = { startRow: 1, startCol: 1, endRow: 1, endCol: 2 };
const valuesPlan = P.buildPlan({
  mode: "values", startRow: 3, startCol: 2, sourceRange: range, sourceCells: source,
  totalRows: 100, totalCols: 26
});
assert.strictEqual(valuesPlan.mode, "values");
assert.strictEqual(valuesPlan.cells.length, 2);
const v0 = valuesPlan.cells[0];
assert.strictEqual(v0.ref, "C4");
assert.strictEqual(v0.hasValue, true);
assert.strictEqual(v0.isFormula, false);
assert.strictEqual(v0.formula, null);
assert.strictEqual(v0.value, "5", "values mode uses the displayed result");
assert.strictEqual(v0.hasFormat, false);
assert.strictEqual(v0.style, null);
assert.strictEqual(v0.format, null, "values mode never copies number formats");
assert.strictEqual(valuesPlan.cells[1].value, "plain");

const formulasPlan = P.buildPlan({
  mode: "formulas", startRow: 4, startCol: 2, sourceRange: range, sourceCells: source,
  totalRows: 100, totalCols: 26
});
const f0 = formulasPlan.cells[0];
assert.strictEqual(f0.ref, "C5");
assert.strictEqual(f0.isFormula, true);
assert.strictEqual(f0.formula, "=C4+1", "relative refs translate by paste offset");
assert.strictEqual(f0.hasFormat, false);
assert.strictEqual(f0.style, null);
assert.strictEqual(formulasPlan.cells[1].value, "plain", "constants still paste in formulas mode");
assert.strictEqual(formulasPlan.cells[1].isFormula, false);

const formatsPlan = P.buildPlan({
  mode: "formats", startRow: 1, startCol: 1, sourceRange: range, sourceCells: source,
  totalRows: 100, totalCols: 26
});
const t0 = formatsPlan.cells[0];
assert.strictEqual(t0.hasValue, false, "formats mode never writes values");
assert.strictEqual(t0.value, "");
assert.strictEqual(t0.isFormula, false);
assert.strictEqual(t0.formula, null);
assert.strictEqual(t0.hasFormat, true);
assert.strictEqual(t0.style.font_weight, "bold");
assert.strictEqual(t0.format, "0.00");
assert.strictEqual(formatsPlan.cells[1].hasFormat, true);
assert.strictEqual(formatsPlan.cells[1].style, null);

const allPlan = P.buildPlan({
  mode: "all", startRow: 1, startCol: 1, sourceRange: range, sourceCells: source,
  totalRows: 100, totalCols: 26
});
assert.strictEqual(allPlan.cells[0].hasValue, true);
assert.strictEqual(allPlan.cells[0].formula, "=B1+1");
assert.strictEqual(allPlan.cells[0].hasFormat, true);
assert.strictEqual(allPlan.cells[0].style.background, "#ff0000");

// Values + formats is a combination; protected destinations are skipped.
const combo = P.buildPlan({
  mode: "values+formats", startRow: 1, startCol: 1, sourceRange: range, sourceCells: source,
  totalRows: 100, totalCols: 26, protectedRef: (ref) => ref === "B2"
});
assert.strictEqual(combo.mode, "values+formats");
assert.strictEqual(combo.cells.length, 1);
assert.strictEqual(combo.cells[0].ref, "C2");
assert.deepStrictEqual(combo.skipped, ["B2"]);
assert.strictEqual(combo.cells[0].value, "plain");
assert.strictEqual(combo.cells[0].hasFormat, true);

// Plain-text clipboard fallback reads formulas as formulas and values as values.
const tsvCells = P.fromTsv("=B1+1\tplain", 0, 0);
assert.strictEqual(tsvCells[0].formula, "=B1+1");
assert.strictEqual(tsvCells[0].value, "");
const textFormula = P.buildPlan({
  mode: "formulas", startRow: 2, startCol: 2, sourceCells: tsvCells, totalRows: 100, totalCols: 26
});
assert.strictEqual(textFormula.cells[0].formula, "=D3+1");
const textValues = P.buildPlan({
  mode: "values", startRow: 2, startCol: 2, sourceCells: tsvCells, totalRows: 100, totalCols: 26
});
assert.strictEqual(textValues.cells[0].isFormula, false);
assert.strictEqual(textValues.cells[0].value, "", "values mode does not retrieve a formula without a cached value");

// --- shipped UI/module source contracts ---
const html = read("botui/ui/suite/sheet/sheet.html");
assert(html.includes("sheet-paste-special.js"));
assert(html.includes("05c_paste_special.js"));
assert(html.includes("id=\"sheetPasteSpecialBtn\""));
assert(html.indexOf("sheet-paste-special.js") < html.indexOf("05_clipboard.js"));
assert(html.indexOf("05b_clipboard_paste.js") < html.indexOf("05c_paste_special.js"));

const clipboard = read("botui/ui/suite/sheet/js/modules-sheet-advanced/05_clipboard.js");
assert(clipboard.includes("__gbClipboardPayload"));
assert(clipboard.includes("writeClipboardFlavors"));
assert(clipboard.includes("text/html"));
assert(clipboard.includes("e.altKey || e.shiftKey"));
assert(clipboard.includes("SheetPasteSpecial"));
const paste = read("botui/ui/suite/sheet/js/modules-sheet-advanced/05b_clipboard_paste.js");
assert(paste.includes("SheetValidationPreflight") && paste.includes("snapshots.forEach"),
  "normal paste preflight/rollback from #4834 stays intact");
const dialog = read("botui/ui/suite/sheet/js/modules-sheet-advanced/05c_paste_special.js");
assert(dialog.includes("sheet-paste-special-title"));
assert(dialog.includes("data-paste-mode"));
assert(dialog.includes("mode: \"all\"") || dialog.includes('["all"'));
assert(dialog.includes("/api/sheet/paste"));
assert(dialog.includes("sheet-paste-special-no-formats"));
assert(dialog.includes("SheetValidationPreflight") || dialog.includes("/api/sheet/paste"),
  "paste special goes through server/paste validation");

const rustPaste = read("botserver/crates/botsheet/src/handlers/paste.rs");
assert(rustPaste.includes("PasteContents::ValuesOnly"));
assert(rustPaste.includes("PasteContents::FormulasOrValues"));
assert(rustPaste.includes("formats_only"));
assert(rustPaste.includes("Unsupported paste mode"));
const rustHtml = read("botserver/crates/botsheet/src/handlers/paste_html.rs");
assert(rustHtml.includes("data-formula"));
assert(rustHtml.includes("data-format"));
assert(rustHtml.includes("mso-number-format"));
assert(rustHtml.includes("font-weight"));
assert(!rustHtml.includes("border: Some(s.to_string())"), "raw CSS is no longer shoved into border");

// --- dialog smoke: modes render, labels and aria wiring exist ---
const context = {
  console, Promise, Date, Math, JSON, Array, Object, String, Number, RegExp, Error,
  setTimeout, clearTimeout,
  document: undefined,
  navigator: {},
  __gbClipboardPayload: payload,
  __gbClipboard: payload.tsv,
  GBSheetPasteSpecial: P,
  SheetCore: { colName: P.colName, currentSheetId: () => "sheet-4836", wsIndex: () => 0 },
  SheetAdvanced: { getSelection: () => ({ startRow: 1, startCol: 1, endRow: 1, endCol: 1 }) },
  SheetVirtualGrid: { cells: new Map(), totalRows: 100, totalCols: 26 },
  SheetDefaults: { WORKSHEET_INDEX: 0 },
};
context.window = context;
context.globalThis = context;
vm.createContext(context);
vm.runInContext(read("botui/ui/suite/sheet/js/sheet-paste-host.js"), context,
  { filename: "sheet-paste-host.js" });
vm.runInContext(read("botui/ui/suite/sheet/js/sheet-paste-apply.js"), context,
  { filename: "sheet-paste-apply.js" });
vm.runInContext(dialog, context, { filename: "05c_paste_special.js" });
assert(context.SheetPasteSpecial && typeof context.SheetPasteSpecial.open === "function");
assert(typeof context.SheetPasteSpecial.readClipboard === "function");
assert(context.SheetPasteSpecial.readClipboard.toString().includes("payload"));

// --- shared Rust mirror / codec / worker / client parity (#4836) ---
const planApi = require(path.join(SHEET, "js/sheet-paste-plan.js"));
const codec = require(path.join(SHEET, "js/sheet-paste-codec.js"));
const pasteClient = require(path.join(SHEET, "js/sheet-paste-client.js"));
const fixture = JSON.parse(read("botserver/crates/botsheet-core/paste-wasm/fixtures/issue_4836_paste_special.json"));
for (const sample of fixture.decoder) {
  assert.deepStrictEqual(planApi.decodeText(sample.text), sample.rows);
  const decoded = codec.decodeDecodeResponseText(codec.encodeDecodeResponse({ status: "ok", rows: planApi.decodeText(sample.text) }));
  assert.deepStrictEqual(decoded.rows, sample.rows);
  const processed = codec.decodeDecodeResponseText(codec.processPasteText(codec.encodeDecodeRequest(sample.text)));
  assert.deepStrictEqual(processed.rows, sample.rows);
}
for (const mode of ["values", "formulas", "formats", "all"]) {
  const request = planApi.buildPlanRequest(Object.assign({}, fixture.plan, { mode }));
  const plan = planApi.planRectangularPaste(request);
  const cell = plan.cells[0];
  assert.strictEqual(cell.address, "B2");
  const expected = fixture.expected[mode] || {
    address: "B2",
    value: { action: "replace", value: "10" },
    formula: { action: "replace", value: "=A2*2" },
    style: { action: "keep", value: "" }
  };
  assert.deepStrictEqual(cell.value, expected.value);
  assert.deepStrictEqual(cell.formula, expected.formula);
  assert.deepStrictEqual(cell.style, expected.style);
  const encoded = codec.encodePlanRequest(request);
  const roundTrip = codec.decodePlanResponseText(codec.processPasteText(encoded));
  assert.strictEqual(roundTrip.status, "ok");
  assert.strictEqual(roundTrip.plan.mode, mode);
  assert.deepStrictEqual(roundTrip.plan.cells[0], cell);
  assert.strictEqual(codec.encodePlanResponse(roundTrip), codec.processPasteText(encoded));
}
assert.deepStrictEqual(planApi.fields("formulas"), { value: true, formula: true, style: false });
assert.deepStrictEqual(planApi.fields("values+formats"), { value: true, formula: false, style: true });
assert.strictEqual(planApi.parseMode("values+formats"), "values+formats");
assert.strictEqual(planApi.parseMode("formulas+formats"), "formulas+formats");
const comboRequest = planApi.buildPlanRequest(Object.assign({}, fixture.plan, { mode: "values+formats" }));
const comboPlan = planApi.planPaste(comboRequest).plan;
assert.strictEqual(comboPlan.mode, "values+formats");
assert.strictEqual(comboPlan.cells[0].formula.action, "clear");
assert.strictEqual(comboPlan.cells[0].style.action, "replace");
assert.strictEqual(planApi.translateFormula("=SUM(A1:$B$2)", 1, 1), "=SUM(B2:$B$2)");
assert.strictEqual(planApi.planPaste(planApi.buildPlanRequest(Object.assign({}, fixture.plan, { mode: "mystery" }))).code, "unknown-mode");
assert.strictEqual(planApi.planPaste(planApi.buildPlanRequest(Object.assign({}, fixture.plan, { rows: 101, cols: 100, cells: [] }))).code, "over-budget");
assert.strictEqual(codec.decodePlanResponseText(codec.processPasteText(codec.encodePlanRequest(Object.assign({}, fixture.plan, { mode: "mystery" })))).code, "unknown-mode");

// client fallback keeps proposed input, saved:false; fake worker receives plan.
const fallbackClient = pasteClient.createClient({ disabled: true });
let doneCalls = 0;
const fallbackRecord = fallbackClient.plan(Object.assign({}, fixture.plan, { mode: "values" }), 2, () => { doneCalls += 1; });
assert.strictEqual(fallbackRecord.done, true);
assert.strictEqual(fallbackRecord.saved, false);
assert.strictEqual(fallbackRecord.source, "fallback");
assert.strictEqual(fallbackRecord.ok, true);
assert.strictEqual(fallbackRecord.outcome.plan.cells[0].formula.action, "clear");
assert.strictEqual(doneCalls, 1);

function fakeWorker() {
  return {
    messages: [],
    listeners: {},
    postMessage(message) { this.messages.push(message); },
    addEventListener(type, fn) { this.listeners[type] = fn; }
  };
}
const fake = fakeWorker();
const workerClient = pasteClient.createClient({ worker: fake, revision: 5 });
const liveRecord = workerClient.plan(Object.assign({}, fixture.plan, { mode: "formats" }), 5);
assert.strictEqual(fake.messages.length, 1);
assert.strictEqual(liveRecord.saved, false);
assert.strictEqual(liveRecord.done, false);
const workerReply = codec.processPasteText(fake.messages[0].requestText);
const received = workerClient.receive({
  type: "gb-sheet-paste-response", requestId: liveRecord.requestId, revision: 5,
  protocolText: workerReply, mode: "wasm", saved: true
});
assert.strictEqual(received, liveRecord);
assert.strictEqual(liveRecord.done, true);
assert.strictEqual(liveRecord.saved, false, "worker reply can never claim a save");
assert.strictEqual(liveRecord.source, "wasm");
assert.strictEqual(liveRecord.outcome.plan.cells[0].style.action, "replace");
const staleRecord = workerClient.plan(Object.assign({}, fixture.plan, { mode: "all" }), 6);
assert.strictEqual(workerClient.receive({
  type: "gb-sheet-paste-response", requestId: staleRecord.requestId, revision: 5,
  protocolText: workerReply, mode: "wasm"
}), null);
assert.strictEqual(staleRecord.done, false, "stale reply is discarded");
assert.strictEqual(staleRecord.stale, true);
const errorRecord = workerClient.plan(Object.assign({}, fixture.plan, { mode: "all" }), 6);
assert.strictEqual(workerClient.receive({
  type: "gb-sheet-paste-error", requestId: errorRecord.requestId, revision: 6,
  code: "worker-unavailable"
}), errorRecord);
assert.strictEqual(errorRecord.done, true);
assert.strictEqual(errorRecord.source, "fallback");
assert.strictEqual(errorRecord.saved, false);
assert.strictEqual(errorRecord.ok, true);

// createWorker actually constructs a Worker when Worker + workerUrl exist.
const previousWorker = globalThis.Worker;
const created = [];
globalThis.Worker = function (url) {
  this.url = url;
  this.messages = [];
  this.listeners = {};
  this.postMessage = function (message) { this.messages.push(message); };
  this.addEventListener = function (type, fn) { this.listeners[type] = fn; };
  created.push(this);
};
try {
  const auto = pasteClient.createWorker();
  assert(auto.worker && !auto.disabled);
  assert.strictEqual(auto.worker.url, "/suite/sheet/js/sheet-paste-worker.js");
  assert.strictEqual(created.length, 1);
} finally {
  if (previousWorker === undefined) delete globalThis.Worker;
  else globalThis.Worker = previousWorker;
}

// shipped worker: importScripts absent -> mirror fallback, saved:false, cancel.
const workerContext = {
  console, Promise, Date, Math, JSON, Array, Object, String, Number, isFinite, RegExp,
  Uint8Array, TextEncoder, TextDecoder,
  GBSheetPastePlan: planApi,
  GBSheetPasteCodec: codec,
  posted: [],
  postMessage(message) { workerContext.posted.push(message); }
};
workerContext.self = workerContext;
workerContext.globalThis = workerContext;
vm.createContext(workerContext);
const workerSource = read("botui/ui/suite/sheet/js/sheet-paste-worker.js");
assert(workerSource.includes("saved: false"));
vm.runInContext(workerSource, workerContext, { filename: "sheet-paste-worker.js" });
workerContext.onmessage({ data: { type: "gb-sheet-paste-init", requestId: "init-4836" } });
Promise.resolve().then(() => {
  assert.strictEqual(workerContext.posted[0].type, "gb-sheet-paste-init-ok");
  assert.strictEqual(workerContext.posted[0].mode, "plan");
  assert.strictEqual(workerContext.posted[0].saved, false);
  workerContext.onmessage({
    data: {
      type: "gb-sheet-paste-eval", requestId: "eval-4836", revision: 1,
      requestText: codec.encodePlanRequest(Object.assign({}, fixture.plan, { mode: "formulas" }))
    }
  });
  const reply = workerContext.posted.find((message) => message.requestId === "eval-4836");
  assert.ok(reply);
  assert.strictEqual(reply.type, "gb-sheet-paste-response");
  assert.strictEqual(reply.saved, false);
  assert.strictEqual(reply.mode, "plan");
  const outcome = codec.decodePlanResponseText(reply.protocolText);
  assert.strictEqual(outcome.status, "ok");
  assert.strictEqual(outcome.plan.cells[0].style.action, "keep");
  workerContext.onmessage({ data: { type: "gb-sheet-paste-cancel", requestId: "cancel-4836" } });
  const before = workerContext.posted.length;
  workerContext.onmessage({
    data: {
      type: "gb-sheet-paste-eval", requestId: "cancel-4836", revision: 2,
      requestText: codec.encodeDecodeRequest("a\tb")
    }
  });
  assert.strictEqual(workerContext.posted.length, before, "cancelled evaluation produces no reply");
  workerContext.onmessage({ data: { type: "gb-sheet-paste-eval", requestId: "bad", revision: 1, requestText: "nope" } });
  const failed = workerContext.posted.find((message) => message.requestId === "bad");
  assert.ok(failed && failed.type === "gb-sheet-paste-error" && failed.saved === false);
  return checkFinalSources();
}).catch((error) => { console.error(error); process.exit(1); });

function checkFinalSources() {
  const sheetHtml = read("botui/ui/suite/sheet/sheet.html");
  assert(sheetHtml.includes("/suite/js/tabular-text.js"));
  assert(sheetHtml.includes("sheet-paste-plan.js"));
  assert(sheetHtml.includes("sheet-paste-codec.js"));
  assert(sheetHtml.includes("sheet-paste-client.js"));
  assert(sheetHtml.includes("sheet-paste-host.js"));
  assert(sheetHtml.includes("sheet-paste-apply.js"));
  assert(sheetHtml.indexOf("sheet-paste-host.js") < sheetHtml.indexOf("05c_paste_special.js"));
  assert(sheetHtml.indexOf("sheet-paste-apply.js") < sheetHtml.indexOf("05c_paste_special.js"));
  assert(sheetHtml.indexOf("tabular-text.js") < sheetHtml.indexOf("sheet-paste-plan.js"));
  assert(sheetHtml.indexOf("sheet-paste-client.js") < sheetHtml.indexOf("05c_paste_special.js"));
  const preview = read("botui/ui/suite/sheet/js/modules-sheet-advanced/05c_paste_special.js");
  assert(preview.includes("GBSheetPasteClient") && preview.includes("renderPlanPreview"));
  assert(read("botserver/crates/botsheet-core/src/paste_plan.rs").includes("Formulas"));
  assert(read("botserver/crates/botsheet-core/src/paste_plan_tests.rs").includes("PasteMode::Formulas"));
  assert(read("botserver/crates/botsheet-core/paste-wasm/src/lib.rs").includes("gb_sheet_paste_eval"));
  const smoke = read("botserver/crates/botsheet-core/paste-wasm/scripts/wasm_runtime_smoke.js");
  assert(smoke.includes("gb_sheet_paste_protocol_version") && smoke.includes("unknown-mode"));
  return checkLocales();
}

function checkLocales() {
// --- all ten locale catalogs carry every key and placeholder variable ---
const required = [
  "sheet-paste-special-title", "sheet-paste-special-hint", "sheet-paste-special-ready",
  "sheet-paste-special-preview",
  "sheet-paste-all", "sheet-paste-all-hint", "sheet-paste-values", "sheet-paste-values-hint",
  "sheet-paste-formulas", "sheet-paste-formulas-hint", "sheet-paste-formats",
  "sheet-paste-formats-hint", "sheet-paste-special-cancel", "sheet-paste-special-apply",
  "sheet-paste-special-applying", "sheet-paste-special-applied",
  "sheet-paste-special-refused", "sheet-paste-special-failed",
  "sheet-paste-special-empty", "sheet-paste-special-no-formats"
];
const locales = ["en", "pt-BR", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-CN"];
for (const locale of locales) {
  const ftl = read("botlib/locales/" + locale + "/sheet-paste-special.ftl");
  for (const key of required) {
    assert(new RegExp("^" + key.replace(/-/g, "\\-") + "\\s*=", "m").test(ftl),
      "missing " + key + " in " + locale);
  }
  assert(ftl.includes("$range") && ftl.includes("$count") && ftl.includes("$message"),
    "placeholders mirrored in " + locale);
}
const book = read("botbook/src/07-user-interface/apps/sheet.md");
assert(book.includes("Paste Special (values, formulas, formats)"));
assert(book.includes("Ctrl+Alt+V"));
assert(!/\|\s*`Ctrl\+Alt\+V`\s*\|\s*Paste Special\s*\|\s*\n\s*\|\s*`Alt\+Enter`/.test(book),
  "Ctrl+Alt+V is documented as implemented, not planned");
const apiDoc = read("botbook/src/08-rest-api-tools/sheets-api.md");
assert(apiDoc.includes('"formulas"') && apiDoc.includes("values+formats"));
console.log("#4836 offline checks passed");
}
