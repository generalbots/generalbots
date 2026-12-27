#!/usr/bin/env node
"use strict";
/*
 * #4842 — offline regression for linked chart binding planning, worker
 * preview transport and fallback safety. Run with:
 *   node botui/ui/suite/tests/issue_4842_slides_chart_binding_offline.js
 */

const fs = require("fs");
const path = require("path");
const rules = require(path.join(__dirname, "..", "slides", "slides-chart-binding-rules.js"));
const clientApi = require(path.join(__dirname, "..", "slides", "slides-chart-binding-client.js"));

let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) {
    passed += 1;
    return;
  }
  failures.push(label);
  console.error("FAIL " + label);
}
function chart(id, formula, desired) {
  return {
    chart_id: id,
    workbook_part: "ppt/embeddings/book.xlsx",
    series: [{
      series_index: 0,
      point_ids: [0, 1],
      cached_values: [10, 20],
      desired_values: desired,
      formula: formula
    }]
  };
}
function workbooks(b2, b3) {
  return {
    "ppt/embeddings/book.xlsx": {
      sheets: { Data: { B2: b2, B3: b3, C3: 200 } }
    }
  };
}

const staged = rules.plan([chart("chart1", "Data!$B$2:$B$3", [10, 35])], workbooks(10, 20));
check(staged.status === "staged", "B3 20 -> 35 stages");
check(staged.cache_edits.length === 1 && staged.cache_edits[0].point_id === 1, "cache point 1 staged");
check(staged.cache_edits[0].desired_value === 35, "cache change B3 -> 35");
check(staged.cell_edits.length === 1 && staged.cell_edits[0].sheet === "Data" &&
  staged.cell_edits[0].cell === "B3" && staged.cell_edits[0].expected_value === 20 &&
  staged.cell_edits[0].desired_value === 35, "workbook cell B3 20 -> 35 staged");

const encoded = rules.encodeRequest([chart("chart1", "Data!$B$2:$B$3", [10, 35])], workbooks(10, 20));
check(rules.planText(encoded) === rules.encodeOutcome(staged), "text protocol matches typed plan");
check(rules.planText(encoded) === rules.planText(encoded), "text protocol is deterministic");

const already = rules.plan([chart("chart1", "Data!$B$2:$B$3", [10, 35])], workbooks(10, 35));
check(already.status === "staged" && already.cell_edits.length === 0, "already-requested cell is no-op");
check(already.verified_noops.length === 1 && already.verified_noops[0].cell === "B3" &&
  already.verified_noops[0].value === 35, "verified no-op reported");
check(rules.encodeOutcome(already).indexOf("\nN\t") >= 0, "verified no-op encoded");

check(rules.plan([chart("chart1", "Data!$B$2:$B$3", [10, 20])], workbooks(10, 20)).status === "unchanged",
  "unchanged edit is unchanged");
const conflict = rules.plan([
  chart("chart1", "Data!$B$2:$B$3", [10, 35]),
  chart("chart2", "Data!$B$2:$B$3", [10, 40])
], workbooks(10, 20));
check(conflict.status === "unsupported" && conflict.refusal.kind === "conflict", "shared-cell conflict refused");
const duplicate = rules.plan([
  chart("chart1", "Data!$B$2:$B$3", [10, 35]),
  chart("chart2", "Data!$B$2:$B$3", [10, 35])
], workbooks(10, 20));
check(duplicate.status === "staged" && duplicate.cell_edits.length === 1 &&
  duplicate.cache_edits.length === 2, "equal duplicate assignment deduplicated");
const missing = rules.plan([chart("chart1", "Data!$B$2:$B$3", [10, 35])], {
  "ppt/embeddings/book.xlsx": { sheets: { Data: { B2: 10 } } }
});
check(missing.status === "unsupported" && missing.refusal.kind === "missing_destination", "missing destination refused");
const naming = rules.plan([chart("chart1", "Data!NamedRange", [10, 35])], workbooks(10, 20));
check(naming.status === "unsupported" && naming.refusal.kind === "unsupported_binding", "unsupported name refused");
const mismatch = rules.plan([chart("chart1", "Data!$B$2:$B$3", [10, 35])], workbooks(10, 99));
check(mismatch.status === "unsupported" && mismatch.refusal.kind === "value_mismatch", "workbook mismatch refused");
const parsed = rules.parseFormula("'Bob''s Sheet'!$C$2");
check(parsed.sheet === "Bob's Sheet" && parsed.cells[0] === "C2", "quoted A1 formula parsed");
const pending = rules.preview([chart("chart1", "Data!$B$2:$B$3", [10, 35])], {});
check(pending.status === "pending" && pending.verified === false, "missing embedded values stay pending");

