#!/usr/bin/env node
"use strict";
/*
 * #4530 — epic-level integration check for Timeclock ↔ Tasks ↔ Project:
 * runtime workday endpoints, Tasks inspector allocation controls, Timeclock
 * workday view and localized strings in all ten catalogs.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const allocationJs = read("botui/ui/suite/tasks/tasks-allocation.js");
assert.match(allocationJs, /window\.GBTasksAllocation = \{ render: render, refresh: load \}/);
assert.match(allocationJs, /\/api\/timeclock\/workday/);
assert.match(allocationJs, /\/api\/timeclock\/workday\/task/);
assert.match(allocationJs, /source_event_id/);
assert.match(allocationJs, /expected_revision/);
assert.match(allocationJs, /stale_workday/);
assert.match(allocationJs, /gb-timeclock-allocation-ping/);
assert.match(allocationJs, /gb-task-allocation-status/);
assert.match(allocationJs, /aria-live="polite"/);

const timeline = read("botui/ui/suite/tasks/tasks-step-timeline.js");
assert.match(timeline, /id="gb-task-allocation"/);
assert.match(timeline, /window\.GBTasksAllocation\.render\(task\)/);

const tasksHtml = read("botui/ui/suite/tasks/tasks.html");
assert.match(tasksHtml, /name="viewport" content="width=device-width/);
assert.match(tasksHtml, /identity-tokens\.css/);
assert.match(tasksHtml, /tasks-allocation\.js/);
assert.match(tasksHtml, /tasks-allocation\.css/);

const timeclockHtml = read("botui/ui/suite/timeclock/timeclock.html");
assert.ok(timeclockHtml.indexOf("htmx.min.js") >= 0);
assert.ok(timeclockHtml.indexOf("standalone-security-bootstrap.js") > timeclockHtml.indexOf("htmx.min.js"));
assert.match(timeclockHtml, /name="viewport" content="width=device-width/);
assert.match(timeclockHtml, /identity-tokens\.css/);
assert.match(timeclockHtml, /timeclock-allocation-bus\.js/);
const busJs = read("botui/ui/suite/timeclock/timeclock-allocation-bus.js");
assert.match(busJs, /gb-timeclock-allocation-ping/);

const projectJs = read("botui/ui/suite/project/project-tracking-timeclock.js");
assert.match(projectJs, /\/timeclock-actuals/);
assert.match(projectJs, /\/timeclock-actuals\/apply/);
assert.match(projectJs, /\/timeclock-links/);
assert.match(projectJs, /revision_conflict/);

const fragment = read("botserver/crates/botuifragments/src/ui_fragments/timeclock_allocation.rs");
assert.match(fragment, /\/api\/timeclock\/forms\/task-allocation/);
assert.match(fragment, /\/api\/timeclock\/forms\/task-stop/);
assert.match(fragment, /\/api\/timeclock\/forms\/reconcile/);
assert.match(fragment, /\/tasks\?task_id=/);
assert.match(fragment, /data-worked-minutes/);
assert.match(fragment, /timeclock-allocation-worked/);
assert.match(fragment, /timeclock-allocation-assigned/);
assert.match(fragment, /timeclock-allocation-unassigned/);
assert.match(fragment, /timeclock-allocation-running/);

const workdayService = read("botserver/crates/bottimeclock/src/workday_service.rs");
assert.match(workdayService, /pub fn set_task_allocation/);
assert.match(workdayService, /stale_error/);
assert.match(workdayService, /source_event_id/);
assert.match(read("botserver/crates/bottimeclock/src/workday_queries.rs"),
  /pub fn sync_after_punch/);
assert.match(read("botserver/crates/bottimeclock/src/handlers.rs"),
  /sync_after_punch/);
assert.match(read("botserver/crates/bottimeclock/src/routes.rs"),
  /\/api\/timeclock\/workday\/task/);
assert.match(read("botserver/crates/bottimeclock/src/allocation_sync.rs"),
  /sync_reconciled_allocations/);
assert.match(read("botserver/crates/bottimeclock/src/allocation_sync.rs"),
  /source_totals_match/);

const allocationKeys = [
  "timeclock-allocation-title",
  "timeclock-allocation-error",
  "timeclock-allocation-stale",
  "timeclock-allocation-on-break",
  "timeclock-allocation-not-clocked-in",
  "timeclock-allocation-task-unavailable",
  "timeclock-allocation-conflict",
  "timeclock-allocation-choose-task",
  "timeclock-allocation-start",
  "timeclock-allocation-stop",
  "timeclock-allocation-assigned",
  "timeclock-allocation-worked",
  "timeclock-allocation-running",
  "timeclock-allocation-open-task",
  "timeclock-allocation-task",
  "timeclock-allocation-minutes",
  "timeclock-allocation-state",
  "timeclock-allocation-refresh",
  "timeclock-allocation-saving",
  "timeclock-allocation-unconfirmed",
  "timeclock-allocation-reconciled",
  "timeclock-allocation-open",
  "timeclock-allocation-break",
  "timeclock-allocation-confirmed",
  "timeclock-allocation-unassigned",
  "timeclock-allocation-pending",
  "timeclock-allocation-retry",
  "timeclock-allocation-switch",
  "timeclock-allocation-resume",
  "timeclock-allocation-none",
  "timeclock-allocation-sign-in",
  "timeclock-allocation-cross-branch",
  "timeclock-allocation-unlinked",
  "timeclock-allocation-ambiguous",
  "timeclock-allocation-delegated",
];
const taskKeys = [
  "tasks-allocation-loading",
  "tasks-allocation-selected",
  "tasks-allocation-task-today",
  "tasks-allocation-current",
];
const projectKeys = [
  "project-timeclock-title",
  "project-timeclock-apply",
  "project-timeclock-link-confirm",
  "project-timeclock-empty",
  "project-timeclock-status-ready",
  "project-timeclock-status-conflict",
  "project-timeclock-status-applied",
  "project-timeclock-status-pending",
];
const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
for (const locale of locales) {
  const timeclock = read(`botlib/locales/${locale}/timeclock.ftl`);
  for (const key of allocationKeys) {
    assert.match(timeclock, new RegExp(`^${key} = .+`, "m"),
      `${locale}/timeclock.ftl missing ${key}`);
  }
  const tasks = read(`botlib/locales/${locale}/ui-productivity.ftl`);
  for (const key of taskKeys) {
    assert.match(tasks, new RegExp(`^${key} = .+`, "m"),
      `${locale}/ui-productivity.ftl missing ${key}`);
  }
  const project = read(`botlib/locales/${locale}/project-timeclock.ftl`);
  for (const key of projectKeys) {
    assert.match(project, new RegExp(`^${key} = .+`, "m"),
      `${locale}/project-timeclock.ftl missing ${key}`);
  }
}

const css = read("botui/ui/suite/tasks/tasks-allocation.css");
const cssWithoutComments = css.replace(/\/\*[\s\S]*?\*\//g, "");
assert.doesNotMatch(cssWithoutComments, /#[0-9a-fA-F]{3,8}\b/, "no ad-hoc colors");
assert.match(css, /var\(--id-focus\)/, "focus uses identity focus token");
const jsWithoutComments = allocationJs.replace(/\/\*[\s\S]*?\*\//g, "");
assert.doesNotMatch(jsWithoutComments, /#[0-9a-fA-F]{3,8}\b/, "no ad-hoc colors in JS");

const TASK_A = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const TASK_B = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
const EMPLOYEE = "22222222-2222-4222-8222-222222222222";

function jsonResponse(status, data) {
  return Promise.resolve({
    ok: status >= 200 && status < 300,
    status: status,
    text: () => Promise.resolve(JSON.stringify(data))
  });
}

async function flush() {
  for (let i = 0; i < 5; i += 1) {
    await new Promise((resolve) => setImmediate(resolve));
  }
}

function workdayView(overrides) {
  return Object.assign({
    employee_id: EMPLOYEE,
    workday: "2026-12-14",
    revision: 3,
    status: "open_shift",
    open: true,
    clocked_in: true,
    on_break: false,
    worked_minutes: 480,
    break_minutes: 60,
    assigned_minutes: 390,
    unassigned_minutes: 60,
    allocations: [{
      task_id: TASK_A,
      title: "Task A",
      project_id: null,
      minutes: 390,
      status: "open_shift",
      provisional: true
    }],
    running_task: {
      task_id: TASK_A,
      title: "Task A",
      project_id: null,
      available: true
    },
    can_allocate: true,
    allocation_reason_code: null,
    allocation_message_key: null,
    allocation_message: null,
    pending: false
  }, overrides || {});
}

function loadTasksAllocation(fetchImpl) {
  const host = {
    innerHTML: "",
    attrs: {},
    getAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attrs, name) ? this.attrs[name] : null; },
    setAttribute(name, value) { this.attrs[name] = String(value); }
  };
  const listeners = { document: {}, window: {} };
  const calls = [];
  const storage = {};
  let currentFetch = fetchImpl;
  let uuidSeq = 0;
  const sandbox = {
    fetch(url, init) {
      const record = {
        url: url,
        method: (init && init.method) || "GET",
        body: init && init.body ? JSON.parse(init.body) : null
      };
      calls.push(record);
      return currentFetch(record);
    },
    document: {
      cookie: "",
      visibilityState: "visible",
      getElementById(id) { return id === "gb-task-allocation" ? host : null; },
      addEventListener(type, fn) {
        (listeners.document[type] = listeners.document[type] || []).push(fn);
      }
    },
    TasksState: {
      selectedTaskId: TASK_A,
      tasks: [{ id: TASK_A, title: "Task A" }, { id: TASK_B, title: "Task B" }]
    },
    localStorage: {
      setItem(key, value) { storage[key] = String(value); },
      getItem(key) { return storage[key] || null; }
    },
    setInterval() { return 1; },
    addEventListener(type, fn) {
      (listeners.window[type] = listeners.window[type] || []).push(fn);
    },
    crypto: {
      randomUUID() {
        uuidSeq += 1;
        return "11111111-1111-4111-8111-" + String(uuidSeq).padStart(12, "0");
      }
    }
  };
  sandbox.window = sandbox;
  vm.runInNewContext(allocationJs, sandbox, { filename: "tasks-allocation.js" });
  return {
    sandbox: sandbox,
    host: host,
    calls: calls,
    storage: storage,
    setFetch(fn) { currentFetch = fn; },
    click(attr) {
      const target = { closest() { return { hasAttribute(name) { return name === attr; } }; } };
      (listeners.document.click || []).forEach((fn) => fn({ target: target }));
    }
  };
}

async function testTasksInspectorStartStopRetry() {
  let postMode = "none";
  const h = loadTasksAllocation((call) => {
    if (call.method === "GET") {
      return jsonResponse(200, workdayView({
        running_task: null,
        allocations: [],
        assigned_minutes: 0,
        unassigned_minutes: 480
      }));
    }
    if (postMode === "fail") {
      postMode = "success";
      return Promise.reject(new Error("network down"));
    }
    const starting = call.body && call.body.task_id === TASK_A;
    return jsonResponse(200, {
      previous_task_id: null,
      current_task: null,
      idempotent: false,
      changed: true,
      pending: false,
      workday: starting
        ? workdayView({ revision: 4 })
        : workdayView({
          revision: 4,
          running_task: null,
          allocations: [],
          assigned_minutes: 0,
          unassigned_minutes: 480
        })
    });
  });
  h.sandbox.GBTasksAllocation.render({ id: TASK_A, title: "Task A" });
  await flush();
  assert.strictEqual(h.calls[0].url, "/api/timeclock/workday");
  assert.match(h.host.innerHTML, /8h 00m/, "worked minutes are visible");
  assert.match(h.host.innerHTML, /data-gb-alloc-start="1"/, "start control rendered");
  assert.match(h.host.innerHTML, /Start task/);

  const doc = h.sandbox.document;
  h.host.contains = (node) => node.owner === h.host;
  h.host.querySelector = (selector) => ({
    owner: h.host,
    selector,
    hasAttribute(name) { return selector === "[" + name + "]"; },
    focus() { doc.activeElement = this; }
  });
  h.host.querySelector("[data-gb-alloc-start]").focus();
  postMode = "success";
  h.click("data-gb-alloc-start");
  await flush();
  assert.strictEqual(doc.activeElement.selector, "[data-gb-alloc-stop]");
  const startCall = h.calls[h.calls.length - 1];
  assert.strictEqual(startCall.url, "/api/timeclock/workday/task");
  assert.strictEqual(startCall.body.task_id, TASK_A);
  assert.strictEqual(startCall.body.expected_revision, 3);
  assert.match(startCall.body.source_event_id, /^11111111-1111-4111-8111-/);
  assert.match(h.host.innerHTML, /data-gb-alloc-stop="1"/, "stop control rendered");
  assert.ok(h.storage["gb-timeclock-allocation-ping"], "broadcast key set after change");

  postMode = "fail";
  h.click("data-gb-alloc-stop");
  await flush();
  const failedStop = h.calls[h.calls.length - 1];
  assert.strictEqual(failedStop.body.task_id, null);
  assert.match(h.host.innerHTML, /Delivery could not be confirmed/);
  h.click("data-gb-alloc-stop");
  await flush();
  assert.strictEqual(doc.activeElement.selector, "[data-gb-alloc-start]");
  const retriedStop = h.calls[h.calls.length - 1];
  assert.strictEqual(retriedStop.body.source_event_id, failedStop.body.source_event_id,
    "retry reuses the same source event id");
  assert.strictEqual(retriedStop.body.expected_revision, failedStop.body.expected_revision);
  assert.match(h.host.innerHTML, /data-gb-alloc-start="1"/);
}

async function testStaleRevisionReloadsWorkday() {
  const h = loadTasksAllocation((call) => {
    if (call.method === "POST") {
      return jsonResponse(409, {
        code: "stale_workday",
        message_key: "timeclock-allocation-stale",
        error: "This workday changed in another window. Refresh and try again."
      });
    }
    return jsonResponse(200, workdayView({ revision: 7 }));
  });
  h.sandbox.GBTasksAllocation.render({ id: TASK_A, title: "Task A" });
  await flush();
  h.click("data-gb-alloc-stop");
  await flush();
  const gets = h.calls.filter((call) => call.method === "GET" && call.url === "/api/timeclock/workday");
  assert.strictEqual(gets.length, 2, "stale revision reloads the current workday");
  assert.match(h.host.innerHTML, /changed in another window/);
}

function testTimeclockAllocationBus() {
  const listeners = {};
  let clicks = 0;
  const events = [];
  const sandbox = {
    window: {
      addEventListener(type, fn) { listeners[type] = fn; }
    },
    document: {
      getElementById(id) { return id === "tc-refresh" ? { click() { clicks += 1; } } : null; },
      body: { dispatchEvent(event) { events.push(event); } }
    },
    CustomEvent: function (type) { this.type = type; }
  };
  vm.runInNewContext(busJs, sandbox, { filename: "timeclock-allocation-bus.js" });
  listeners.storage({ key: "unrelated" });
  assert.strictEqual(clicks, 0);
  listeners.storage({ key: "gb-timeclock-allocation-ping" });
  assert.strictEqual(clicks, 1);
  assert.strictEqual(events.length, 1);
  assert.strictEqual(events[0].type, "tc-workday-changed");
}

(async () => {
  await testTasksInspectorStartStopRetry();
  await testStaleRevisionReloadsWorkday();
  testTimeclockAllocationBus();
  console.log("issue 4530 Timeclock/Tasks/Project workday integration: PASS");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
