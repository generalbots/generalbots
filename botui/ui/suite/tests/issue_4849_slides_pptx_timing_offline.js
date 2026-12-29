#!/usr/bin/env node
"use strict";
/*
 * #4849 — offline regression for native PPTX timing export, shared Rust/WASM
 * timeline planning, worker fallback/late-response safety and API validation.
 * Run: node botui/ui/suite/tests/issue_4849_slides_pptx_timing_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const SLIDES = path.join(ROOT, "botui", "ui", "suite", "slides");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const rules = require(path.join(SLIDES, "slides-timeline-rules.js"));
const clientApi = require(path.join(SLIDES, "slides-timeline-client.js"));

const toolbar = read("botui/ui/suite/slides/modules/08_toolbar.js");
assert.ok(
  toolbar.includes("function discloseAnimationExport(exportFormat)") &&
    toolbar.includes('if (exportFormat === "pptx") return;'),
  "PPTX export skips the omitted-timing warning"
);
assert.ok(toolbar.includes("discloseAnimationExport(format);"), "export passes format");
assert.ok(
  toolbar.includes(
    "Animation timing and slide transitions are included in PPTX; this export format does not include them."
  ),
  "non-PPTX warning explains that PPTX carries timing"
);
assert.ok(
  !toolbar.includes("Animation timing and slide transitions stay in the deck; this export does not include them."),
  "stale all-formats omission claim is gone"
);

const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
for (const locale of locales) {
  const catalog = read("botlib/locales/" + locale + "/slides-animation.ftl");
  assert.ok(
    catalog.includes("slides-export-animations-omitted =") &&
      !catalog.includes("stay in the deck; this export does not include them."),
    locale + " catalog carries the updated PPTX disclosure"
  );
  assert.ok(
    catalog.includes("slides-anim-status-invalid-duration =") &&
      catalog.includes("slides-anim-status-invalid-delay ="),
    locale + " catalog carries animation input validation strings"
  );
  assert.ok(
    read("botlib/locales/" + locale + "/office-save.ftl").includes("office-save-reason-timing-change ="),
    locale + " catalog names the timing-change rebuild reason"
  );
}

const exportSource = read("botserver/crates/botslides/src/pptx/export.rs");
assert.ok(
  exportSource.includes("timing_export::transition_xml(slide)") &&
    exportSource.includes("timing_export::timing_xml(&plan)") &&
    exportSource.includes("timing_plan_for_slide(slide, &emitted)") &&
    exportSource.includes("plan_slide_timeline"),
  "rebuilt slide parts use the shared planner for timing XML"
);
const preserveExportSource = read("botserver/crates/botslides/src/pptx/preserve_export.rs");
assert.ok(
  preserveExportSource.includes("fn has_authored_timing(") &&
    preserveExportSource.includes('reason = Some("timing_change")'),
  "a preserved package with authored timing is rebuilt as timing_change"
);
const outcomeSource = read("botui/ui/suite/js/office-save-outcome.js");
assert.ok(
  outcomeSource.includes(
    'timing_change: ["office-save-reason-timing-change", "animation and transition timing changed"]'
  ),
  "shared save outcome maps timing_change to a localized reason"
);
const timingSource = read("botserver/crates/botslides/src/pptx/timing_export.rs");
assert.ok(
  timingSource.includes("<p:transition") &&
    timingSource.includes("<p:timing>") &&
    timingSource.includes("<p:animEffect") &&
    timingSource.includes("<p:spTgt") &&
    timingSource.includes("<p:bldP") &&
    timingSource.includes("TimelinePlan"),
  "timing export writes native transition and ordered effect nodes from the plan"
);
const timelineRust = read("botserver/crates/botslides/src/timeline.rs");
assert.ok(
  timelineRust.includes("pub fn plan_slide_timeline(") &&
    timelineRust.includes("gb-slide-timeline-v1") &&
    timelineRust.includes("checked_add") &&
    timelineRust.includes("invalid-duration") &&
    timelineRust.includes("missing-target") &&
    timelineRust.includes("duplicate-target"),
  "shared Rust planner owns checked integer-ms planning and validation"
);
const wasmLib = read("botserver/crates/botslides/timeline-wasm/src/lib.rs");
const wasmCargo = read("botserver/crates/botslides/timeline-wasm/Cargo.toml");
assert.ok(
  wasmLib.includes('#[path = "../../src/timeline.rs"]') &&
    wasmLib.includes("gb_slide_timeline_plan") &&
    wasmLib.includes("plan_slide_timeline") &&
    wasmCargo.includes("botslides-timeline-wasm") &&
    wasmCargo.includes("cdylib"),
  "WASM leaf crate compiles the same Rust timeline module"
);
const workflow = read(".github/workflows/botooxml-wasm-artifact.yml");
assert.ok(
  workflow.includes("timeline-wasm/Cargo.toml") && workflow.includes("slides-timeline.wasm"),
  "office WASM artifact workflow builds slides-timeline.wasm"
);
const validationSource = read("botserver/crates/botslides/src/timing_validate.rs");
assert.ok(
  validationSource.includes("parse_animations_payload") &&
    validationSource.includes("validate_slide_timeline") &&
    validationSource.includes("duplicate-target") &&
    validationSource.includes("invalid-delay") &&
    validationSource.includes("missing-target"),
  "API timing validation shares planner refusal codes"
);
const elementOps = read("botserver/crates/botslides/src/handlers/slides/element_ops.rs");
assert.ok(
  elementOps.includes('"Animations saved"') &&
    elementOps.includes("timing_refusal") &&
    elementOps.includes("parse_animations_payload") &&
    !elementOps.includes("fn animations_from_payload("),
  "element update refuses invalid animation payloads instead of sanitizing"
);
const saveSource = read("botserver/crates/botslides/src/handlers/presentations/save.rs");
assert.ok(
  saveSource.includes("validate_slides(&presentation.slides)") &&
    saveSource.includes("refusing invalid slide timing"),
  "save route validates duplicate element ids"
);

const html = read("botui/ui/suite/slides/slides.html");
assert.ok(
  html.indexOf("slides-timeline-rules.js") >= 0 &&
    html.indexOf("slides-timeline-client.js") >= 0 &&
    html.indexOf("slides-timeline-rules.js") < html.indexOf("slides-timeline-client.js") &&
    html.indexOf("slides-timeline-client.js") < html.indexOf("modules/14_anim_state.js"),
  "slides shell loads timeline rules and client before animation modules"
);
const engine = read("botui/ui/suite/slides/modules/15_anim_engine.js");
assert.ok(
  engine.includes("window.planSlideTimeline") &&
    engine.includes("GBSlidesTimelineClient") &&
    engine.includes("plannerInput") &&
    engine.includes("MAX_PLAN_CACHE") &&
    engine.includes("injectTimelineResponse") &&
    !engine.includes("if (fx.start === \"click\" || i === 0) groupEnd = end;"),
  "animation engine uses the shared planner, worker cache and cache keys per revision"
);
const persist = read("botui/ui/suite/slides/modules/14b_anim_persist.js");
assert.ok(
  persist.includes("payload.target_id = fx.elementId") &&
    persist.includes("GBSlidesTimelineRules.orderEffects(found)"),
  "persistence sends target ids and normalizes hydrated effect order"
);
const animState = read("botui/ui/suite/slides/modules/14_anim_state.js");
assert.ok(
  animState.includes("GBSlidesTimelineRules.orderEffects(next)"),
  "effect-list edits keep click/after dependency order"
);

function abInput(reversed) {
  const elements = reversed
    ? [{ id: "el-b", shape_id: 2 }, { id: "el-a", shape_id: 3 }]
    : [{ id: "el-a", shape_id: 2 }, { id: "el-b", shape_id: 3 }];
  const effects = [
    { id: "fx-a", target_id: "el-a", effect: "fade", trigger: "on_click", duration_ms: 500, delay_ms: 0 },
    { id: "fx-b", target_id: "el-b", effect: "fade", trigger: "after_previous", duration_ms: 300, delay_ms: 200 }
  ];
  if (reversed) effects.reverse();
  return { elements, effects };
}

for (const reversed of [false, true]) {
  const plan = rules.plan(abInput(reversed));
  assert.strictEqual(plan.ok, true, "valid A/B plan");
  assert.strictEqual(plan.saved, false, "planner never claims a save");
  assert.strictEqual(plan.total_ms, 1000);
  assert.strictEqual(plan.effects.length, 2);
  assert.strictEqual(plan.effects[0].target_id, "el-a");
  assert.strictEqual(plan.effects[0].shape_id, reversed ? 3 : 2);
  assert.deepStrictEqual([plan.effects[0].start_ms, plan.effects[0].end_ms], [0, 500]);
  assert.strictEqual(plan.effects[0].node_type, "clickEffect");
  assert.strictEqual(plan.effects[1].target_id, "el-b");
  assert.strictEqual(plan.effects[1].shape_id, reversed ? 2 : 3);
  assert.deepStrictEqual([plan.effects[1].start_ms, plan.effects[1].end_ms], [700, 1000]);
  assert.strictEqual(plan.effects[1].node_type, "afterEffect");
  assert.strictEqual(plan.effects[1].delay_ms, 200);
  assert.strictEqual(plan.effects[1].duration_ms, 300);
  assert.strictEqual(plan.effects[0].group_index, plan.effects[1].group_index);
}

const baseElements = [{ id: "el-a", shape_id: 2 }];
const refusals = [
  [{ animation_type: "fade", trigger: "on_click", duration_ms: 0, delay_ms: -2 }, "invalid-duration"],
  [{ target_id: "el-a", effect: "fade", trigger: "on_click", duration_ms: 500, delay_ms: -2 }, "invalid-delay"],
  [{ target_id: "el-a", effect: "spiral", trigger: "on_click", duration_ms: 500, delay_ms: 0 }, "unsupported-effect"],
  [{ target_id: "missing", effect: "fade", trigger: "on_click", duration_ms: 500, delay_ms: 0 }, "missing-target"],
  [{ target_id: "el-a", effect: "fade", trigger: "bounce", duration_ms: 500, delay_ms: 0 }, "unsupported-trigger"]
];
for (const [effect, code] of refusals) {
  assert.strictEqual(rules.plan({ elements: baseElements, effects: [effect] }).code, code);
}
assert.strictEqual(
  rules.plan({ elements: [{ id: "x", shape_id: 2 }, { id: "x", shape_id: 3 }], effects: [] }).code,
  "duplicate-target"
);
assert.strictEqual(
  rules.plan({ elements: baseElements, effects: [
    { id: "same", target_id: "el-a", effect: "fade", trigger: "on_click", duration_ms: 500, delay_ms: 0 },
    { id: "same", target_id: "el-a", effect: "fade", trigger: "on_click", duration_ms: 500, delay_ms: 0 }
  ] }).code,
  "duplicate-effect"
);
const reversedEffects = [
  { id: "fx-b", elementId: "el-b", start: "after", effect: "fade", duration: 300, delay: 200 },
  { id: "fx-a", elementId: "el-a", start: "click", effect: "fade", duration: 500, delay: 0 }
];
assert.deepStrictEqual(
  rules.orderEffects(reversedEffects).map((fx) => fx.id),
  ["fx-a", "fx-b"],
  "leading after/with effects move behind the first click"
);

function fakeWorker() {
  return {
    messages: [],
    listeners: {},
    postMessage: function (message) { this.messages.push(message); },
    addEventListener: function (type, fn) { this.listeners[type] = fn; }
  };
}
const worker = fakeWorker();
const client = clientApi.createClient({ worker, revision: 7 });
const record = client.plan(abInput(true), 7);
assert.strictEqual(worker.messages.length, 1);
assert.strictEqual(worker.messages[0].type, "gb-timeline-plan");
assert.strictEqual(record.saved, false);
assert.strictEqual(record.done, false);
const requestText = rules.encodeInput(abInput(true));
const expectedText = rules.planText(requestText);
const response = client.receive({
  type: "gb-timeline-response", requestId: record.requestId, revision: 7,
  output: expectedText, saved: true, mode: "wasm"
});
assert.strictEqual(response, record);
assert.strictEqual(response.source, "worker");
assert.strictEqual(response.saved, false, "worker reply cannot claim a save");
assert.strictEqual(response.output, expectedText);
assert.strictEqual(response.plan.total_ms, 1000);
const later = client.plan(abInput(false), 8);
assert.strictEqual(client.receive({
  type: "gb-timeline-response", requestId: record.requestId, revision: 7, output: expectedText
}), null, "late response from an old revision is ignored");
assert.strictEqual(later.revision, 8);
const current = client.receive({
  type: "gb-timeline-response", requestId: later.requestId, revision: 8,
  output: rules.planText(rules.encodeInput(abInput(false))), saved: true
});
assert.strictEqual(current, later);
assert.strictEqual(current.saved, false);

const disabledWorker = fakeWorker();
const disabledClient = clientApi.createClient({ worker: disabledWorker, revision: 3 });
const pending = disabledClient.plan(abInput(true), 3);
const inputBefore = pending.input;
disabledClient.disable();
assert.strictEqual(pending.done, true);
assert.strictEqual(pending.source, "fallback");
assert.strictEqual(pending.saved, false);
assert.strictEqual(pending.input, inputBefore, "disable preserves the user's input");
assert.strictEqual(pending.plan.total_ms, 1000, "fallback computes the same schedule");
assert.strictEqual(disabledClient.receive({
  type: "gb-timeline-response", requestId: pending.requestId, revision: 3,
  output: expectedText, saved: true
}), null, "late reply after disable cannot claim a save");
const noWorker = clientApi.createClient({ disabled: true }).plan(abInput(false), 1);
assert.strictEqual(noWorker.source, "fallback");
assert.strictEqual(noWorker.saved, false);

async function checkWasmAndWorker() {
  const wasmBytes = fs.readFileSync(path.join(SLIDES, "slides-timeline.wasm"));
  const instantiated = await WebAssembly.instantiate(wasmBytes, {});
  const exports = instantiated.instance.exports;
  function planWithWasm(text) {
    const encoded = new TextEncoder().encode(text);
    const inputPtr = exports.gb_slide_timeline_alloc(encoded.length);
    const outputPtr = exports.gb_slide_timeline_alloc(262144);
    assert.ok(inputPtr > 0 && outputPtr > 0, "wasm allocates bounded buffers");
    new Uint8Array(exports.memory.buffer).set(encoded, inputPtr);
    const written = exports.gb_slide_timeline_plan(inputPtr, encoded.length, outputPtr, 262144);
    assert.ok(written > 0, "wasm returns output bytes");
    return new TextDecoder().decode(new Uint8Array(exports.memory.buffer, outputPtr, written));
  }
  assert.strictEqual(exports.gb_slide_timeline_protocol_version(), 1);
  const parityCases = [
    abInput(false), abInput(true),
    { elements: baseElements, effects: [{ id: "x", target_id: "el-a", effect: "spiral", trigger: "click", duration_ms: 500, delay_ms: 0 }] },
    { elements: baseElements, effects: [{ id: "x", target_id: "el-a", effect: "fade", trigger: "click", duration_ms: 500, delay_ms: -2 }] },
    { elements: baseElements, effects: [{ id: "x", target_id: "missing", effect: "fade", trigger: "click", duration_ms: 500, delay_ms: 0 }] },
    { elements: [{ id: "x", shape_id: 2 }, { id: "x", shape_id: 3 }], effects: [] }
  ];
  for (const input of parityCases) {
    const text = rules.encodeInput(input);
    assert.strictEqual(planWithWasm(text), rules.planText(text), "native rules and shipped WASM agree");
  }

  const workerSource = read("botui/ui/suite/slides/slides-timeline-worker.js");
  assert.ok(
    workerSource.includes("gb_slide_timeline_plan") && workerSource.includes("saved: false"),
    "worker calls the shared WASM export and never saves"
  );
  const messages = [];
  const scope = {
    GBSlidesTimelineRules: rules,
    location: { href: "https://example.test/suite/slides/slides-timeline-worker.js" },
    postMessage: (message) => messages.push(message),
    importScripts: () => {},
    fetch: async () => ({ ok: true, arrayBuffer: async () => wasmBytes.buffer.slice(wasmBytes.byteOffset, wasmBytes.byteOffset + wasmBytes.byteLength) }),
    TextEncoder, TextDecoder, WebAssembly,
    setTimeout, clearTimeout
  };
  scope.self = scope;
  vm.createContext(scope);
  vm.runInContext(workerSource, scope, { filename: "slides-timeline-worker.js" });
  scope.onmessage({ data: { type: "gb-timeline-plan", requestId: "w-1", revision: 2, input: requestText } });
  for (let i = 0; i < 50 && !messages.length; i += 1) {
    await new Promise((resolve) => setTimeout(resolve, 10));
  }
  assert.strictEqual(messages.length, 1, "worker responds once");
  assert.strictEqual(messages[0].type, "gb-timeline-response");
  assert.strictEqual(messages[0].output, expectedText);
  assert.strictEqual(messages[0].saved, false);
  assert.strictEqual(messages[0].mode, "wasm");
  assert.strictEqual(messages[0].preview, true);

  const fallbackMessages = [];
  const fallbackScope = {
    GBSlidesTimelineRules: rules,
    location: { href: "https://example.test/suite/slides/slides-timeline-worker.js" },
    postMessage: (message) => fallbackMessages.push(message),
    importScripts: () => {},
    fetch: async () => ({ ok: false }),
    TextEncoder, TextDecoder, WebAssembly,
    setTimeout, clearTimeout
  };
  fallbackScope.self = fallbackScope;
  vm.createContext(fallbackScope);
  vm.runInContext(workerSource, fallbackScope, { filename: "slides-timeline-worker.js" });
  fallbackScope.onmessage({ data: { type: "gb-timeline-plan", requestId: "w-2", revision: 3, input: requestText } });
  for (let i = 0; i < 50 && !fallbackMessages.length; i += 1) {
    await new Promise((resolve) => setTimeout(resolve, 10));
  }
  assert.strictEqual(fallbackMessages.length, 1, "worker falls back when WASM is unavailable");
  assert.strictEqual(fallbackMessages[0].mode, "rules");
  assert.strictEqual(fallbackMessages[0].output, expectedText);
  assert.strictEqual(fallbackMessages[0].saved, false);
  fallbackScope.onmessage({ data: { type: "gb-timeline-cancel", requestId: "w-3" } });
  fallbackScope.onmessage({ data: { type: "gb-timeline-plan", requestId: "w-3", revision: 3, input: requestText } });
  assert.strictEqual(fallbackMessages.length, 1, "worker drops cancelled plan");
  fallbackScope.onmessage({ data: { type: "gb-timeline-unknown", requestId: "w-4" } });
  assert.strictEqual(fallbackMessages.length, 2);
  assert.strictEqual(fallbackMessages[1].type, "gb-timeline-error");
  assert.strictEqual(fallbackMessages[1].saved, false);
}

checkWasmAndWorker().then(() => {
  console.log("issue_4849_slides_pptx_timing_offline: ok");
}).catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
