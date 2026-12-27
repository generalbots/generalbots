#!/usr/bin/env node
"use strict";
/*
 * #4850 — offline regression for shared diagram layout rules, worker transport,
 * deck save/hydrate round-trip and node/edge undo behaviour. Run with:
 *   node botui/ui/suite/tests/issue_4850_slides_diagram_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const rules = require(path.join(__dirname, "..", "slides", "slides-diagram-rules.js"));
const clientApi = require(path.join(__dirname, "..", "slides", "slides-diagram-client.js"));

let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}

function fixture(overrides) {
  const diagram = {
    version: 1,
    id: "d1",
    preset: "process",
    flowMode: true,
    nodes: [
      { id: "n1", text: "Draft", x: 40, y: 56, w: 150, h: 68 },
      { id: "n2", text: "Check", x: 224, y: 220, w: 150, h: 68 },
      { id: "n3", text: "Publish", x: 408, y: 56, w: 150, h: 68 }
    ],
    connectors: [
      { id: "c1", from: "n1", to: "n2", fromPort: "e", toPort: "w" },
      { id: "c2", from: "n2", to: "n3", fromPort: "e", toPort: "w" }
    ]
  };
  return Object.assign(diagram, overrides || {});
}

const scene = rules.layout(fixture());
check(scene.ok && scene.scene.nodes.length === 3 && scene.scene.edges.length === 2,
  "layout returns three nodes and two connected edges");
check(scene.scene.nodes[1].x === 224 && scene.scene.nodes[1].y === 220,
  "layout preserves moved middle node bounds");
check(JSON.stringify(scene.scene.edges[0].path) ===
  JSON.stringify([[190, 90], [207, 90], [207, 254], [224, 254]]),
  "first connector follows moved middle node");
check(JSON.stringify(scene.scene.edges[1].path) ===
  JSON.stringify([[374, 254], [391, 254], [391, 90], [408, 90]]),
  "second connector follows moved middle node");
check(JSON.stringify(rules.layout(fixture())) === JSON.stringify(scene),
  "layout is deterministic for repeated input");

const dupNode = fixture();
dupNode.nodes[1].id = "n1";
check(rules.layout(dupNode).code === "duplicate-node-id", "duplicate node id refused");
const dupEdge = fixture();
dupEdge.connectors[1].id = "c1";
check(rules.layout(dupEdge).code === "duplicate-edge-id", "duplicate connector id refused");
const dangling = fixture();
dangling.connectors[1].to = "missing";
check(rules.layout(dangling).code === "dangling-edge", "dangling endpoint refused");
const badPort = fixture();
badPort.connectors[0].fromPort = "up";
check(rules.layout(badPort).code === "invalid-port", "invalid port refused");
const badVersion = fixture({ version: 2 });
check(rules.layout(badVersion).code === "unsupported-diagram-version", "unsupported version refused");

const nodes = fixture().nodes;
const edges = fixture().connectors;
const encoded = rules.encodeRequest(nodes, edges);
const planned = rules.planText(encoded);
check(planned === rules.encodeScene(scene.scene), "text protocol matches typed layout");
check(rules.planText(encoded) === planned, "text protocol deterministic");
check(rules.planText("bad\n") === "refused\tmalformed-encoding\n", "malformed protocol refused");
const duplicateEncoded = rules.encodeRequest(dupNode.nodes, dupNode.connectors);
check(rules.planText(duplicateEncoded).startsWith("refused\tduplicate-node-id\n"),
  "duplicate ids encoded as typed refusal");
const decoded = rules.outcomeFromText(planned);
check(decoded.ok && decoded.scene.edges.length === 2 &&
  decoded.scene.edges[0].end[1] === 254, "scene outcome decodes connector geometry");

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
check(worker.messages.length === 1 && worker.messages[0].type === "gb-diagram-plan" &&
  worker.messages[0].input === encoded, "worker receives encoded layout request");
check(record.saved === false && record.done === false, "preview starts unsaved");
const response = client.receive({
  type: "gb-diagram-response", requestId: record.requestId, revision: 7,
  output: planned, saved: true
});
check(response === record && response.source === "worker" && response.saved === false,
  "worker preview cannot report saved");
check(response.output === planned && called === 1, "worker preview completes once");
const late = client.preview(encoded, 8);
const stale = client.receive({
  type: "gb-diagram-response", requestId: record.requestId, revision: 7, output: planned
});
check(stale === null, "late response ignored");
const current = client.receive({
  type: "gb-diagram-response", requestId: late.requestId, revision: 8,
  output: rules.encodeRefusal("dangling-edge")
});
check(current === late && current.saved === false &&
  rules.outcomeFromText(current.output).code === "dangling-edge",
  "current response accepted and parsed");

const disabledWorker = fakeWorker();
const disabledClient = clientApi.createClient({ worker: disabledWorker, revision: 3 });
const pending = disabledClient.preview(encoded, 3);
disabledClient.disable();
check(pending.done === true && pending.source === "fallback" &&
  pending.saved === false && pending.input === encoded,
  "disable falls back preserving input");
check(pending.output === rules.planText(encoded), "fallback recomputes local layout");
const afterDisable = disabledClient.receive({
  type: "gb-diagram-response", requestId: pending.requestId, revision: 3,
  output: planned, saved: true
});
check(afterDisable === null && pending.saved === false,
  "late response after disable cannot claim save");
const freshFallback = clientApi.createClient({ disabled: true }).preview(encoded, 1);
check(freshFallback.source === "fallback" && freshFallback.saved !== true,
  "workerless fallback is preview only");

const SUITE = path.join(__dirname, "..");
function readModule(name) {
  return fs.readFileSync(path.join(SUITE, "slides", "modules", name), "utf8");
}
function readAsset(name) {
  return fs.readFileSync(path.join(SUITE, "slides", name), "utf8");
}

const fetchCalls = [];
let fetchMode = "ok";
const sandbox = {
  console: console, JSON: JSON, Object: Object, Array: Array, String: String,
  Number: Number, Math: Math, Promise: Promise, Date: Date, isFinite: isFinite,
  parseInt: parseInt, decodeURIComponent: decodeURIComponent,
  TextEncoder: TextEncoder, TextDecoder: TextDecoder,
  GBSlidesDiagramRules: rules,
  document: {
    cookie: "", readyState: "complete",
    addEventListener: function () {},
    getElementById: function () { return null; },
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; }
  },
  localStorage: { getItem: function () { return null; }, setItem: function () {} },
  getSlidesPresentationId: function () { return "deck1"; },
  __SLIDES_PRESENTATION_ID: "deck1",
  gbSlidesCaptureDeckPayload: function (id, name) {
    return { id: id, name: name || "Deck", slides: [{ id: "s1", elements: [], background: {} }] };
  },
  applyOpenedDeck: function () { return true; },
  setTimeout: function (fn) { fn(); },
  fetch: function (url, options) {
    fetchCalls.push({ url: url, options: options });
    const ok = fetchMode === "ok";
    return Promise.resolve({
      ok: ok, status: ok ? 200 : 422,
      json: function () {
        return Promise.resolve(ok
          ? { success: true, id: "deck1", model_revision: 5 }
          : { success: false, code: "dangling-edge", message: "bad edge" });
      }
    });
  }
};
sandbox.window = sandbox;
sandbox.addEventListener = function () {};
vm.createContext(sandbox);
vm.runInContext(readModule("30_diag_state.js"), sandbox, { filename: "30_diag_state.js" });
vm.runInContext(readModule("31_diag_presets.js"), sandbox, { filename: "31_diag_presets.js" });
vm.runInContext(readModule("32_diag_icons.js"), sandbox, { filename: "32_diag_icons.js" });
vm.runInContext(readModule("33_diag_flow.js"), sandbox, { filename: "33_diag_flow.js" });
vm.runInContext(readModule("34_diag_org.js"), sandbox, { filename: "34_diag_org.js" });
vm.runInContext(readModule("37_diag_persist.js"), sandbox, { filename: "37_diag_persist.js" });
const GB = sandbox.GBSlidesDiagrams;
const SDFlow = sandbox.SDFlow;
const SDPresets = sandbox.SDPresets;
vm.runInContext(readModule("37_diag_persist.js"), sandbox, { filename: "37_diag_persist.js" });

const savedEvents = [];
GB.on("saved", function () { savedEvents.push("saved"); });
GB.on("save-error", function (error) { savedEvents.push("error:" + (error && error.code)); });

const created = SDPresets.create("process", 3);
created.nodes[0].text = "Draft";
created.nodes[1].text = "Review";
created.nodes[2].text = "Publish";
SDFlow.recompute(created);
check(created.nodes.length === 3 && created.connectors.length === 2,
  "three-step process preset creates three nodes and two connectors");
const inserted = GB.upsert(created);
check(inserted && GB.get(created.id).version === 1, "diagram upsert normalizes version");

const danglingDiagram = JSON.parse(JSON.stringify(GB.get(created.id)));
danglingDiagram.connectors.push({ id: "c-bad", from: danglingDiagram.nodes[0].id, to: "missing", fromPort: "e", toPort: "w" });
const beforeInvalid = JSON.stringify(GB.state);
check(GB.upsert(danglingDiagram) === null, "dangling edge upsert refused");
check(JSON.stringify(GB.state) === beforeInvalid, "invalid graph keeps original state");
const duplicateDiagram = JSON.parse(JSON.stringify(GB.get(created.id)));
duplicateDiagram.nodes[1].id = duplicateDiagram.nodes[0].id;
check(GB.upsert(duplicateDiagram) === null, "duplicate node id upsert refused");
check(JSON.stringify(GB.state) === beforeInvalid, "duplicate id keeps original state");

let live = JSON.parse(JSON.stringify(GB.get(created.id)));
live.nodes[1].text = "Check";
live.nodes[1].y = 220;
SDFlow.recompute(live);
GB.upsert(live);
live = JSON.parse(JSON.stringify(GB.get(created.id)));
check(live.nodes[1].text === "Check" && live.nodes[1].y === 220,
  "rename and move middle node saved in state");
check(live.connectors.every(function (connector) {
  return connector.path.length > 0;
}), "connectors keep paths after rename and move");
const middleId = live.nodes[1].id;
live.connectors.forEach(function (connector) {
  const points = connector.path;
  const mid = live.nodes[1];
  if (connector.to === middleId) {
    check(points[points.length - 1][0] === mid.x && points[points.length - 1][1] === mid.y + mid.h / 2,
      "incoming connector ends on moved middle port");
  }
  if (connector.from === middleId) {
    check(points[0][0] === mid.x + mid.w && points[0][1] === mid.y + mid.h / 2,
      "outgoing connector starts on moved middle port");
  }
});

const beforeDelete = JSON.parse(JSON.stringify(GB.get(created.id)));
const removed = JSON.parse(JSON.stringify(beforeDelete));
SDPresets.removeNode(removed, middleId);
SDFlow.recompute(removed);
check(removed.nodes.length === 2 && removed.connectors.length === 0,
  "deleting middle node removes both incident connectors");
check(removed.nodes[0].x === beforeDelete.nodes[0].x &&
  removed.nodes[0].y === beforeDelete.nodes[0].y,
  "deleting node preserves surviving node positions");
GB.upsert(removed);
check(GB.get(created.id).nodes.length === 2 && GB.get(created.id).connectors.length === 0,
  "deletion persisted as one graph state");
check(GB.undo() === true, "undo available after deletion");
const restored = GB.get(created.id);
check(restored.nodes.length === 3 && restored.connectors.length === 2 &&
  restored.nodes[1].text === "Check" && restored.nodes[1].y === 220,
  "one undo restores node, label and both connectors");
GB.redo();
check(GB.get(created.id).nodes.length === 2, "redo reapplies deletion");
GB.undo();

const serverDiagram = GB.toServer(GB.get(created.id), 0);
const presentation = {
  id: "deck1",
  slides: [{ id: "s1", elements: [], background: {}, diagrams: [serverDiagram] }]
};
check(GB.hydratePresentation(presentation) === true, "server presentation hydrates diagrams");
const hydrated = GB.list(0)[0];
check(hydrated && hydrated.nodes.length === 3 && hydrated.nodes[1].text === "Check" &&
  hydrated.nodes[1].y === 220 && hydrated.connectors.length === 2,
  "reload restores editable nodes and connectors");
hydrated.nodes[1].text = "Checked";
SDFlow.recompute(hydrated);
check(GB.upsert(hydrated) !== null, "hydrated diagram remains editable");

const capture = sandbox.gbSlidesCaptureDeckPayload("deck1", "Deck");
check(capture.slides[0].diagrams && capture.slides[0].diagrams.length === 1 &&
  capture.slides[0].diagrams[0].nodes[1].text === "Checked",
  "full deck capture includes deck-owned diagrams");

(async function () {
  await GB.flushSave();
  const last = fetchCalls[fetchCalls.length - 1];
  check(last && last.url === "/api/slides/save", "diagram save uses existing Slides save API");
  const body = JSON.parse(last.options.body);
  check(body.id === "deck1" && Array.isArray(body.diagram_updates) &&
    body.diagram_updates[0].slide_index === 0 &&
    body.diagram_updates[0].diagrams[0].nodes[1].text === "Checked",
    "save batch contains one atomic diagram update");
  check(GB.saveState === "saved" && savedEvents.indexOf("saved") >= 0,
    "successful server response reports saved");

  fetchMode = "fail";
  const failing = JSON.parse(JSON.stringify(GB.list(0)[0]));
  failing.nodes[0].text = "Draft 2";
  GB.upsert(failing);
  await GB.flushSave();
  check(GB.saveState === "failed" && GB.lastError && GB.lastError.code === "dangling-edge",
    "server refusal reports honest save error");
  check(savedEvents.indexOf("error:dangling-edge") >= 0, "save-error event emitted");
  check(GB.list(0)[0].nodes[0].text === "Draft 2",
    "failed save keeps local edits instead of losing them");

  const workerSource = readAsset("slides-diagram-worker.js");
  check(workerSource.indexOf("gb_diagram_plan") >= 0 && workerSource.indexOf("saved: false") >= 0,
    "worker calls shared wasm export and never saves");
  const html = readAsset("slides.html");
  check(html.indexOf("slides-diagram-rules.js") >= 0 &&
    html.indexOf("slides-diagram-client.js") >= 0 &&
    html.indexOf("37_diag_persist.js") >= 0 &&
    html.indexOf("slides-diagram-rules.js") < html.indexOf("33_diag_flow.js") &&
    html.indexOf("37_diag_persist.js") > html.indexOf("38_diag_init.js"),
    "slides shell loads diagram rules/client before modules and persistence after init");

  const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
  const required = [
    "slides-diagrams-saved-to-deck", "slides-diagrams-saving",
    "slides-diagrams-save-failed", "slides-diagrams-save-failed-reason",
    "slides-diagrams-save-offline", "slides-diagrams-error-duplicate",
    "slides-diagrams-error-dangling", "slides-diagrams-error-invalid",
    "slides-diagrams-export-note"
  ];
  locales.forEach(function (locale) {
    const catalog = fs.readFileSync(
      path.join(__dirname, "..", "..", "..", "..", "botlib", "locales", locale, "slides-diagrams.ftl"),
      "utf8"
    );
    required.forEach(function (key) {
      check(catalog.indexOf(key + " = ") >= 0, locale + " contains " + key);
    });
  });

  if (failures.length) {
    console.error("#4850 offline checks failed: " + failures.length + " (passed " + passed + ")");
    process.exit(1);
  }
  console.log("#4850 offline checks passed: " + passed);
})().catch(function (error) {
  console.error(error);
  process.exit(1);
});
