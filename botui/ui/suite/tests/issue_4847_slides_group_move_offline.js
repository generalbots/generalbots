#!/usr/bin/env node
"use strict";
/*
 * #4847 — offline regression for shared slide group translation rules, worker
 * transport/fallback/coalescing, and one-step local object-model move/undo.
 * Run with:
 *   node botui/ui/suite/tests/issue_4847_slides_group_move_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const rules = require(path.join(__dirname, "..", "slides", "slides-group-move-rules.js"));
const clientApi = require(path.join(__dirname, "..", "slides", "slides-group-move-client.js"));

let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}

function fixture(overrides) {
  const input = {
    group_id: 10,
    source_revision: 7,
    group_present: true,
    group_duplicate: false,
    group_top_level: true,
    group_nested: false,
    group_rotated: false,
    group_flipped: false,
    parent_origin_emu: [254000, 127000],
    parent_extent_emu: [2540000, 1524000],
    child_origin_emu: [127000, 254000],
    child_extent_emu: [1270000, 762000],
    delta: [12, -4],
    delta_unit: "pt",
    children: [
      { id: 11, local_bounds_emu: { x: 254000, y: 381000, width: 381000, height: 127000 } },
      { id: 12, local_bounds_emu: { x: 635000, y: 508000, width: 254000, height: 127000 } }
    ],
    connectors: [
      { connector_id: 13, endpoint: "start", target_id: 11, connector_in_group: true, target_in_group: true },
      { connector_id: 13, endpoint: "end", target_id: 12, connector_in_group: true, target_in_group: true }
    ]
  };
  return Object.assign(input, overrides || {});
}

const outcome = rules.translate(fixture());
check(outcome.ok, "valid group translates");
check(JSON.stringify(outcome.output.new_parent_off_emu) === JSON.stringify([406400, 76200]),
  "parent offset shifts by delta once");
check(outcome.output.projected_children[0].center.x === 82 &&
  outcome.output.projected_children[0].center.y === 36,
  "alpha center changes by +12,-4 despite 2x scale");
check(outcome.output.projected_children[1].center.x === 132 &&
  outcome.output.projected_children[1].center.y === 56,
  "beta center changes by +12,-4 despite 2x scale");
check(JSON.stringify(outcome.output.projected_children[0].bounds) ===
  JSON.stringify({ x: 52, y: 26, width: 60, height: 20 }),
  "alpha projected bounds preserve 2x extent");
check(JSON.stringify(outcome.output.endpoint_ids) === JSON.stringify([11, 12]),
  "connector endpoint ids stay attached");
check(JSON.stringify(outcome.output.endpoints) === JSON.stringify([
  { connector_id: 13, endpoint: "start", target_id: 11 },
  { connector_id: 13, endpoint: "end", target_id: 12 }
]), "connector endpoint rows preserved");

const encoded = rules.encodeRequest(fixture());
const text = rules.translateText(encoded);
check(text === rules.encodeOutput(outcome.output), "text protocol matches typed translation");
check(rules.translateText(encoded) === text, "text protocol deterministic");
check(rules.translateText("bad\n") === "refused\tmalformed-encoding\n", "malformed protocol refused");
check(rules.translate(fixture({ group_present: false })).code === "unknown-group", "unknown group refused");
check(rules.translate(fixture({ group_duplicate: true })).code === "duplicate-id",
  "duplicate group id refused");
check(rules.translate(fixture({
  children: [fixture().children[0], fixture().children[0]]
})).code === "duplicate-id", "duplicate child id refused");
check(rules.translate(fixture({ delta: [1e30, 0] })).code === "overflow", "overflow refused");
check(rules.translate(fixture({ group_rotated: true })).code === "rotated-transform-unsupported",
  "rotated group refused");
check(rules.translate(fixture({ group_nested: true })).code === "nested-transform-unsupported",
  "nested transform refused");
check(rules.translate(fixture({ connectors: [
  { connector_id: 13, endpoint: "start", target_id: 11, connector_in_group: true, target_in_group: false }
] })).code === "external-connector", "external connector refused");
const parsed = rules.outcomeFromText(text);
check(parsed.ok && parsed.output.projected_children.length === 2 &&
  parsed.output.endpoint_ids[1] === 12, "text outcome decodes projected children and endpoints");
check(rules.outcomeFromText(rules.encodeRefusal("overflow")).code === "overflow",
  "refusal encoding round-trips");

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
check(worker.messages.length === 1 && worker.messages[0].type === "gb-group-move-translate" &&
  worker.messages[0].input === encoded && worker.messages[0].revision === 7,
  "worker receives bounded request with revision");
check(record.saved === false && record.done === false, "preview starts unsaved");
const response = client.receive({
  type: "gb-group-move-response", requestId: record.requestId, revision: 7,
  output: text, saved: true
});
check(response === record && response.source === "worker" && response.saved === false,
  "worker preview cannot claim saved");
check(response.output === text && called === 1, "worker preview completes once");
const late = client.preview(encoded, 8);
const stale = client.receive({
  type: "gb-group-move-response", requestId: record.requestId, revision: 7, output: text
});
check(stale === null, "late response from old revision ignored");
const current = client.receive({
  type: "gb-group-move-response", requestId: late.requestId, revision: 8,
  output: rules.encodeRefusal("overflow"), saved: true
});
check(current === late && current.saved === false &&
  rules.outcomeFromText(current.output).code === "overflow",
  "current refusal accepted without save");

const coalesceWorker = fakeWorker();
const coalesceClient = clientApi.createClient({ worker: coalesceWorker, revision: 1 });
let painted = [];
const first = coalesceClient.coalesce(encoded, 1, function (done) {
  painted.push(rules.outcomeFromText(done.output));
});
const moved = fixture({ delta: [20, -8] });
const second = coalesceClient.coalesce(rules.encodeRequest(moved), 1, function (done) {
  painted.push(rules.outcomeFromText(done.output));
});
check(first && second === null && coalesceWorker.messages.length === 1,
  "coalesce keeps one in-flight request");
coalesceClient.receive({
  type: "gb-group-move-response", requestId: first.requestId, revision: 1, output: text
});
check(painted.length === 0 && coalesceWorker.messages.length === 2,
  "older preview result is dropped and newest queued request is sent");
const newestRecord = coalesceClient.active;
coalesceClient.receive({
  type: "gb-group-move-response", requestId: newestRecord.requestId, revision: 1,
  output: rules.translateText(rules.encodeRequest(moved))
});
check(painted.length === 1 && painted[0].ok &&
  painted[0].output.projected_children[0].center.x === 90,
  "only newest preview is painted");

const disabledWorker = fakeWorker();
const disabledClient = clientApi.createClient({ worker: disabledWorker, revision: 3 });
const pending = disabledClient.preview(encoded, 3);
disabledClient.disable();
check(pending.done === true && pending.source === "fallback" &&
  pending.saved === false && pending.input === encoded,
  "disable falls back preserving input");
check(pending.output === rules.translateText(encoded), "fallback recomputes shared translation");
const afterDisable = disabledClient.receive({
  type: "gb-group-move-response", requestId: pending.requestId, revision: 3,
  output: text, saved: true
});
check(afterDisable === null && pending.saved === false,
  "late response after disable cannot claim save");
const freshFallback = clientApi.createClient({ disabled: true }).preview(encoded, 1);
check(freshFallback.source === "fallback" && freshFallback.saved !== true,
  "workerless fallback is preview only");

const cancelWorker = fakeWorker();
const cancelClient = clientApi.createClient({ worker: cancelWorker, revision: 5 });
const cancellable = cancelClient.preview(encoded, 5);
check(cancelClient.cancel(cancellable.requestId) === 1 && cancellable.cancelled === true &&
  cancellable.saved === false, "cancel clears preview without writing");
const afterCancel = cancelClient.receive({
  type: "gb-group-move-response", requestId: cancellable.requestId, revision: 5,
  output: text, saved: true
});
check(afterCancel === null && cancelWorker.messages.some(function (message) {
  return message.type === "gb-group-move-cancel";
}), "late response after cancel ignored and cancel posted");

const errorWorker = fakeWorker();
const errorClient = clientApi.createClient({ worker: errorWorker, revision: 4 });
const errored = errorClient.preview(encoded, 4);
errorClient.receive({
  type: "gb-group-move-error", requestId: errored.requestId, revision: 4, code: "worker-unavailable"
});
check(errored.source === "fallback" && errored.done === true && errored.saved === false &&
  errored.input === encoded && errored.output === rules.translateText(encoded),
  "worker error preserves input via fallback");

const SUITE = path.join(__dirname, "..");
function readAsset(name) {
  return fs.readFileSync(path.join(SUITE, "slides", name), "utf8");
}
function readModule(name) {
  return fs.readFileSync(path.join(SUITE, "slides", "modules", name), "utf8");
}
const workerSource = readAsset("slides-group-move-worker.js");
check(workerSource.indexOf("gb_group_move_translate") >= 0 &&
  workerSource.indexOf("saved: false") >= 0, "worker calls shared wasm export and never saves");
const workerMessages = [];
const workerScope = {
  GBSlidesGroupMoveRules: rules,
  postMessage: function (message) { workerMessages.push(message); },
  importScripts: function () {}
};
workerScope.self = workerScope;
vm.createContext(workerScope);
vm.runInContext(workerSource, workerScope, { filename: "slides-group-move-worker.js" });
workerScope.onmessage({ data: {
  type: "gb-group-move-translate", requestId: "w-1", revision: 7, input: encoded
} });
check(workerMessages.length === 1 &&
  workerMessages[0].type === "gb-group-move-response" &&
  workerMessages[0].output === text && workerMessages[0].saved === false,
  "worker rules fallback translates and never claims a save");
workerScope.onmessage({ data: { type: "gb-group-move-cancel", requestId: "w-2" } });
workerScope.onmessage({ data: {
  type: "gb-group-move-translate", requestId: "w-2", revision: 7, input: encoded
} });
check(workerMessages.length === 1, "worker drops a cancelled translate request");
workerScope.onmessage({ data: { type: "gb-group-move-unknown", requestId: "w-3" } });
check(workerMessages.length === 2 &&
  workerMessages[1].type === "gb-group-move-error" && workerMessages[1].saved === false,
  "worker reports malformed message without saving");
const html = readAsset("slides.html");
check(html.indexOf("slides-group-move-rules.js") >= 0 &&
  html.indexOf("slides-group-move-client.js") >= 0 &&
  html.indexOf("slides-group-move-rules.js") < html.indexOf("slides-group-move-client.js") &&
  html.indexOf("slides-group-move-client.js") < html.indexOf("46_om_state.js"),
  "slides shell loads group move rules and client before object model");
check(html.indexOf("48a_om_draw.js") >= 0 &&
  html.indexOf("48a_om_draw.js") < html.indexOf("48_om_canvas.js"),
  "slides shell loads object-model draw helpers before the canvas");
const canvasSource = readModule("48_om_canvas.js");
check(canvasSource.indexOf("Ops.cancelGroupMove()") >= 0 &&
  canvasSource.indexOf("Escape") >= 0, "Escape cancels group move preview");
check(html.indexOf("46b_om_server.js") >= 0 &&
  html.indexOf("46_om_state.js") < html.indexOf("46b_om_server.js") &&
  html.indexOf("46b_om_server.js") < html.indexOf("48_om_canvas.js"),
  "slides shell loads the imported group server bridge before the canvas");
const serverBridgeSource = readModule("46b_om_server.js");
check(serverBridgeSource.indexOf("slideGroups") >= 0 &&
  serverBridgeSource.indexOf("slideConnectors") >= 0 &&
  serverBridgeSource.indexOf("hydrate") >= 0 &&
  serverBridgeSource.indexOf("move_group") >= 0 &&
  serverBridgeSource.indexOf("commitGroupMove") >= 0,
  "object model hydrates imported groups/connectors and persists group moves");
check(canvasSource.indexOf("commitGroupMove") >= 0 &&
  canvasSource.indexOf("__omBound") >= 0 &&
  canvasSource.indexOf("htmx:afterSwap") >= 0,
  "object layer drag commits server-backed groups and rebinds after swaps");
const undoSource = readModule("09_undo.js");
const canvasEditSource = readModule("03_canvas.js");
check(undoSource.indexOf("recordMove") >= 0 &&
  undoSource.indexOf('action.type === "move"') >= 0 &&
  canvasEditSource.indexOf("SlidesUndo.recordMove") >= 0,
  "editor and group drags record one-step geometry undo");
const dialogSource = readModule("49_om_dialog.js");
check(dialogSource.indexOf("hasLocalOnly") >= 0 &&
  dialogSource.indexOf("hasServerObjects") >= 0,
  "object dialog suppresses the local-only badge for server-backed groups");

const originalWorker = global.Worker;
let createdWorker = null;
global.Worker = function (url) {
  createdWorker = fakeWorker();
  createdWorker.url = url;
  return createdWorker;
};
try {
  const autoClient = clientApi.createWorker({ revision: 2 });
  check(!autoClient.disabled && createdWorker &&
    createdWorker.url === "/suite/slides/slides-group-move-worker.js",
    "createWorker constructs the default worker when one is available");
  autoClient.preview(encoded, 2);
  check(createdWorker.messages.length === 1 &&
    createdWorker.messages[0].type === "gb-group-move-translate",
    "createWorker transport posts the bounded translate request");
} finally {
  if (originalWorker === undefined) delete global.Worker;
  else global.Worker = originalWorker;
}

const sandbox = {
  console: console, JSON: JSON, Object: Object, Array: Array, String: String,
  Number: Number, Math: Math, Date: Date, isFinite: isFinite, parseInt: parseInt,
  decodeURIComponent: decodeURIComponent,
  GBSlidesGroupMoveRules: rules,
  document: {
    cookie: "", readyState: "complete",
    addEventListener: function () {}, getElementById: function () { return null; },
    querySelector: function () { return null; }, querySelectorAll: function () { return []; }
  },
  localStorage: { getItem: function () { return null; }, setItem: function () {} },
  getSlidesPresentationId: function () { return "deck1"; },
  __SLIDES_PRESENTATION_ID: "deck1",
  setTimeout: function (fn) { fn(); }
};
sandbox.window = sandbox;
vm.createContext(sandbox);
vm.runInContext(readModule("46_om_state.js"), sandbox, { filename: "46_om_state.js" });
vm.runInContext(readModule("47_om_ops.js"), sandbox, { filename: "47_om_ops.js" });
const OM = sandbox.GBSlidesOM;
const Ops = sandbox.GBSlidesOMOps;
let slide = OM.slide();
slide.objects.push(
  { id: "a", type: "rect", x: 40, y: 30, w: 60, h: 20, z: 1, groupId: "g", locked: false },
  { id: "b", type: "rect", x: 100, y: 50, w: 40, h: 20, z: 2, groupId: "g", locked: false },
  { id: "c", type: "connector", x: 0, y: 0, w: 0, h: 0, z: 3, groupId: "g",
    from: { id: "a", anchor: "center" }, to: { id: "b", anchor: "center" } },
  { id: "control", type: "rect", x: 300, y: 20, w: 100, h: 40, z: 4, groupId: null, locked: false }
);
slide.groups.push({ id: "g", parentId: null, children: ["a", "b", "c"], z: 0 });
OM.updateConnectors(slide);
const inputSnapshot = OM.groupMoveInput(slide, "g", 12, -4, OM.revision);
check(inputSnapshot.group_id === OM.stableId("g") &&
  inputSnapshot.children.length === 3 && inputSnapshot.connectors.length === 2,
  "object model snapshot exposes group children and connector links");
const beforeUndo = OM.undoStack.length;
check(Ops.moveGroup("g", 12, -4) === true, "group move accepted through shared rules");
check(slide.objects[0].x === 52 && slide.objects[0].y === 26 &&
  slide.objects[1].x === 112 && slide.objects[1].y === 46,
  "children move by +12,-4 in editor units");
const connector = slide.objects[2];
check(connector._a && connector._a.x === 82 && connector._a.y === 36 &&
  connector._b && connector._b.x === 132 && connector._b.y === 56,
  "connector endpoints remain attached to moved children");
check(slide.objects[3].x === 300 && slide.objects[3].y === 20,
  "ungrouped control object stays put");
check(OM.undoStack.length === beforeUndo + 1, "group move is one undo step");
check(OM.undo() === true, "undo available");
const restored = OM.slide();
const restoredConnector = restored.objects.find(function (object) { return object.id === "c"; });
check(restored.objects[0].x === 40 && restored.objects[0].y === 30 &&
  restored.objects[1].x === 100 && restored.objects[1].y === 50 &&
  restoredConnector._a.x === 70 && restoredConnector._a.y === 40,
  "one undo restores children and connector attachment");
check(OM.redo() === true && OM.slide().objects[0].x === 52 && OM.undo() === true,
  "redo and undo round-trip one group step");
const currentSlide = OM.slide();
const external = { id: "ext", type: "connector", x: 0, y: 0, w: 0, h: 0, z: 9, groupId: null,
  from: { id: "a", anchor: "center" }, to: { id: "b", anchor: "center" } };
currentSlide.objects.push(external);
const stackBeforeRefusal = OM.undoStack.length;
check(Ops.moveGroup("g", 5, 0) === false &&
  Ops.groupMoveOutcome("g", 5, 0, currentSlide, OM.revision).code === "external-connector" &&
  OM.undoStack.length === stackBeforeRefusal && currentSlide.objects[0].x === 40,
  "external connector refuses group move without changing state");
currentSlide.objects.pop();

let previewOutcome = null;
const previewRecord = Ops.previewGroupMove(currentSlide, "g", 12, -4, OM.revision, function (value) {
  previewOutcome = value;
});
check(previewOutcome && previewOutcome.ok && previewRecord.saved === false,
  "preview callback preserves input and never reports saved");

if (failures.length) {
  console.error("#4847 offline checks failed: " + failures.length + " (passed " + passed + ")");
  process.exit(1);
}
console.log("#4847 offline checks passed: " + passed);
