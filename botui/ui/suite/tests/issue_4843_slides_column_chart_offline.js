#!/usr/bin/env node
"use strict";
/*
 * #4843 — offline regression for the shared column chart builder, worker
 * transport/fallback safety, embedded chart bindings and model-backed insert.
 * Run with:
 *   node botui/ui/suite/tests/issue_4843_slides_column_chart_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const SUITE = path.join(__dirname, "..");
const rules = require(path.join(SUITE, "slides", "slides-column-chart-rules.js"));
const clientApi = require(path.join(SUITE, "slides", "slides-column-chart-client.js"));

let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}
function fixture(values, type) {
  return {
    chart_type: type || "column",
    title: "",
    categories: ["May", "June"],
    series: [{ name: "Units", values: values || [3, 8] }],
    geometry: { x: 80, y: 90, width: 460, height: 260, rotation: 0 }
  };
}
function fakeWorker() {
  return {
    messages: [],
    listeners: {},
    postMessage: function (message) { this.messages.push(message); },
    addEventListener: function (type, fn) { this.listeners[type] = fn; }
  };
}

const built = rules.build(fixture([3, 8]));
check(built.ok === true, "May/June Units [3,8] builds");
check(built.plan.category_formula === "Sheet1!$A$2:$A$3", "category formula addresses A2:A3");
check(built.plan.series[0].value_formula === "Sheet1!$B$2:$B$3", "value formula addresses B2:B3");
check(JSON.stringify(built.plan.categories.map(c => c.cell)) === JSON.stringify(["A2", "A3"]),
  "categories bind to ordered A2/A3 cells");
check(JSON.stringify(built.plan.series[0].value_cells) === JSON.stringify(["B2", "B3"]),
  "series values bind to ordered B2/B3 cells");
check(built.plan.series[0].name_cell === "B1", "series name binds to B1");
check(built.plan.bounds.x_emu === 1016000 && built.plan.bounds.width_emu === 5842000,
  "px bounds convert to EMU identically");
check(built.plan.used_range === "A1:B3", "used range covers headers and data");

const encoded = rules.encodeRequest(fixture([3, 8]));
const outcome = rules.planText(encoded);
check(outcome.indexOf("ok\nT\tcolumn\n") === 0 &&
  outcome.indexOf("\nA\tSheet1!$A$2:$A$3\n") >= 0 &&
  outcome.indexOf("\nS\t0\tUnits\tB1\tSheet1!$B$2:$B$3\tB2,B3\t") >= 0,
  "text protocol emits deterministic bindings and bounds");
check(outcome === rules.planText(rules.encodeRequest(fixture([3, 8]))),
  "text protocol is deterministic");
const edited = rules.planText(rules.encodeRequest(fixture([3, 9])));
check(edited.indexOf("\tB1\tSheet1!$B$2:$B$3\tB2,B3\t") >= 0 && edited !== outcome,
  "editing June to 9 keeps the binding and changes the cached value");

const mismatch = rules.planText(rules.encodeRequest(fixture([3])));
check(mismatch === "refused\tmismatched-series-length\tseries 'Units' has 1 values for 2 categories\n",
  "mismatched lengths refuse with the stable diagnostic");
const unsupported = rules.planText(rules.encodeRequest(fixture([3, 8], "bar")));
check(unsupported === "refused\tunsupported-chart-family\tunsupported chart family: bar\n",
  "unsupported chart families refuse with the stable diagnostic");
const stacked = rules.planText(rules.encodeRequest(fixture([3, 8], "column-stacked")));
check(stacked === "refused\tunsupported-chart-family\tunsupported chart family: column-stacked\n",
  "stacked columns are not silently collapsed to clustered columns");
check(rules.unusedId([1, 2, 4, 8]) === 3 && rules.unusedId([1, 9]) === 2,
  "unused shape id helper fills the first free id");
const tooMany = rules.build(Object.assign(fixture([1]), {
  categories: Array.from({ length: 101 }, (_, i) => "C" + i),
  series: [{ name: "Units", values: Array.from({ length: 101 }, () => 1) }]
}));
check(tooMany.ok === false && tooMany.code === "too-many-categories",
  "over-limit categories are refused instead of truncated");
const hexNaN = "7ff8000000000000";
const nanOutcome = rules.planText(
  "gb-column-chart-v1\nT\tcolumn\nN\t\nG\t" + hexNaN +
  "\t0000000000000000\t3ff0000000000000\t3ff0000000000000\t0000000000000000\nC\tMay\nS\tUnits\t3ff0000000000000\n");
check(nanOutcome === "refused\tinvalid-bounds\tchart geometry contains a non-finite value\n",
  "non-finite geometry bytes refuse as invalid bounds (native parity)");
check(rules.planText("gb-column-chart-v1\nT\tcolumn\nN\tA\nN\tB\n") ===
  "refused\tmalformed-encoding\tmalformed chart title row\n",
  "duplicate title rows use the native diagnostic");
check(rules.planText(
  "gb-column-chart-v1\nT\tcolumn\nN\t\nG\t0000000000000000\t0000000000000000\t3ff0000000000000\t" +
  "3ff0000000000000\t0000000000000000\nC\t%ZZ\nS\tUnits\t3ff0000000000000\n") ===
  "refused\tmalformed-encoding\tinvalid escape\n",
  "malformed percent escapes refuse like the native decoder");
globalThis.Worker = function FakeWorker(url) {
  this.url = url;
  this.listeners = {};
  this.addEventListener = function (type, fn) { this.listeners[type] = fn; };
};
const spawnedClient = clientApi.createClient({ workerUrl: "/suite/slides/slides-column-chart-worker.js" });
check(spawnedClient.worker && spawnedClient.worker.url === "/suite/slides/slides-column-chart-worker.js" &&
  spawnedClient.disabled === false,
  "workerUrl creates the worker from the browser/global scope");
delete globalThis.Worker;

const worker = fakeWorker();
const client = clientApi.createClient({ worker: worker, revision: 7 });
let called = 0;
const record = client.preview(encoded, 7, function () { called += 1; }, "el_temp_1");
check(worker.messages.length === 1 && worker.messages[0].type === "gb-column-chart-plan" &&
  worker.messages[0].input === encoded && worker.messages[0].elementId === "el_temp_1",
  "worker receives encoded builder request with temporary element identity");
check(record.saved === false && record.done === false, "preview starts unsaved");
const response = client.receive({
  type: "gb-column-chart-response", requestId: record.requestId, revision: 7,
  output: outcome, saved: true
});
check(response === record && response.source === "worker" && response.saved === false,
  "worker preview cannot report saved");
check(response.output === outcome && called === 1, "worker preview completes once");
const late = client.preview(encoded, 8);
const staleResponse = client.receive({
  type: "gb-column-chart-response", requestId: record.requestId, revision: 7, output: outcome
});
check(staleResponse === null, "late/unknown response ignored");
const current = client.receive({
  type: "gb-column-chart-response", requestId: late.requestId, revision: 8,
  output: outcome, saved: true
});
check(current === late && current.saved === false && current.output === outcome,
  "current response accepted and cannot report saved");
const disabledWorker = fakeWorker();
const disabledClient = clientApi.createClient({ worker: disabledWorker, revision: 3 });
const pending = disabledClient.preview(encoded, 3);
disabledClient.disable();
check(pending.done === true && pending.source === "fallback" && pending.saved === false &&
  pending.input === encoded && pending.output === rules.planText(encoded),
  "disable falls back preserving input and recomputing local preview");
const afterDisable = disabledClient.receive({
  type: "gb-column-chart-response", requestId: pending.requestId, revision: 3,
  output: outcome, saved: true
});
check(afterDisable === null && pending.saved === false,
  "late response after disable cannot claim save");
const freshFallback = clientApi.createClient({ disabled: true }).preview(encoded, 1);
check(freshFallback.source === "fallback" && freshFallback.saved !== true,
  "workerless fallback is preview only");
const errorWorker = fakeWorker();
const errorClient = clientApi.createClient({ worker: errorWorker, revision: 4 });
const errored = errorClient.preview(encoded, 4);
errorClient.receive({
  type: "gb-column-chart-error", requestId: errored.requestId, revision: 4, code: "worker-unavailable"
});
check(errored.source === "fallback" && errored.done === true && errored.saved === false &&
  errored.input === encoded && errored.output === rules.planText(encoded),
  "worker error preserves input and falls back");

const workerSource = fs.readFileSync(
  path.join(SUITE, "slides", "slides-column-chart-worker.js"), "utf8");
check(workerSource.indexOf("gb_column_chart_plan") >= 0 &&
  workerSource.indexOf("saved: false") >= 0,
  "worker calls shared wasm export and never saves");
const html = fs.readFileSync(path.join(SUITE, "slides", "slides.html"), "utf8");
check(html.indexOf("slides-column-chart-rules.js") >= 0 &&
  html.indexOf("slides-column-chart-client.js") >= 0 &&
  html.indexOf("80c_chart_column_build.js") >= 0 &&
  html.indexOf("slides-column-chart-rules.js") < html.indexOf("80c_chart_column_build.js") &&
  html.indexOf("80c_chart_column_build.js") < html.indexOf("85_charts_init.js"),
  "slides shell loads the column chart modules before chart init");

function moduleSource(name) {
  return fs.readFileSync(path.join(SUITE, "slides", "modules", name), "utf8");
}
const fetchCalls = [];
const statuses = [];
let refreshed = null;
const sandbox = {
  console: console, setTimeout: setTimeout, clearTimeout: clearTimeout,
  JSON: JSON, Object: Object, Array: Array, String: String, Number: Number,
  Math: Math, Promise: Promise, Date: Date, isFinite: isFinite,
  decodeURIComponent: decodeURIComponent, encodeURIComponent: encodeURIComponent,
  GBSlidesColumnChartRules: rules, GBSlidesColumnChart: clientApi,
  document: {
    cookie: "csrf_token=csrf-4843", readyState: "complete",
    addEventListener: function () {}, createElement: function () {
      return { style: {}, setAttribute: function () {}, appendChild: function () {} };
    },
    getElementById: function () { return null; },
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; }
  },
  localStorage: { getItem: function () { return null; }, setItem: function () {} },
  getSlidesPresentationId: function () { return "deck-4843"; },
  __SLIDES_PRESENTATION_ID: "deck-4843",
  refreshSlideView: function (index) { refreshed = index; },
  fetch: function (url, options) {
    fetchCalls.push({ url: url, options: options });
    return Promise.resolve({
      ok: true, status: 200,
      json: function () { return Promise.resolve({ success: true, model_revision: 12 }); }
    });
  }
};
sandbox.window = sandbox;
vm.createContext(sandbox);
["75_charts_state.js", "84_charts_canvas.js", "80c_chart_column_build.js"].forEach(function (name) {
  vm.runInContext(moduleSource(name), sandbox, { filename: name });
});
const C = sandbox.GBSlidesCharts;
const CC = C.columnChart;
const working = {
  type: "column", title: "", slideIndex: 1,
  categories: ["May", "June"],
  series: [{ id: "s1", name: "Units", values: [3, 8], color: "", axis: "primary" }]
};
const holder = {};
const api = { setStatus: function (key, fallback, params) { statuses.push({ key: key, params: params }); } };
CC.saveNew(working, holder, api, 1).then(function () {
  check(fetchCalls.length === 1 && fetchCalls[0].url === "/api/slides/element/add",
    "validated column chart persists through element/add");
  const body = JSON.parse(fetchCalls[0].options.body);
  check(body.element_type === "chart" && body.chart_type === "column" &&
    body.element_id === holder.elementId && body.element_id.indexOf("el_") === 0,
    "payload carries stable element identity and column type");
  const data = JSON.parse(body.data);
  check(data.labels[0] === "May" && data.labels[1] === "June" &&
    data.datasets[0].label === "Units" &&
    JSON.stringify(data.datasets[0].data) === JSON.stringify([3, 8]),
    "payload carries May/June Units [3,8]");
  check(statuses.some(s => s.key === "slides-charts-status-saved") && refreshed === 1 &&
    holder.saved === working,
    "save is only reported after the server response and refreshes the slide");
  statuses.length = 0;
  fetchCalls.length = 0;
  var refusedInput = Object.assign({}, working, {
    type: "bar",
    series: [{ id: "s1", name: "Units", values: [3, 8], color: "", axis: "primary" }]
  });
  return CC.saveNew(refusedInput, {}, api, 1).then(function () {
    check(false, "unsupported family must not save");
  }, function (error) {
    check(error && error.code === "unsupported-chart-family", "unsupported family rejects visibly");
    check(fetchCalls.length === 0, "unsupported family does not touch element/add");
    check(statuses.some(s => s.key === "slides-charts-status-not-saved"),
      "unsupported family reports a non-saved status");
    check(refusedInput.series[0].values[1] === 8,
      "refused input stays intact for editing");
  });
}).then(function () {
  const editor = moduleSource("82_charts_editor.js") + moduleSource("82b_charts_model.js");
  check(editor.indexOf("expected_revision") >= 0 && editor.indexOf("columnChart.validate") >= 0,
    "model chart save revalidates through the shared builder and reports stale revisions");
  if (failures.length) {
    console.error("#4843 offline checks failed: " + failures.length + " (passed " + passed + ")");
    process.exit(1);
  }
  console.log("#4843 offline checks passed: " + passed);
}).catch(function (error) {
  console.error("FAIL unexpected rejection: " + (error && error.stack || error));
  process.exit(1);
});