function fakeWorker() {
  return {
    messages: [],
    listeners: {},
    postMessage: function (message) { this.messages.push(message); },
    addEventListener: function (type, fn) { this.listeners[type] = fn; }
  };
}
const worker = fakeWorker();
const client = clientApi.createClient({ worker: worker, revision: 7 });
let called = 0;
const record = client.preview(encoded, 7, function () { called += 1; });
check(worker.messages.length === 1 && worker.messages[0].type === "gb-chart-binding-plan" &&
  worker.messages[0].input === encoded, "worker receives encoded plan request");
check(record.saved === false && record.done === false, "preview starts unsaved");
const response = client.receive({
  type: "gb-chart-binding-response", requestId: record.requestId, revision: 7,
  output: rules.encodeOutcome(staged), saved: true
});
check(response === record && response.source === "worker" && response.saved === false, "worker preview cannot report saved");
check(response.output === rules.encodeOutcome(staged) && called === 1, "worker preview completes once");

const late = client.preview(encoded, 8);
const staleResponse = client.receive({
  type: "gb-chart-binding-response", requestId: record.requestId, revision: 7, output: "staged\n"
});
check(staleResponse === null, "late/unknown response ignored");
const current = client.receive({
  type: "gb-chart-binding-response", requestId: late.requestId, revision: 8, output: "unchanged\n"
});
check(current === late && current.saved === false && current.output === "unchanged\n", "current response accepted");

const disabledWorker = fakeWorker();
const disabledClient = clientApi.createClient({ worker: disabledWorker, revision: 3 });
const pendingRecord = disabledClient.preview(encoded, 3);
disabledClient.disable();
check(pendingRecord.done === true && pendingRecord.source === "fallback" &&
  pendingRecord.saved === false && pendingRecord.input === encoded, "disable falls back preserving input");
check(pendingRecord.output === rules.planText(encoded), "fallback recomputes local preview");
const afterDisable = disabledClient.receive({
  type: "gb-chart-binding-response", requestId: pendingRecord.requestId, revision: 3,
  output: "staged\n", saved: true
});
check(afterDisable === null && pendingRecord.saved === false, "late response after disable cannot claim save");

const freshFallback = clientApi.createClient({ disabled: true }).preview(encoded, 1);
check(freshFallback.source === "fallback" && freshFallback.saved !== true, "workerless fallback is preview only");

const errorWorker = fakeWorker();
const errorClient = clientApi.createClient({ worker: errorWorker, revision: 4 });
const errored = errorClient.preview(encoded, 4);
errorClient.receive({
  type: "gb-chart-binding-error", requestId: errored.requestId, revision: 4, code: "worker-unavailable"
});
check(errored.source === "fallback" && errored.done === true && errored.saved === false &&
  errored.input === encoded && errored.output === rules.planText(encoded), "worker error preserves input");

const workerSource = fs.readFileSync(path.join(__dirname, "..", "slides", "slides-chart-binding-worker.js"), "utf8");
check(workerSource.indexOf("gb_chart_binding_plan") >= 0 && workerSource.indexOf("saved: false") >= 0,
  "worker calls shared wasm export and never saves");
const html = fs.readFileSync(path.join(__dirname, "..", "slides", "slides.html"), "utf8");
check(html.indexOf("slides-chart-binding-rules.js") >= 0 &&
  html.indexOf("slides-chart-binding-client.js") >= 0 &&
  html.indexOf("slides-chart-binding-rules.js") < html.indexOf("82_charts_editor.js"),
  "slides shell loads chart binding modules before editor");

if (failures.length) {
  console.error("#4842 offline checks failed: " + failures.length + " (passed " + passed + ")");
  process.exit(1);
}
console.log("#4842 offline checks passed: " + passed);
