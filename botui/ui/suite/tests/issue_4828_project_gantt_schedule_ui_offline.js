#!/usr/bin/env node
"use strict";
/*
 * #4828 — offline Project Gantt schedule UI wiring regression.
 * Covers preview without network/mutation, WASM-preferred preview with bounded
 * timeout fallback, review UI old/new dates + warnings/refusal codes, explicit
 * confirm payload/base_revision, stale conflict and refused confirm keeping the
 * draft and original task, drag/keyboard wiring and task-sheet fallback.
 *
 * Run: node botui/ui/suite/tests/issue_4828_project_gantt_schedule_ui_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const PROJECT = path.join(ROOT, "botui/ui/suite/project");
const read = (dir, name) => fs.readFileSync(path.join(dir, name), "utf8");
const plain = (value) => JSON.parse(JSON.stringify(value));
const TASK_ID = "00000000-0000-0000-0000-000000000001";
const SECOND_ID = "00000000-0000-0000-0000-000000000002";
const PROJECT_ID = "project-4828";

function element(tag, id) {
  return {
    tagName: tag || "DIV", id: id || "", className: "", innerHTML: "",
    textContent: "", style: {}, hidden: false, attrs: Object.create(null),
    children: [], parentElement: null, scrollTop: 0, checked: true,
    setAttribute(name, value) { this.attrs[name] = String(value); },
    getAttribute(name) { return this.attrs[name] == null ? null : this.attrs[name]; },
    removeAttribute(name) { delete this.attrs[name]; },
    appendChild(child) { child.parentElement = this; this.children.push(child); return child; },
    addEventListener() {}
  };
}

function task(id, name, start, end, extra) {
  return Object.assign({
    id: id, name: name, wbs: "1",
    start_date: start, end_date: end, startDate: start, endDate: end,
    duration_days: 2, percent_complete: 20, outline_level: 1,
    is_milestone: false, is_summary: false, dependencies: [],
    constraint_type: "as_soon_as_possible",
    actual_start_date: start, actual_end_date: end,
    baseline_start_date: start, baseline_end_date: end
  }, extra || {});
}

function updatedTask(original, start, end) {
  return Object.assign({}, plain(original), {
    start_date: start, end_date: end, startDate: start, endDate: end,
    duration_days: 2
  });
}

function makeSandbox(options) {
  options = options || {};
  const tasks = options.tasks ? plain(options.tasks) : [
    task(TASK_ID, "Design", "2026-09-07", "2026-09-08"),
    task(SECOND_ID, "Build", "2026-09-09", "2026-09-10")
  ];
  const statuses = [];
  const renders = [];
  const requests = [];
  let fetchQueue = (options.responses || []).slice();
  const context = {
    console, Promise, Date, Math, JSON, String, Object, Array, RegExp, Number,
    Error, isFinite, isNaN, parseInt, parseFloat, encodeURIComponent,
    decodeURIComponent, setTimeout, clearTimeout, Map, Set
  };
  context.window = context;
  context.globalThis = context;
  const elements = Object.create(null);
  const listeners = { keydown: [], click: [], mousedown: [], mousemove: [], mouseup: [] };
  const status = element("DIV", "project-gantt-preview-status");
  const review = element("SECTION", "project-gantt-schedule-review");
  review.hidden = true;
  const body = element("DIV", "gantt-chart-body");
  const header = element("DIV", "gantt-timeline-header");
  const host = element("DIV", "gantt-view");
  const table = element("DIV");
  ["project-gantt-preview-status", "project-gantt-schedule-review",
    "gantt-chart-body", "gantt-timeline-header", "gantt-view"].forEach((id) => {
    elements[id] = id === "project-gantt-preview-status" ? status
      : id === "project-gantt-schedule-review" ? review
        : id === "gantt-chart-body" ? body
          : id === "gantt-timeline-header" ? header : host;
  });
  context.document = {
    readyState: "complete",
    cookie: "csrf_token=csrf-4828",
    elements: elements,
    listeners: listeners,
    getElementById(id) { return elements[id] || null; },
    querySelector(selector) {
      if (selector === ".gantt-table") return table;
      if (selector === ".project-app") return host;
      return null;
    },
    createElement(tag) { return element(tag); },
    addEventListener(type, fn, capture) {
      if (!listeners[type]) listeners[type] = [];
      listeners[type].push({ fn, capture: !!capture });
    }
  };
  context.GANTT_ROW_HEIGHT = 36;
  context.currentProjectId = PROJECT_ID;
  context.currentTasks = tasks;
  context.currentProjectData = {
    id: PROJECT_ID, revision: 5,
    settings: { hours_per_day: 8 },
    status_date: "2026-09-09"
  };
  context.currentZoom = "day";
  context.applyGanttFilters = function () {};
  context.syncGanttScroll = function () {};
  context.ganttRenderHeader = function () { return '<div class="timeline-day">h</div>'; };
  context.ProjectTaskSheet = {
    state: {
      tasks: tasks, selected: { row: 0, col: 0 }, selectedTaskId: null,
      selectedIds: {}, collapsed: {}, editing: null, cellErrors: {},
      undo: [], redo: []
    },
    render(list) { renders.push(plain(list)); },
    setStatus(message, tone) { statuses.push({ message: String(message), tone: tone || "" }); },
    selectedTask() { return tasks[0] || null; },
    isSummary() { return false; },
    syncGanttSelection() {},
    cellKey(taskId, field) { return String(taskId) + ":" + String(field); },
    bind() {},
    projectLocale() { return "en-US"; }
  };
  context.gbT = function (key, fallback, params) {
    let text = fallback == null ? key : fallback;
    if (params) Object.keys(params).forEach((name) => {
      text = text.split("{" + name + "}").join(String(params[name]))
        .split("{ $" + name + " }").join(String(params[name]));
    });
    return text;
  };
  context.fetch = function (url, init) {
    const method = String((init && init.method) || "GET");
    const bodyValue = init && init.body ? JSON.parse(init.body) : null;
    requests.push({
      url: String(url), method: method, body: bodyValue,
      headers: (init && init.headers) || {},
      credentials: init && init.credentials
    });
    const next = fetchQueue.length ? fetchQueue.shift()
      : { ok: true, status: 200, body: {} };
    return Promise.resolve({
      ok: next.ok !== false, status: next.status || (next.ok === false ? 400 : 200),
      text: () => Promise.resolve(JSON.stringify(next.body))
    });
  };
  vm.createContext(context);
  const scripts = [
    "project-schedule-calendar.js", "project-schedule.js",
    "project-gantt-geometry-normalize.js", "project-gantt-geometry.js",
    "project-gantt-geometry-preview.js", "project-gantt-wasm-codec.js",
    "project-gantt-wasm-render-codec.js", "project-gantt-wasm-client.js"
  ];
  if (options.includeReview !== false) {
    scripts.push("project-gantt-schedule-core.js", "project-gantt-schedule-ui.js",
      "project-gantt-schedule-review.js");
  }
  scripts.push("project-gantt-wasm-render.js", "project-gantt-geometry-render.js",
    "project-task-sheet-edit.js");
  scripts.forEach((name) => {
    vm.runInContext(read(PROJECT, name), context, { filename: name });
  });
  context.setFetchResponses = function (responses) {
    fetchQueue = (responses || []).slice();
    requests.length = 0;
  };
  return {
    context, tasks, statuses, renders, requests, status, review, elements, listeners
  };
}

function wait(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms || 10));
}

function wasmStub(context, options) {
  options = options || {};
  const calls = [];
  context.ProjectGanttWasmClient = {
    createWorkerClient(workerUrl, clientOptions) {
      calls.push({ workerUrl: workerUrl, clientOptions: clientOptions });
      return {
        init(initOptions) {
          calls.push({ initOptions: initOptions });
          if (options.initError) return Promise.reject(new Error("init failed"));
          return Promise.resolve({ protocolVersion: 1 });
        },
        previewDrag(task, startDay, endDay, previewOptions) {
          calls.push({ task, startDay, endDay, previewOptions });
          if (options.hang) return new Promise(() => {});
          if (options.refuse) {
            return Promise.resolve({
              ok: false, refused: true, code: options.refuse,
              task_uid: previewOptions.uid, start_day: startDay, end_day: endDay,
              reason: "WASM refused", applied: false, preview_only: true,
              requires_explicit_commit: true
            });
          }
          return Promise.resolve({
            ok: true, refused: false, task_uid: previewOptions.uid,
            start_day: startDay, end_day: endDay, applied: false,
            preview_only: true, requires_explicit_commit: true
          });
        },
        dispose() {}
      };
    }
  };
  return calls;
}

async function testPreviewNoNetworkAndWasmFallback() {
  const box = makeSandbox();
  const Review = box.context.ProjectGanttScheduleReview;
  const taskId = TASK_ID;
  const beforeTask = JSON.stringify(box.tasks[0]);
  const beforeRevision = box.context.currentProjectData.revision;
  // No Worker exists in the sandbox: the client fails closed to local preview.
  const outcome = await Review.previewNudge(taskId, 1);
  assert.strictEqual(outcome.ok, true);
  assert.strictEqual(outcome.applied, false);
  assert.strictEqual(outcome.preview_only, true);
  assert.strictEqual(outcome.requires_explicit_commit, true);
  assert.strictEqual(outcome.engine, "local");
  assert.strictEqual(box.requests.length, 0, "preview must issue no network request");
  assert.strictEqual(JSON.stringify(box.tasks[0]), beforeTask,
    "preview must not mutate dates, actuals or baselines");
  assert.strictEqual(box.context.currentProjectData.revision, beforeRevision);
  const draft = Review.currentDraft();
  assert.ok(draft);
  assert.strictEqual(draft.baseRevision, 5);
  assert.strictEqual(draft.proposedStartDate, "2026-09-08");
  assert.strictEqual(draft.proposedEndDate, "2026-09-09");
  assert.strictEqual(box.review.hidden, false);
  assert.strictEqual(box.review.getAttribute("data-state"), "review");
  assert.strictEqual(box.review.getAttribute("data-preview-engine"), "local");
  assert.strictEqual(box.review.getAttribute("data-old-start"), "2026-09-07");
  assert.strictEqual(box.review.getAttribute("data-old-end"), "2026-09-08");
  assert.strictEqual(box.review.getAttribute("data-new-start"), "2026-09-08");
  assert.strictEqual(box.review.getAttribute("data-new-end"), "2026-09-09");
  assert.match(box.review.innerHTML, /2026-09-07/);
  assert.match(box.review.innerHTML, /2026-09-08 → 2026-09-09/);
  assert.match(box.review.innerHTML, /data-gantt-schedule-confirm/);
  assert.match(box.review.innerHTML, /data-gantt-schedule-discard/);
  assert.strictEqual(box.status.getAttribute("data-tone"), "info");
  assert.strictEqual(box.status.getAttribute("data-applied"), "false");

  // WASM client preferred when available.
  const wasmBox = makeSandbox();
  const wasmCalls = wasmStub(wasmBox.context);
  const wasmReview = wasmBox.context.ProjectGanttScheduleReview;
  const wasmOutcome = await wasmReview.previewNudge(TASK_ID, 1);
  assert.strictEqual(wasmOutcome.engine, "wasm");
  assert.ok(wasmCalls.some((call) => call.startDay != null));
  assert.strictEqual(wasmBox.requests.length, 0);
  assert.strictEqual(wasmBox.review.getAttribute("data-preview-engine"), "wasm");
  assert.strictEqual(JSON.stringify(wasmBox.tasks[0]), JSON.stringify(box.tasks[0]));

  // Bounded timeout falls back locally; init failure also falls back locally.
  const hangBox = makeSandbox();
  wasmStub(hangBox.context, { hang: true });
  hangBox.context.ProjectGanttScheduleReview.configure({ timeoutMs: 20 });
  const hangOutcome = await hangBox.context.ProjectGanttScheduleReview.previewNudge(TASK_ID, 1);
  assert.strictEqual(hangOutcome.ok, true);
  assert.strictEqual(hangOutcome.engine, "local");
  assert.strictEqual(hangBox.requests.length, 0);

  const failBox = makeSandbox();
  wasmStub(failBox.context, { initError: true });
  const failOutcome = await failBox.context.ProjectGanttScheduleReview.previewNudge(TASK_ID, 1);
  assert.strictEqual(failOutcome.ok, true);
  assert.strictEqual(failOutcome.engine, "local");
  assert.strictEqual(failBox.requests.length, 0);
}

async function testWarningsAndRefusals() {
  const box = makeSandbox();
  const Review = box.context.ProjectGanttScheduleReview;
  const G = box.context.ProjectGanttGeometry;
  const start = G.dateToGanttDay("2026-09-07");
  // End date on Saturday yields the server-compatible end_day_non_working warning.
  const warned = await Review.previewProposal(TASK_ID, start, G.dateToGanttDay("2026-09-12"), {});
  assert.strictEqual(warned.ok, true);
  assert.strictEqual(warned.applied, false);
  assert.deepStrictEqual(plain(Review.currentDraft().warnings), ["end_day_non_working"]);
  assert.match(box.review.innerHTML, /end_day_non_working/);
  assert.strictEqual(box.requests.length, 0);
  Review.discardDraft();
  assert.strictEqual(Review.currentDraft(), null);
  assert.strictEqual(box.review.hidden, true);

  // Non-working start refusal keeps task untouched and uses a typed code.
  const weekend = G.dateToGanttDay("2026-09-12");
  const before = JSON.stringify(box.tasks[0]);
  const refused = await Review.previewProposal(TASK_ID, weekend, weekend + 1, {});
  assert.strictEqual(refused.ok, false);
  assert.strictEqual(refused.refused, true);
  assert.strictEqual(refused.code, "non_working_start");
  assert.strictEqual(box.requests.length, 0);
  assert.strictEqual(JSON.stringify(box.tasks[0]), before);
  assert.strictEqual(box.status.getAttribute("data-tone"), "error");
  assert.strictEqual(box.status.getAttribute("data-refusal-code"), "non_working_start");
  assert.strictEqual(box.review.hidden, true);
  assert.strictEqual(Review.currentDraft(), null);

  const constrained = makeSandbox({
    tasks: [task(TASK_ID, "Imported", "2026-09-07", "2026-09-08", {
      constraint_type: "start_no_earlier_than", constraint_date: "2026-09-07"
    })]
  });
  const constrainedBefore = JSON.stringify(constrained.tasks[0]);
  const unsupported = await constrained.context.ProjectGanttScheduleReview
    .previewNudge(TASK_ID, 1);
  assert.strictEqual(unsupported.refused, true);
  assert.strictEqual(unsupported.code, "unsupported_constraint");
  assert.strictEqual(constrained.requests.length, 0);
  assert.strictEqual(JSON.stringify(constrained.tasks[0]), constrainedBefore);
  assert.strictEqual(constrained.status.getAttribute("data-refusal-code"), "unsupported_constraint");
  assert.match(constrained.status.textContent, /No dates were changed/);
}


module.exports = {
  ROOT, PROJECT, read, plain, TASK_ID, SECOND_ID, PROJECT_ID,
  element, task, updatedTask, makeSandbox, wait, wasmStub,
  testPreviewNoNetworkAndWasmFallback, testWarningsAndRefusals
};

async function main() {
  await testPreviewNoNetworkAndWasmFallback();
  await testWarningsAndRefusals();
  console.log("#4828 project Gantt schedule preview offline checks: PASS");
}

if (require.main === module) {
  main().catch((error) => {
    console.error(error);
    process.exit(1);
  });
}
