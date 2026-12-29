#!/usr/bin/env node
"use strict";
/*
 * #4845 — offline regression for the shared formatted-range planner,
 * GBFR1 codec, worker/fallback transport and host selection payload. Run:
 *   node botui/ui/suite/tests/issue_4845_slides_formatted_range_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const rules = require(path.join(__dirname, "..", "slides", "slides-formatted-range-rules.js"));
const clientApi = require(path.join(__dirname, "..", "slides", "slides-formatted-range-client.js"));

let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}
function run(runId, styleId, text, flags) {
  const source = flags || {};
  return {
    run_id: runId,
    style_id: styleId,
    text: text,
    field: !!source.field,
    link: !!source.link,
    line_break_before: !!source.line_break_before
  };
}
function fixture(overrides) {
  return Object.assign({
    runs: [
      run(0, "bold", "Net "),
      run(1, "blue", "sales"),
      run(2, "plain", " 2026")
    ],
    start_run: 0,
    end_run: 1,
    start_utf16: 2,
    end_utf16: 6,
    replacement: "w ",
    expected_revision: 7,
    current_revision: 7
  }, overrides || {});
}

const result = rules.replaceFormattedRange(fixture());
check(result.status === "ok" && result.result.combined_text === "New les 2026",
  "cross-run replacement produces New les 2026");
check(result.result.fragments.length === 3 &&
  result.result.fragments[0].style_id === "bold" && result.result.fragments[0].text === "New ",
  "leading run stays bold with New ");
check(result.result.fragments[1].style_id === "blue" && result.result.fragments[1].text === "les",
  "trailing run stays blue with les suffix");
check(result.result.fragments[2].style_id === "plain" && result.result.fragments[2].text === " 2026",
  "unrelated third run stays unchanged with its leading space");

const encoded = rules.encodeRequest(fixture());
const planned = rules.planText(encoded);
check(planned === rules.encodeOutcome(result), "GBFR1 text plan matches typed fragments");
check(rules.planText(encoded) === planned, "GBFR1 plan is deterministic");
check(rules.planText("bad\n") === "GBFR1\nstatus=error\ncode=invalid-encoding\n",
  "malformed GBFR1 input refused");

const emoji = fixture({
  runs: [run(0, "bold", "A😀B"), run(1, "blue", "CD"), run(2, "plain", " 2026")],
  start_utf16: 2,
  end_utf16: 5
});
check(rules.replaceFormattedRange(emoji).refusal.code === "split-surrogate",
  "UTF-16 offset inside an emoji surrogate pair is refused");
const emojiOk = rules.replaceFormattedRange(Object.assign({}, emoji, { start_utf16: 1, replacement: "X" }));
check(emojiOk.status === "ok" && emojiOk.result.combined_text === "AXD 2026",
  "valid emoji boundary keeps the out-of-range suffix");

const accents = fixture({
  runs: [run(0, "bold", "Café & "), run(1, "plain", "go go "), run(2, "plain", "go")],
  start_utf16: 4,
  end_utf16: 10,
  replacement: "<β> "
});
const accented = rules.replaceFormattedRange(accents);
check(accented.result.combined_text === "Café<β> go go" &&
  accented.result.fragments[0].text === "Café<β> " &&
  accented.result.fragments[1].text === "go ",
  "accented, escaped and repeated words keep exact whitespace");

for (const [label, mutate, code] of [
  ["field", (value) => { value.runs[1].field = true; }, "protected-field"],
  ["link", (value) => { value.runs[1].link = true; }, "protected-link"],
  ["line break", (value) => { value.runs[1].line_break_before = true; }, "protected-line-break"],
  ["stale revision", (value) => { value.current_revision = 8; }, "stale-revision"],
  ["lost anchor", (value) => { value.end_run = 9; }, "invalid-run-id"],
  ["non adjacent", (value) => { value.end_run = 2; }, "non-adjacent-runs"],
  ["run mismatch", (value) => { value.start_utf16 = 5; }, "run-mismatch"],
  ["out of range", (value) => { value.end_utf16 = 99; }, "selection-out-of-range"]
]) {
  const request = fixture();
  mutate(request);
  const refused = rules.replaceFormattedRange(request);
  check(refused.status === "refused" && refused.refusal.code === code,
    label + " refusal returns " + code);
  check(rules.planText(rules.encodeRequest(request)).indexOf("code=" + code + "\n") >= 0,
    label + " refusal survives GBFR1 encoding");
}

check(rules.outcomeFromText("GBFR1\nstatus=error\ncode=protected-field\n").refusal.code === "protected-field",
  "outcome parser reads typed refusal");
check(rules.outcomeFromText("GBFR1\nstatus=error\ncode=\n").refusal.code === "invalid-encoding",
  "outcome parser refuses an empty error code");
check(rules.outcomeFromText("GBFR1\nstatus=error\ncode=protected-field\nextra=1\n").refusal.code === "invalid-encoding",
  "outcome parser refuses trailing fields on an error");
check(rules.outcomeFromText("GBFR1\nstatus=ok\ncombined=61\nfragment=0,00,62\n").refusal.code === "invalid-encoding",
  "outcome parser refuses combined text that disagrees with fragments");
for (const [label, mutate] of [
  ["missing text", (value) => { delete value.runs[0].text; }],
  ["missing start_run", (value) => { delete value.start_run; }],
  ["non-integer end_utf16", (value) => { value.end_utf16 = 1.5; }],
  ["non-string replacement", (value) => { value.replacement = 7; }]
]) {
  const request = fixture();
  mutate(request);
  let code = null;
  try {
    rules.encodeRequest(request);
  } catch (error) {
    code = error && error.code;
  }
  check(code === "invalid-encoding", label + " is refused by encodeRequest");
}

function fakeWorker() {
  return {
    messages: [],
    listeners: {},
    postMessage(message) { this.messages.push(message); },
    addEventListener(type, fn) { this.listeners[type] = fn; }
  };
}
const worker = fakeWorker();
const client = clientApi.createClient({ worker: worker, revision: 7 });
let calls = 0;
const record = client.preview(fixture(), 7, () => { calls += 1; });
check(worker.messages.length === 1 && worker.messages[0].type === "gb-formatted-range-plan" &&
  worker.messages[0].input === encoded, "worker receives encoded formatted-range request");
check(record.saved === false && record.done === false && record.input === encoded,
  "preview starts unsaved with the request preserved");
const response = client.receive({
  type: "gb-formatted-range-response",
  requestId: record.requestId,
  revision: 7,
  output: planned,
  saved: true
});
check(response === record && response.source === "worker" && response.saved === false &&
  response.combinedText === "New les 2026" && calls === 1,
  "worker preview cannot report saved and applies fragments once");

const pending = client.preview(fixture(), 8);
const stale = client.receive({
  type: "gb-formatted-range-response",
  requestId: pending.requestId,
  revision: 7,
  output: planned,
  saved: true
});
check(stale === null && pending.stale === true && pending.saved === false,
  "late worker response for another revision is ignored");

const refused = client.preview(fixture({ runs: [run(0, "bold", "Net "), run(1, "blue", "sales", { field: true }), run(2, "plain", " 2026")] }), 9);
const refusedResponse = client.receive({
  type: "gb-formatted-range-response",
  requestId: refused.requestId,
  revision: 9,
  output: rules.planText(rules.encodeRequest(refused.request)),
  saved: true
});
check(refusedResponse === refused && refusedResponse.saved === false &&
  refusedResponse.ok === false && refusedResponse.refusal === "protected-field",
  "worker refusal keeps saved false and the typed code");

const disabledWorker = fakeWorker();
const disabledClient = clientApi.createClient({ worker: disabledWorker, revision: 4 });
const pendingFallback = disabledClient.preview(fixture(), 4);
disabledClient.disable();
check(pendingFallback.done === true && pendingFallback.source === "fallback" &&
  pendingFallback.saved === false && pendingFallback.ok === true &&
  pendingFallback.combinedText === "New les 2026" && pendingFallback.input === encoded,
  "disabling the worker falls back to local rules preserving input");
const afterDisable = disabledClient.receive({
  type: "gb-formatted-range-response",
  requestId: pendingFallback.requestId,
  revision: 4,
  output: planned,
  saved: true
});
check(afterDisable === null && pendingFallback.saved === false,
  "late response after disable cannot claim a successful write");
const freshFallback = clientApi.createClient({ disabled: true }).preview(fixture(), 1);
check(freshFallback.source === "fallback" && freshFallback.saved !== true &&
  freshFallback.combinedText === "New les 2026",
  "workerless fallback is preview only");

const errorWorker = fakeWorker();
const errorClient = clientApi.createClient({ worker: errorWorker, revision: 5 });
const errorRecord = errorClient.preview(fixture(), 5);
const errored = errorClient.receive({
  type: "gb-formatted-range-error",
  requestId: errorRecord.requestId,
  revision: 5,
  code: "worker-unavailable",
  saved: false
});
check(errored === errorRecord && errored.source === "fallback" && errored.saved === false &&
  errored.input === encoded && errored.ok === true && errored.error === "worker-unavailable",
  "worker error falls back to local rules preserving input");

const callbackWorker = fakeWorker();
const callbackClient = clientApi.createClient({ worker: callbackWorker, revision: 6 });
let callbackError = null;
const callbackRecord = callbackClient.preview(fixture(), 6, function (record) {
  callbackError = record.error;
});
callbackClient.disable();
check(callbackRecord.error === "worker-disabled" && callbackError === "worker-disabled",
  "fallback callback already sees the worker error code");

const previousWorker = global.Worker;
let constructedUrl = null;
global.Worker = function (url) { constructedUrl = url; return fakeWorker(); };
let constructed = null;
try {
  constructed = clientApi.createWorker({ workerUrl: "/suite/slides/custom-worker.js" });
} finally {
  if (previousWorker === undefined) delete global.Worker;
  else global.Worker = previousWorker;
}
check(constructed && constructed.disabled === false && constructed.worker &&
  constructedUrl === "/suite/slides/custom-worker.js",
  "createWorker constructs the configured worker when Worker is available");

const slidesDir = path.join(__dirname, "..", "slides");
const workerSource = fs.readFileSync(path.join(slidesDir, "slides-formatted-range-worker.js"), "utf8");
check(workerSource.includes("gb_replace_formatted_range") &&
  workerSource.includes("gb-formatted-range-plan") && workerSource.includes("saved: false"),
  "shipped worker calls the shared WASM export and never reports saved");
const html = fs.readFileSync(path.join(slidesDir, "slides.html"), "utf8");
check(html.includes("slides-formatted-range-rules.js") &&
  html.includes("slides-formatted-range-client.js") &&
  html.includes("modules/03b_formatted_range.js"),
  "slides shell loads the formatted-range rules, client and host module");

const sandbox = {
  console, JSON, Object, Array, String, Number, Math, Promise, Date,
  isFinite, isNaN, parseInt, parseFloat, RegExp,
  document: {
    addEventListener() {},
    createRange() { return { setStart() {}, setEnd() {}, toString() { return ""; }, collapse() {} }; },
    activeElement: null
  }
};
sandbox.window = sandbox;
vm.createContext(sandbox);
vm.runInContext(fs.readFileSync(path.join(slidesDir, "modules", "03b_formatted_range.js"), "utf8"),
  sandbox, { filename: "03b_formatted_range.js" });
const ui = sandbox.GBSlidesFormattedRangeUi;
const paragraphs = [{
  runs: [
    { text: "New ", bold: true },
    { text: "les", color: "#0066cc" },
    { text: " 2026" }
  ]
}];
sandbox.SlidesUndoPayload = {
  contentFromElement() { return { text: "New les 2026", paragraphs: paragraphs }; }
};
const fakeElement = {
  _gbRangeEdit: {
    token: 1, paragraph: 0, run: 0, end_run: 1,
    start_utf16: 2, end_utf16: 6, replacement: "w ",
    prefix: "Ne", suffix: "les 2026", expected_revision: 7
  }
};
const payload = { presentation_id: "deck", slide_index: 0, element_id: "el", text: "New les 2026" };
ui.attachPayload(payload, fakeElement, "New les 2026");
check(payload.text_run && payload.text_run.paragraph === 0 && payload.text_run.run === 0 &&
  payload.text_run.end_run === 1 && payload.text_run.start_utf16 === 2 &&
  payload.text_run.end_utf16 === 6 && payload.text_run.replacement === "w " &&
  payload.text_run.expected_revision === 7,
  "host payload carries paragraph, run IDs, UTF-16 offsets, replacement and revision");
check(payload.paragraphs === paragraphs && fakeElement._gbRangeEdit === null,
  "host payload carries rich paragraphs and clears the consumed selection");
sandbox.GBSlidesClose = { revision() { return 42; } };
check(ui.currentRevision() === 42,
  "host reads the exported GBSlidesClose revision callback");

// #4845 undo/redo: the element snapshot captured for a cross-run edit keeps
// `content.text_run`, so redo restores the selection metadata the server needs
// instead of flattening the paragraph into a refused save.
function runSpanNode(text, bold, color) {
  return {
    nodeType: 1, tagName: "SPAN", className: "sl-run",
    style: color ? { color: color } : {},
    getAttribute(name) { return name === "data-bold" ? (bold ? "true" : "false") : null; },
    childNodes: [{ nodeType: 3, nodeValue: text }]
  };
}
function fakeFormattedElement(runs) {
  const paragraph = {
    nodeType: 1, tagName: "P", className: "sl-paragraph", style: {},
    getAttribute() { return null; }, childNodes: runs
  };
  const host = {
    nodeType: 1, tagName: "DIV", className: "sl-text", style: {}, innerHTML: "",
    childNodes: [paragraph],
    setText(values) {
      paragraph.childNodes.forEach(function (span, i) {
        span.childNodes = [{ nodeType: 3, nodeValue: values[i] || "" }];
      });
    },
    querySelectorAll(selector) { return selector.indexOf("p") >= 0 ? [paragraph] : []; }
  };
  return {
    host: host,
    el: {
      nodeType: 1, tagName: "DIV", id: "el1", className: "sl-element",
      dataset: { id: "el1", type: "title" },
      style: { left: "10px", top: "20px", width: "300px", height: "80px", zIndex: "0" },
      offsetWidth: 300, offsetHeight: 80,
      querySelector(selector) { return selector === ".sl-text" ? host : null; },
      querySelectorAll(selector) { return host.querySelectorAll(selector); },
      getAttribute() { return null; }, setAttribute() {}
    }
  };
}
function isCrossRunSelection(selection) {
  return !!(selection && selection.paragraph === 0 && selection.run === 0 &&
    selection.end_run === 1 && selection.start_utf16 === 2 &&
    selection.end_utf16 === 6 && selection.replacement === "w " &&
    selection.expected_revision === 7);
}

const historyPosts = [];
const historySandbox = {
  console, JSON, Object, Array, String, Number, Math, Promise, Date,
  isFinite, isNaN, parseInt, parseFloat, RegExp, setTimeout,
  document: {
    readyState: "loading", cookie: "", activeElement: null,
    body: { addEventListener() {} }, addEventListener() {},
    getElementById() { return null; }, querySelector() { return null; },
    createRange() { return { setStart() {}, setEnd() {}, toString() { return ""; }, collapse() {} }; }
  },
  fetch(url, options) {
    historyPosts.push({
      url: url,
      body: options && typeof options.body === "string" ? JSON.parse(options.body) : null
    });
    return Promise.resolve({
      ok: true, status: 200,
      json() { return Promise.resolve({ success: true, model_revision: 8 }); }
    });
  }
};
historySandbox.window = historySandbox;
vm.createContext(historySandbox);
for (const moduleFile of ["03b_formatted_range.js", "09b_undo_payload.js"]) {
  vm.runInContext(fs.readFileSync(path.join(slidesDir, "modules", moduleFile), "utf8"),
    historySandbox, { filename: moduleFile });
}
const formatted = fakeFormattedElement([
  runSpanNode("Net ", true, ""),
  runSpanNode("sales", false, "rgb(0, 102, 204)"),
  runSpanNode(" 2026", false, "")
]);
const beforeEdit = historySandbox.SlidesUndoPayload.elementSnapshot(formatted.el);
check(beforeEdit.content.text === "Net sales 2026" &&
  beforeEdit.content.text_run === undefined,
  "element snapshot before a cross-run edit has no selection metadata yet");

formatted.el._gbRangeEdit = {
  token: 1, paragraph: 0, run: 0, end_run: 1, start_utf16: 2, end_utf16: 6,
  replacement: "w ", prefix: "Ne", suffix: "les 2026", expected_revision: 7,
  paragraph_before: "Net sales 2026", fragments: [], saved: false
};
formatted.host.setText(["New ", "les", " 2026"]);
const afterEdit = historySandbox.SlidesUndoPayload.elementSnapshot(formatted.el);
check(afterEdit.content.text === "New les 2026" &&
  isCrossRunSelection(afterEdit.content.text_run),
  "element snapshot after a cross-run edit preserves content.text_run");
check(afterEdit.content.paragraphs[0].runs[0].bold === true &&
  afterEdit.content.paragraphs[0].runs[0].text === "New " &&
  afterEdit.content.paragraphs[0].runs[1].color === "#0066cc" &&
  afterEdit.content.paragraphs[0].runs[1].text === "les",
  "element snapshot keeps both cross-run styles");

const editPayload = {
  presentation_id: "deck", slide_index: 0, element_id: "el1", text: "New les 2026"
};
historySandbox.GBSlidesFormattedRangeUi.attachPayload(editPayload, formatted.el, "New les 2026");
check(isCrossRunSelection(editPayload.text_run) && formatted.el._gbRangeEdit === null &&
  isCrossRunSelection(formatted.el._gbTextRun),
  "attachPayload records the consumed selection on the element");

historySandbox.SlideCanvas = {
  selectedId: null,
  elementById(id) { return id === "el1" ? formatted.el : null; }
};
let anchorsBound = false;
historySandbox.SlidesAnchors = {
  ensure() { if (anchorsBound) return false; anchorsBound = true; return true; },
  deckId() { return "deck"; }, slideIndex() { return 0; },
  keyFor(id, slide) { return "deck:" + slide + ":" + id; },
  targetSlide(action) { return typeof action.slideIndex === "number" ? action.slideIndex : 0; },
  blockedReason() { return null; }
};
historySandbox.refreshSlideView = function () {};
vm.runInContext(fs.readFileSync(path.join(slidesDir, "modules", "09_undo.js"), "utf8"),
  historySandbox, { filename: "09_undo.js" });

const recorded = historySandbox.SlidesUndo.recordElementChange(
  "el1", beforeEdit, afterEdit, 0);
check(recorded && isCrossRunSelection(recorded.after.content.text_run),
  "recorded element action keeps text_run in its after snapshot");
check(historySandbox.SlidesUndo.undo() === true && historyPosts.length === 1 &&
  historyPosts[0].body.element.content.text === "Net sales 2026" &&
  historyPosts[0].body.element.content.text_run === undefined &&
  formatted.el._gbTextRun == null,
  "undo posts the before snapshot without stale selection metadata");
check(historySandbox.SlidesUndo.redo() === true && historyPosts.length === 2 &&
  historyPosts[1].body.element.content.text === "New les 2026" &&
  isCrossRunSelection(historyPosts[1].body.element.content.text_run),
  "redo posts the after snapshot with content.text_run preserved");
const afterRedo = historySandbox.SlidesUndoPayload.elementSnapshot(formatted.el);
check(isCrossRunSelection(afterRedo.content.text_run),
  "element snapshot after redo keeps content.text_run");

console.log("issue_4845_slides_formatted_range_offline: " +
  (failures.length ? "FAIL" : "OK") + " (" + passed + " checks)");
if (failures.length) process.exitCode = 1;
