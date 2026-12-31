#!/usr/bin/env node
"use strict";
/*
 * #4828 — offline native/WASM/JS parity for Gantt preview (gb_gantt_preview_drag,
 * GBGP1) and render geometry (gb_gantt_render, GBGR1), Project worker/client
 * and bounded/refusal/stale/limit checks. Uses a fake Worker/WASM harness only.
 * Run: node botui/ui/suite/tests/issue_4828_gantt_wasm_parity_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const {
  PROJECT, CODEC, RENDER_CODEC, CLIENT, WORKER_SCRIPT, WASM_BYTES,
  STANDARD_CALENDAR, readFixture, trackedTask, fixtureMap, createFakeWasm,
  createScriptWorker, rejectsCode
} = require("./fixtures/project/project_gantt_wasm_parity_support.js");
const renderFixture = readFixture("gantt-render-parity.txt");
const renderResponses = fixtureMap(renderFixture);
const holidayCalendar = {
  working_weekdays: STANDARD_CALENDAR.working_weekdays, holidays: [0]
};
function renderSchedule() {
  return {
    tasks: [
      { uid: 1, name: "Design", start_day: 1, end_day: 3, is_critical: true,
        baseline: { start_day: 0, end_day: 2 }, actual_start_day: 1, depth: 0,
        constraint: "must_start_on:1" },
      { uid: 2, name: "Build", start_day: 4, end_day: 6, parent_uid: 1, depth: 1,
        constraint: "none" },
      { uid: 3, name: "Milestone", start_day: 7, end_day: 7, is_milestone: true,
        is_critical: true, parent_uid: 1, depth: 1, constraint: "none" },
      { uid: 4, name: "Review", start_day: 8, end_day: 8, depth: 0,
        constraint: "none" }
    ],
    dependencies: [
      { predecessor_uid: 1, successor_uid: 2, kind: "FS", lag_days: 1 },
      { predecessor_uid: 2, successor_uid: 3, kind: "SS", lag_days: 0 }
    ],
    calendar: holidayCalendar
  };
}
function renderView() {
  return {
    visible_start_day: -1, visible_end_day: 9, zoom: "day",
    row_height_css_px: 36, first_visible_row: 0, visible_rows: 40,
    collapsed_uids: [], date_margin_days: 1, row_margin: 1,
    max_days: 120, max_rows: 80
  };
}
function encodeRender(schedule, view, calendar, collapsed) {
  const copy = Object.assign({}, view, { collapsed_uids: collapsed || [] });
  return CODEC.utf8Decode(RENDER_CODEC.encodeRenderRequest(
    Object.assign({}, schedule, calendar ? { calendar: calendar } : {}), copy
  )).replace(/\n$/, "");
}
function testCodecFixtureParity() {
  const cases = readFixture();
  assert.strictEqual(cases.length, 8);
  for (const item of cases) {
    if (item.response.includes("status=error")) {
      assert.throws(
        () => CODEC.decodeResponse(item.response + "\n"),
        (error) => error && error.code === "malformed_encoding"
      );
      assert.throws(
        () => CODEC.decodeResponse(cases[0].response + "\n|extra"),
        (error) => error && error.code === "malformed_encoding"
      );
      continue;
    }
    const decoded = CODEC.decodeResponse(item.response + "\n");
    assert.strictEqual(decoded.task_uid, decoded.uid);
    assert.strictEqual(decoded.applied, false);
    assert.strictEqual(decoded.preview_only, true);
    assert.strictEqual(decoded.requires_explicit_commit, true);
    if (decoded.ok) {
      assert.strictEqual(decoded.refused, false);
      assert.strictEqual(decoded.code, null);
      assert.strictEqual(decoded.preview.applied, false);
    } else {
      assert.strictEqual(decoded.refused, true);
      assert.ok(["unsupported_constraint", "invalid_range", "non_working_start"]
        .includes(decoded.code));
      assert.strictEqual(decoded.refusal.kind, decoded.code);
      assert.ok(decoded.reason.length > 0);
    }
  }
  const encode = (task, start, end, calendar) =>
    CODEC.utf8Decode(CODEC.encodePreviewRequest(task, start, end, calendar))
      .replace(/\n$/, "");
  assert.strictEqual(encode(trackedTask(7), 0, 2, STANDARD_CALENDAR), cases[0].request);
  assert.strictEqual(encode(trackedTask(7), 5, 6, STANDARD_CALENDAR), cases[1].request);
  assert.strictEqual(encode(trackedTask(7), 0, 1, {
    working_weekdays: STANDARD_CALENDAR.working_weekdays, holidays: [0]
  }), cases[2].request);
  assert.strictEqual(encode(trackedTask(7), 3, 2, STANDARD_CALENDAR), cases[3].request);
  assert.strictEqual(encode(trackedTask(9, { constraint_type: "external-only" }),
    1, 2, STANDARD_CALENDAR), cases[4].request);
  assert.strictEqual(encode(trackedTask(8, {
    constraint_type: "must_start_on", constraint_date: "1970-01-05"
  }), 1, 2, STANDARD_CALENDAR), cases[5].request);
  assert.strictEqual(encode(trackedTask(7), 100000001, 100000001, STANDARD_CALENDAR),
    cases[6].request);
  const missingDate = trackedTask(9, { constraint_type: "must_start_on" });
  const encodedMissing = CODEC.encodePreviewRequest(missingDate, 1, 2, STANDARD_CALENDAR);
  const decodedMissing = CODEC.decodeResponse(
    "GBGP1|status=refused|code=unsupported_constraint|task_uid=9|start_day=1|end_day=2|" +
    "preview_only=true|requires_explicit_commit=true|applied=false|reason=" +
    CODEC.hexEncode(CODEC.utf8Encode("MustStartOn without constraint_date")) + "\n"
  );
  assert.strictEqual(decodedMissing.code, "unsupported_constraint");
  assert.ok(CODEC.utf8Decode(encodedMissing).includes("constraint=unsupported:"));
  assert.throws(
    () => CODEC.encodePreviewRequest(trackedTask(7), 0, 1, {
      working_weekdays: [true, true, true], holidays: []
    }),
    (error) => error && error.code === "malformed_encoding"
  );
  assert.throws(
    () => CODEC.encodePreviewRequest(trackedTask(7), 0, 1, {
      working_weekdays: STANDARD_CALENDAR.working_weekdays,
      holidays: new Array(CODEC.MAX_HOLIDAYS + 1).fill(0)
    }),
    (error) => error && error.code === "too_large"
  );
  const forged = cases[0].response.replace("applied=false", "applied=true");
  assert.throws(
    () => CODEC.decodeResponse(forged + "\n"),
    (error) => error && error.code === "malformed_encoding"
  );
}
function testRenderCodecFixtureParity() {
  assert.strictEqual(renderFixture.length, 9);
  for (const item of renderFixture) {
    if (item.response.includes("status=error")) {
      const expected = item.response.split("code=")[1];
      assert.throws(
        () => RENDER_CODEC.decodeRenderResponse(item.response + "\n"),
        (error) => error && error.code === expected
      );
      assert.throws(
        () => RENDER_CODEC.decodeRenderResponse(item.response + "\n|extra"),
        (error) => error && error.code === "malformed_encoding"
      );
      continue;
    }
    const decoded = RENDER_CODEC.decodeRenderResponse(item.response + "\n");
    assert.strictEqual(decoded.ok, true);
    assert.strictEqual(decoded.rendered_rows, decoded.rows.length);
    assert.ok(decoded.rows.length > 0);
    assert.ok(decoded.working_bands.length > 0);
    const forged = item.response.replace("rendered_rows=4", "rendered_rows=5");
    if (forged !== item.response) {
      assert.throws(
        () => RENDER_CODEC.decodeRenderResponse(forged + "\n"),
        (error) => error && error.code === "malformed_encoding"
      );
    }
  }
  const schedule = renderSchedule();
  const view = renderView();
  assert.strictEqual(encodeRender(schedule, view, holidayCalendar), renderFixture[0].request);
  const week = Object.assign({}, view, { zoom: "week", row_margin: 0 });
  assert.strictEqual(encodeRender(schedule, week, STANDARD_CALENDAR, [1]),
    renderFixture[1].request);
  const virtual = Object.assign({}, view, {
    visible_start_day: 0, visible_end_day: 4, first_visible_row: 2,
    visible_rows: 1, date_margin_days: 0, max_rows: 3
  });
  assert.strictEqual(encodeRender(schedule, virtual, STANDARD_CALENDAR),
    renderFixture[2].request);
  const tooMany = Object.assign({}, schedule, {
    tasks: new Array(RENDER_CODEC.MAX_RENDER_TASKS + 1).fill(schedule.tasks[0])
  });
  assert.throws(() => RENDER_CODEC.encodeRenderRequest(tooMany, view),
    (error) => error && error.code === "too_large");
  assert.throws(() => RENDER_CODEC.decodeRenderResponse(
    new Uint8Array(RENDER_CODEC.MAX_RENDER_RESPONSE_BYTES + 1)),
    (error) => error && error.code === "too_large");
}
async function testWorkerAndClientParity() {
  const cases = readFixture();
  const responses = fixtureMap(cases);
  const extraUnsupported = trackedTask(9, {
    constraint_type: "start_no_earlier_than"
  });
  const extraKey = CODEC.utf8Decode(
    CODEC.encodePreviewRequest(extraUnsupported, 1, 2, STANDARD_CALENDAR)
  );
  responses[extraKey] =
    "GBGP1|status=refused|code=unsupported_constraint|task_uid=9|start_day=1|end_day=2|" +
    "preview_only=true|requires_explicit_commit=true|applied=false|reason=" +
    CODEC.hexEncode(CODEC.utf8Encode(
      "task 9 has unsupported constraint: start_no_earlier_than"
    ));
  const fake = createFakeWasm(responses);
  const worker = createScriptWorker({ WebAssembly: fake.WebAssembly });
  const client = CLIENT.createClient(worker, { timeoutMs: 1000 });
  assert.strictEqual(client.isInitialized(), false);
  await rejectsCode(client.previewDrag(trackedTask(7), 0, 2, {
    calendar: STANDARD_CALENDAR
  }), "worker_unavailable");
  const state = await client.init({ wasmBytes: WASM_BYTES });
  assert.deepStrictEqual(state, { protocolVersion: 1 });
  assert.strictEqual(client.isInitialized(), true);
  assert.strictEqual(WASM_BYTES.byteLength, 8, "caller wasm bytes stay intact");
  const task = trackedTask(7, {
    constraint_type: "as_soon_as_possible", percent_complete: 25
  });
  const original = JSON.stringify(task);
  const accepted = await client.previewDrag(task, 0, 2, {
    calendar: STANDARD_CALENDAR
  });
  assert.strictEqual(accepted.ok, true);
  assert.strictEqual(accepted.applied, false);
  const weekend = await client.previewDrag(task, 5, 6, {
    calendar: STANDARD_CALENDAR
  });
  assert.strictEqual(weekend.code, "non_working_start");
  const reversed = await client.previewDrag(task, 3, 2, {
    calendar: STANDARD_CALENDAR
  });
  assert.strictEqual(reversed.code, "invalid_range");
  const holiday = await client.previewDrag(task, 0, 1, {
    calendar: { working_weekdays: STANDARD_CALENDAR.working_weekdays, holidays: [0] }
  });
  assert.strictEqual(holiday.code, "non_working_start");
  const unsupported = await client.previewDrag(trackedTask(9, {
    constraint_type: "start_no_earlier_than"
  }), 1, 2, { calendar: STANDARD_CALENDAR });
  assert.strictEqual(unsupported.code, "unsupported_constraint");
  const viaOption = await client.previewDrag(
    trackedTask(undefined, { constraint_type: "as_soon_as_possible" }),
    0, 2, { uid: 7, calendar: STANDARD_CALENDAR }
  );
  assert.strictEqual(viaOption.task_uid, 7);
  assert.strictEqual(JSON.stringify(task), original,
    "client previews never mutate dates, actuals or baseline");
  for (const item of cases) {
    const requestBytes = CODEC.utf8Encode(item.request + "\n");
    if (item.response.includes("status=error")) {
      await rejectsCode(client.previewRequest(requestBytes), "malformed_encoding");
      continue;
    }
    const decoded = await client.previewRequest(requestBytes);
    assert.strictEqual(decoded.task_uid > 0, true);
    assert.strictEqual(decoded.applied, false);
  }
  assert.ok(fake.stats.previewCalls >= cases.length + 5);
  assert.strictEqual(fake.stats.badFrees, 0);
  assert.strictEqual(fake.stats.liveAllocations, 0);
}
async function testRenderWorkerAndClientParity() {
  const fake = createFakeWasm({}, {}, renderResponses);
  const worker = createScriptWorker({ WebAssembly: fake.WebAssembly });
  const client = CLIENT.createClient(worker, { timeoutMs: 1000 });
  await client.init({ wasmBytes: WASM_BYTES });
  const schedule = renderSchedule();
  const view = renderView();
  const snapshot = JSON.stringify({ schedule, view });
  const geometry = await client.render(schedule, view);
  assert.strictEqual(geometry.ok, true);
  assert.strictEqual(geometry.zoom, "day");
  assert.strictEqual(geometry.px_per_day_milli, 40000);
  assert.deepStrictEqual(geometry.rows.map((row) => row.uid), [1, 2, 3, 4]);
  assert.strictEqual(geometry.rows[2].milestone.visible, true);
  assert.strictEqual(geometry.rows[0].baseline_bar.width_milli_css_px, 120000);
  assert.strictEqual(geometry.working_bands.length, 5);
  assert.strictEqual(geometry.dependency_endpoints.length, 2);
  assert.strictEqual(JSON.stringify({ schedule, view }), snapshot,
    "render never mutates source schedule or view input");
  const encoded = RENDER_CODEC.encodeRenderRequest(schedule, view);
  assert.strictEqual((await client.renderRequest(encoded)).rendered_rows, 4);
  assert.ok(fake.stats.renderCalls >= 2);
  assert.strictEqual(fake.stats.badFrees, 0);
  assert.strictEqual(fake.stats.liveAllocations, 0);
}
async function testRenderFailClosedStaleAndLimits() {
  const encoded = RENDER_CODEC.encodeRenderRequest(renderSchedule(), renderView());
  const missing = createFakeWasm({}, { missingExport: "gb_gantt_render" });
  const legacy = CLIENT.createClient(
    createScriptWorker({ WebAssembly: missing.WebAssembly }), { timeoutMs: 1000 }
  );
  assert.deepStrictEqual(await legacy.init({ wasmBytes: WASM_BYTES }),
    { protocolVersion: 1 });
  await rejectsCode(legacy.renderRequest(encoded), "worker_unavailable");
  const trap = createFakeWasm({}, { renderTrap: true, renderResponses });
  const trapClient = CLIENT.createClient(
    createScriptWorker({ WebAssembly: trap.WebAssembly }), { timeoutMs: 1000 }
  );
  await trapClient.init({ wasmBytes: WASM_BYTES });
  await rejectsCode(trapClient.renderRequest(encoded), "worker_unavailable");
  assert.strictEqual(trap.stats.badFrees, 0);
  assert.strictEqual(trap.stats.liveAllocations, 0);
  const listeners = [];
  const sent = [];
  const manualWorker = {
    addEventListener(type, fn) { if (type === "message") listeners.push(fn); },
    removeEventListener() {},
    postMessage(message) { sent.push(message); }
  };
  const manual = CLIENT.createClient(manualWorker, { timeoutMs: 1000 });
  const initPromise = manual.init({ wasmBytes: WASM_BYTES });
  listeners.forEach((fn) => fn({ data: {
    type: "project-gantt-init-ok", requestId: sent[0].requestId, protocolVersion: 1
  } }));
  await initPromise;
  const pendingRender = manual.render(renderSchedule(), renderView());
  const renderMessage = sent[sent.length - 1];
  listeners.forEach((fn) => fn({ data: {
    type: "project-gantt-render-response", requestId: "stale-gp-0",
    output: new Uint8Array([1, 2, 3])
  } }));
  listeners.forEach((fn) => fn({ data: {
    type: "project-gantt-render-response", requestId: renderMessage.requestId,
    output: CODEC.utf8Encode(renderFixture[0].response + "\n")
  } }));
  const staleResult = await pendingRender;
  assert.strictEqual(staleResult.rendered_rows, 4, "stale reply is ignored");
  const previewCase = readFixture()[0];
  const pendingPreview = manual.previewRequest(CODEC.utf8Encode(previewCase.request + "\n"));
  const previewMessage = sent[sent.length - 1];
  listeners.forEach((fn) => fn({ data: {
    type: "project-gantt-preview-response", requestId: "stale-gp-preview",
    output: new Uint8Array([255])
  } }));
  listeners.forEach((fn) => fn({ data: {
    type: "project-gantt-error", requestId: "stale-gp-preview",
    code: "malformed_encoding", message: "stale"
  } }));
  listeners.forEach((fn) => fn({ data: {
    type: "project-gantt-preview-response", requestId: previewMessage.requestId,
    output: CODEC.utf8Encode(previewCase.response + "\n")
  } }));
  const stalePreview = await pendingPreview;
  assert.strictEqual(stalePreview.ok, true, "stale preview reply is ignored");
  assert.strictEqual(stalePreview.applied, false);
  const oversized = new Uint8Array(CODEC.MAX_MESSAGE_BYTES + 1);
  const spawned = createFakeWasm({}, {}, renderResponses);
  const limitClient = CLIENT.createClient(
    createScriptWorker({ WebAssembly: spawned.WebAssembly }), { timeoutMs: 1000 }
  );
  await limitClient.init({ wasmBytes: WASM_BYTES });
  await rejectsCode(limitClient.renderRequest(oversized), "too_large");
  await rejectsCode(limitClient.renderRequest(new Uint8Array(0)), "malformed_encoding");
  const tooMany = Object.assign({}, renderSchedule(), {
    tasks: new Array(RENDER_CODEC.MAX_RENDER_TASKS + 1).fill(renderSchedule().tasks[0])
  });
  await rejectsCode(limitClient.render(tooMany, renderView()), "too_large");
}
async function testFailClosedAndBounds() {
  const cases = readFixture();
  const responses = fixtureMap(cases);
  assert.throws(
    () => CLIENT.createClient(null),
    (error) => error && error.code === "worker_unavailable"
  );
  const fake = createFakeWasm(responses);
  const worker = createScriptWorker({ WebAssembly: fake.WebAssembly });
  const client = CLIENT.createClient(worker, { timeoutMs: 1000 });
  await rejectsCode(client.init({}), "malformed_encoding");
  await rejectsCode(client.init({
    wasmUrl: "/suite/js/botooxml.wasm", wasmBytes: WASM_BYTES
  }), "malformed_encoding");
  await rejectsCode(client.init({ wasmBytes: new Uint8Array(0) }), "malformed_encoding");
  await rejectsCode(client.init({ wasmUrl: "bad\nurl" }), "malformed_encoding");
  await rejectsCode(client.init({ wasmBytes: new Uint8Array(7) }), "malformed_encoding");
  assert.strictEqual(worker.sent.length, 0);
  const wrongVersion = createFakeWasm(responses, { protocolVersion: 2 });
  const versionClient = CLIENT.createClient(
    createScriptWorker({ WebAssembly: wrongVersion.WebAssembly }), { timeoutMs: 1000 }
  );
  await rejectsCode(versionClient.init({ wasmBytes: WASM_BYTES }), "unsupported_protocol");
  const missingExport = createFakeWasm(responses, { missingExport: "gb_gantt_preview_drag" });
  const missingClient = CLIENT.createClient(
    createScriptWorker({ WebAssembly: missingExport.WebAssembly }), { timeoutMs: 1000 }
  );
  await rejectsCode(missingClient.init({ wasmBytes: WASM_BYTES }), "worker_unavailable");
  const previewTrap = createFakeWasm(responses, { previewTrap: true });
  const trapClient = CLIENT.createClient(
    createScriptWorker({ WebAssembly: previewTrap.WebAssembly }), { timeoutMs: 1000 }
  );
  await trapClient.init({ wasmBytes: WASM_BYTES });
  await rejectsCode(
    trapClient.previewRequest(CODEC.utf8Encode(cases[0].request + "\n")),
    "worker_unavailable"
  );
  assert.strictEqual(previewTrap.stats.badFrees, 0);
  assert.strictEqual(previewTrap.stats.liveAllocations, 0);
  const direct = createScriptWorker({ WebAssembly: fake.WebAssembly });
  direct.messageListeners[0]({ data: { type: "bogus", requestId: "r1" } });
  assert.strictEqual(direct.outgoing[direct.outgoing.length - 1].code, "malformed_encoding");
  direct.messageListeners[0]({ data: {
    type: "project-gantt-preview", requestId: "r2",
    input: new Uint8Array([1]).buffer
  } });
  assert.strictEqual(direct.outgoing[direct.outgoing.length - 1].code, "worker_unavailable");
}
function browserContext(includeRenderCodec) {
  const context = {
    console, Promise, Date, Math, JSON, String, Object, Array, RegExp, Number,
    Error, isFinite, isNaN, parseInt, parseFloat, setTimeout, clearTimeout
  };
  context.window = context;
  context.globalThis = context;
  context.self = context;
  vm.createContext(context);
  const scripts = ["project-gantt-wasm-codec.js"];
  if (includeRenderCodec !== false) scripts.push("project-gantt-wasm-render-codec.js");
  scripts.push("project-gantt-wasm-client.js");
  scripts.forEach((name) => {
    vm.runInContext(fs.readFileSync(path.join(PROJECT, name), "utf8"), context, {
      filename: name
    });
  });
  return context;
}
async function testBrowserMainThreadRenderCodecWiring() {
  const context = browserContext(true);
  assert.ok(context.ProjectGanttWasmCodec);
  assert.ok(context.ProjectGanttWasmRenderCodec);
  assert.ok(context.ProjectGanttWasmClient);
  assert.strictEqual(context.ProjectGanttWasmCodec.MAX_RENDER_TASKS,
    RENDER_CODEC.MAX_RENDER_TASKS);
  const schedule = renderSchedule();
  const view = renderView();
  const encoded = context.ProjectGanttWasmCodec.encodeRenderRequest(schedule, view);
  assert.strictEqual(CODEC.utf8Decode(encoded).replace(/\n$/, ""),
    encodeRender(schedule, view, holidayCalendar));
  const decoded = context.ProjectGanttWasmCodec.decodeRenderResponse(
    renderFixture[0].response + "\n"
  );
  assert.strictEqual(decoded.ok, true);
  assert.strictEqual(decoded.rendered_rows, 4);

  const cases = readFixture();
  const responses = fixtureMap(cases);
  const fake = createFakeWasm(responses, {}, renderResponses);
  let workerUrl = null;
  context.Worker = function (url) {
    workerUrl = String(url);
    return createScriptWorker({ WebAssembly: fake.WebAssembly });
  };
  const client = context.ProjectGanttWasmClient.createWorkerClient(
    "/suite/project/project-gantt-wasm-worker.js", { timeoutMs: 1000 }
  );
  assert.strictEqual(workerUrl, "/suite/project/project-gantt-wasm-worker.js");
  const state = await client.init({ wasmBytes: WASM_BYTES });
  assert.deepStrictEqual(JSON.parse(JSON.stringify(state)), { protocolVersion: 1 });
  const previewBytes = CODEC.utf8Encode(cases[0].request + "\n");
  const preview = await client.previewRequest(previewBytes);
  assert.strictEqual(preview.ok, true);
  assert.strictEqual(preview.applied, false);
  const drag = await client.previewDrag(trackedTask(7), 0, 2, {
    calendar: STANDARD_CALENDAR
  });
  assert.strictEqual(drag.ok, true);
  assert.strictEqual(drag.applied, false);
  const snapshot = JSON.stringify({ schedule, view });
  const geometry = await client.render(schedule, view);
  assert.strictEqual(geometry.ok, true);
  assert.strictEqual(geometry.rendered_rows, 4);
  assert.strictEqual((await client.renderRequest(encoded)).rendered_rows, 4);
  assert.strictEqual(JSON.stringify({ schedule, view }), snapshot,
    "browser render never mutates the schedule or view");
  assert.strictEqual(fake.stats.badFrees, 0);
  assert.strictEqual(fake.stats.liveAllocations, 0);

  // Legacy WASM without gb_gantt_render: preview still works, render fails
  // closed with the explicit missing-export detail and no mutation/fallback.
  const legacyFake = createFakeWasm(responses, { missingExport: "gb_gantt_render" });
  const legacyWorker = createScriptWorker({ WebAssembly: legacyFake.WebAssembly });
  const legacy = context.ProjectGanttWasmClient.createClient(legacyWorker, {
    timeoutMs: 1000
  });
  await legacy.init({ wasmBytes: WASM_BYTES });
  const legacySnapshot = JSON.stringify({ schedule, view });
  const missingRender = await rejectsCode(legacy.render(schedule, view), "worker_unavailable");
  assert.match(String(missingRender.detail || ""),
    /missing Gantt WASM export gb_gantt_render/);
  const missingRequest = await rejectsCode(
    legacy.renderRequest(encoded), "worker_unavailable"
  );
  assert.match(String(missingRequest.detail || ""), /gb_gantt_render/);
  assert.strictEqual(JSON.stringify({ schedule, view }), legacySnapshot,
    "missing render export must not fall back to mutating the schedule");
  assert.strictEqual(legacyFake.stats.renderCalls, 0);
  assert.strictEqual((await legacy.previewRequest(previewBytes)).ok, true);
  assert.strictEqual(legacyFake.stats.badFrees, 0);
  assert.strictEqual(legacyFake.stats.liveAllocations, 0);

  // Without the render codec script, main-thread render fails closed too.
  const missingContext = browserContext(false);
  assert.strictEqual(missingContext.ProjectGanttWasmRenderCodec, undefined);
  assert.throws(
    () => missingContext.ProjectGanttWasmCodec.encodeRenderRequest(schedule, view),
    (error) => error && error.code === "worker_unavailable" &&
      /render-codec/.test(String(error.detail || ""))
  );
  const noRender = missingContext.ProjectGanttWasmClient.createClient(
    createScriptWorker({ WebAssembly: fake.WebAssembly }), { timeoutMs: 1000 }
  );
  await noRender.init({ wasmBytes: WASM_BYTES });
  const noRenderSnapshot = JSON.stringify({ schedule, view });
  const noRenderError = await rejectsCode(
    noRender.render(schedule, view), "worker_unavailable"
  );
  assert.match(String(noRenderError.detail || ""), /render codec unavailable/);
  await rejectsCode(noRender.renderRequest(encoded), "worker_unavailable");
  assert.strictEqual(JSON.stringify({ schedule, view }), noRenderSnapshot);
}
function testStaticWiring() {
  const html = fs.readFileSync(path.join(PROJECT, "project.html"), "utf8");
  const wasmScripts = Array.from(
    html.matchAll(/<script[^>]+src="([^"]*project-gantt-wasm[^"]*)"/g)
  ).map((match) => path.basename(match[1].split("?")[0]));
  assert.deepStrictEqual(wasmScripts, [
    "project-gantt-wasm-codec.js",
    "project-gantt-wasm-render-codec.js",
    "project-gantt-wasm-client.js",
    "project-gantt-wasm-render.js"
  ]);
  assert.ok(html.includes("project-gantt-wasm-render-codec.js"));
  assert.ok(html.includes("project-gantt-wasm-client.js"));
  assert.ok(html.indexOf("project-gantt-wasm-codec.js") <
    html.indexOf("project-gantt-wasm-render-codec.js"));
  assert.ok(html.indexOf("project-gantt-wasm-render-codec.js") <
    html.indexOf("project-gantt-wasm-client.js"));
  assert.ok(html.indexOf("project-gantt-wasm-client.js") <
    html.indexOf("project-gantt-wasm-render.js"));
  const wasmRender = fs.readFileSync(
    path.join(PROJECT, "project-gantt-wasm-render.js"), "utf8");
  assert.ok(wasmRender.includes("renderWithEngine"));
  assert.ok(wasmRender.includes("decodedGeometry"));
  const client = fs.readFileSync(path.join(PROJECT, "project-gantt-wasm-client.js"), "utf8");
  assert.ok(client.includes("previewDrag"));
  assert.ok(client.includes("renderRequest"));
  assert.ok(!client.includes("PUT") && !client.includes("POST"));
  assert.ok(!client.includes("fetch("));
  const worker = fs.readFileSync(WORKER_SCRIPT, "utf8");
  assert.ok(worker.includes("gb_gantt_preview_drag"));
  assert.ok(worker.includes("gb_gantt_render"));
  assert.ok(worker.includes("project-gantt-wasm-render-codec.js"));
  assert.ok(!worker.includes("document."));
  const renderCodec = fs.readFileSync(
    path.join(PROJECT, "project-gantt-wasm-render-codec.js"), "utf8"
  );
  assert.ok(renderCodec.includes("decodeRenderResponse"));
  assert.ok(!renderCodec.includes("document."));
}
async function main() {
  testCodecFixtureParity();
  testRenderCodecFixtureParity();
  await testWorkerAndClientParity();
  await testRenderWorkerAndClientParity();
  await testRenderFailClosedStaleAndLimits();
  await testFailClosedAndBounds();
  await testBrowserMainThreadRenderCodecWiring();
  testStaticWiring();
  console.log("#4828 Gantt WASM native/worker/client parity offline checks: PASS");
}
main().catch((error) => {
  console.error(error);
  process.exit(1);
});
