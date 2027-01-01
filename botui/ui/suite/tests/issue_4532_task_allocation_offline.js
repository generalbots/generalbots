#!/usr/bin/env node
"use strict";
/*
 * #4532 — Tasks inspection / Timeclock allocation contract:
 * 08:00-17:00 minutes, unassigned tail, standalone/no task, break/not-clocked
 * states, switch/double-tap/lost-response convergence, late response isolation,
 * denied start, reassignment ownership, responsive 360px/desktop styling and
 * the server authorization/record ordering.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const allocationJs = read("botui/ui/suite/tasks/tasks-allocation.js");
const allocationCss = read("botui/ui/suite/tasks/tasks-allocation.css");
const tasksHtml = read("botui/ui/suite/tasks/tasks.html");
const fragment = read("botserver/crates/botuifragments/src/ui_fragments/timeclock_allocation.rs");
const service = read("botserver/crates/bottimeclock/src/workday_service.rs");
const allocationReconcile = read("botserver/crates/bottimeclock/src/allocation_reconcile.rs");
const workdayQueries = read("botserver/crates/bottimeclock/src/workday_queries.rs");
const fixtureSeed = read("botserver/crates/bottimeclock/src/fixture/seed.rs");
const fixturePlan = read("botserver/crates/bottimeclock/src/fixture/plan.rs");
const branchPack = read("botserver/crates/botsampledata/src/branch/pos_pack.rs");

const TASK_A = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const TASK_B = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
const EMPLOYEE_A = "22222222-2222-4222-8222-222222222222";
const EMPLOYEE_B = "33333333-3333-4333-8333-333333333333";

function jsonResponse(status, data) {
  return {
    ok: status >= 200 && status < 300,
    status: status,
    text: () => Promise.resolve(JSON.stringify(data)),
  };
}

function deferred() {
  let resolve;
  let reject;
  const promise = new Promise((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}

async function flush(rounds) {
  const count = rounds || 6;
  for (let i = 0; i < count; i += 1) {
    await new Promise((resolve) => setImmediate(resolve));
  }
}

function workdayView(overrides) {
  return Object.assign({
    employee_id: EMPLOYEE_A,
    workday: "2026-12-14",
    revision: 3,
    status: "confirmed",
    open: false,
    clocked_in: false,
    on_break: false,
    worked_minutes: 480,
    break_minutes: 60,
    assigned_minutes: 480,
    unassigned_minutes: 0,
    allocations: [
      { task_id: TASK_A, title: "Task A", project_id: null, minutes: 420, status: "confirmed", provisional: false },
      { task_id: TASK_B, title: "Task B", project_id: null, minutes: 60, status: "confirmed", provisional: false },
    ],
    running_task: null,
    can_allocate: true,
    allocation_reason_code: null,
    allocation_message_key: null,
    allocation_message: null,
    pending: false,
  }, overrides || {});
}

function makeHarness(fetchImpl, options) {
  const opts = options || {};
  const host = {
    innerHTML: "",
    attrs: {},
    getAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attrs, name) ? this.attrs[name] : null; },
    setAttribute(name, value) { this.attrs[name] = String(value); },
  };
  const listeners = { document: {}, window: {} };
  const calls = [];
  const storage = {};
  let currentFetch = fetchImpl;
  let uuidSeq = 0;
  const documentStub = {
    cookie: "",
    visibilityState: "visible",
    activeElement: null,
    getElementById(id) { return id === "gb-task-allocation" ? host : null; },
    addEventListener(type, fn) {
      (listeners.document[type] = listeners.document[type] || []).push(fn);
    },
  };
  host.owner = host;
  host.contains = (node) => node && node.owner === host;
  host.querySelector = (selector) => {
    const node = {
      owner: host,
      selector,
      tabIndex: 0,
      disabled: false,
      hasAttribute(name) { return selector === "[" + name + "]"; },
      focus() { documentStub.activeElement = node; },
    };
    return node;
  };
  const sandbox = {
    fetch(url, init) {
      const record = {
        url: url,
        method: (init && init.method) || "GET",
        body: init && init.body ? JSON.parse(init.body) : null,
      };
      calls.push(record);
      return currentFetch(record);
    },
    document: documentStub,
    TasksState: opts.tasksState || {
      selectedTaskId: TASK_A,
      tasks: [
        { id: TASK_A, title: "Task A" },
        { id: TASK_B, title: "Task B" },
      ],
    },
    localStorage: {
      setItem(key, value) { storage[key] = String(value); },
      getItem(key) { return storage[key] || null; },
    },
    setInterval() { return 1; },
    addEventListener(type, fn) {
      (listeners.window[type] = listeners.window[type] || []).push(fn);
    },
    crypto: {
      randomUUID() {
        uuidSeq += 1;
        return "11111111-1111-4111-8111-" + String(uuidSeq).padStart(12, "0");
      },
    },
  };
  sandbox.window = sandbox;
  vm.runInNewContext(allocationJs, sandbox, { filename: "tasks-allocation.js" });
  return {
    sandbox,
    host,
    calls,
    storage,
    document: documentStub,
    setFetch(fn) { currentFetch = fn; },
    click(attr) {
      const target = { closest() { return { hasAttribute(name) { return name === attr; } }; } };
      (listeners.document.click || []).forEach((fn) => fn({ target }));
    },
    triggerStorage(key) {
      (listeners.window.storage || []).forEach((fn) => fn({ key }));
    },
    getPosts() { return calls.filter((call) => call.method === "POST"); },
    getGets() { return calls.filter((call) => call.method === "GET" && call.url === "/api/timeclock/workday"); },
  };
}

async function testReferenceDayAndUnassignedTail() {
  let view = workdayView();
  const h = makeHarness(() => Promise.resolve(jsonResponse(200, view)));
  h.sandbox.GBTasksAllocation.render({ id: TASK_A, title: "Task A" });
  await flush();
  assert.match(h.host.innerHTML, /8h 00m/, "08:00-17:00 shows 8h worked");
  assert.match(h.host.innerHTML, /data-gb-alloc-assigned="1">8h 00m/);
  assert.match(h.host.innerHTML, /data-gb-alloc-unassigned="1">0h 00m/);
  assert.match(h.host.innerHTML, /7h 00m today/, "task A shows 420 minutes across sessions");
  assert.match(h.host.innerHTML, /data-alloc-status="confirmed"/);
  assert.doesNotMatch(h.host.innerHTML, /Break \(not counted as work\)/);

  // A second task in the same workday keeps its own 60 minutes.
  h.sandbox.TasksState.selectedTaskId = TASK_B;
  h.sandbox.GBTasksAllocation.render({ id: TASK_B, title: "Task B" });
  await flush();
  assert.match(h.host.innerHTML, /1h 00m today/, "task B shows 60 minutes");

  // Stop A at 16:30 and clock out at 17:00 leaves 30 unassigned minutes.
  view = workdayView({
    assigned_minutes: 450,
    unassigned_minutes: 30,
    allocations: [
      { task_id: TASK_A, title: "Task A", project_id: null, minutes: 390, status: "confirmed", provisional: false },
      { task_id: TASK_B, title: "Task B", project_id: null, minutes: 60, status: "confirmed", provisional: false },
    ],
  });
  h.sandbox.TasksState.selectedTaskId = TASK_A;
  h.sandbox.GBTasksAllocation.refresh();
  await flush();
  assert.match(h.host.innerHTML, /data-gb-alloc-assigned="1">7h 30m/);
  assert.match(h.host.innerHTML, /data-gb-alloc-unassigned="1">0h 30m/, "30 minutes stay unassigned");
  assert.match(h.host.innerHTML, /6h 30m today/);
  assert.match(h.host.innerHTML, /data-alloc-status="confirmed"/);
}

async function testNoTaskBreakAndNotClockedInStates() {
  let view = workdayView({
    assigned_minutes: 0,
    unassigned_minutes: 480,
    allocations: [],
    running_task: null,
    status: "unassigned",
  });
  const h = makeHarness(() => Promise.resolve(jsonResponse(200, view)));
  h.sandbox.GBTasksAllocation.render({ id: TASK_A, title: "Task A" });
  await flush();
  assert.match(h.host.innerHTML, /No task selected; time stays unallocated until you pick a task\./);
  assert.match(h.host.innerHTML, /data-gb-alloc-start="1"/);
  assert.match(h.host.innerHTML, /Start task/);
  assert.doesNotMatch(h.host.innerHTML, /data-gb-alloc-stop="1"/);

  // Break: Start is disabled and explains why; pressing it defensively sends no POST.
  view = workdayView({
    status: "break",
    on_break: true,
    clocked_in: true,
    open: true,
    worked_minutes: 180,
    break_minutes: 15,
    assigned_minutes: 120,
    unassigned_minutes: 60,
    running_task: null,
  });
  h.sandbox.GBTasksAllocation.refresh();
  await flush();
  assert.match(h.host.innerHTML, /data-alloc-status="break"/);
  assert.match(h.host.innerHTML, /Break \(not counted as work\)/);
  assert.match(h.host.innerHTML, /data-gb-alloc-start="1" disabled/);
  assert.match(h.host.innerHTML, /You are on a break\. After the break, choose a task to resume\./);
  const before = h.getPosts().length;
  h.click("data-gb-alloc-start");
  await flush();
  assert.strictEqual(h.getPosts().length, before, "break start does not create a record");

  // Not clocked in: separate reason and no POST.
  view = workdayView({
    status: "unassigned",
    clocked_in: false,
    on_break: false,
    open: false,
    worked_minutes: 0,
    break_minutes: 0,
    assigned_minutes: 0,
    unassigned_minutes: 0,
    allocations: [],
    running_task: null,
  });
  h.sandbox.GBTasksAllocation.refresh();
  await flush();
  assert.match(h.host.innerHTML, /Clock in to start tracking task hours\./);
  h.click("data-gb-alloc-start");
  await flush();
  assert.strictEqual(h.getPosts().length, before, "outside working intervals start does not write");
}

async function testDoubleTapSwitchAndConvergenceAcrossWindows() {
  let serverView = workdayView({
    status: "open_shift",
    open: true,
    clocked_in: true,
    worked_minutes: 120,
    break_minutes: 0,
    assigned_minutes: 60,
    unassigned_minutes: 60,
    allocations: [
      { task_id: TASK_A, title: "Task A", project_id: null, minutes: 60, status: "open_shift", provisional: true },
    ],
    running_task: { task_id: TASK_A, title: "Task A", project_id: null, available: true },
  });
  const h1 = makeHarness((call) => {
    if (call.method === "GET") return Promise.resolve(jsonResponse(200, serverView));
    return Promise.resolve(jsonResponse(200, {
      previous_task_id: TASK_A,
      current_task: { task_id: call.body.task_id, title: call.body.task_id === TASK_B ? "Task B" : "Task A", project_id: null, available: true },
      changed: true,
      pending: false,
      workday: serverView,
    }));
  });
  const h2 = makeHarness((call) => {
    if (call.method === "GET") return Promise.resolve(jsonResponse(200, serverView));
    return Promise.resolve(jsonResponse(200, { changed: false, workday: serverView }));
  });
  h1.sandbox.GBTasksAllocation.render({ id: TASK_A, title: "Task A" });
  h2.sandbox.GBTasksAllocation.render({ id: TASK_A, title: "Task A" });
  await flush();
  assert.match(h1.host.innerHTML, /Running task/);
  assert.match(h1.host.innerHTML, /data-gb-alloc-stop="1"/);

  // Double-tap stop before the response arrives: one request only.
  let stopDeferred = deferred();
  h1.setFetch((call) => {
    if (call.method === "GET") return Promise.resolve(jsonResponse(200, serverView));
    return stopDeferred.promise;
  });
  h1.click("data-gb-alloc-stop");
  h1.click("data-gb-alloc-stop");
  await flush(1);
  assert.strictEqual(h1.getPosts().length, 1, "double tap is one in-flight request");
  const stopBody = h1.getPosts()[0].body;
  assert.strictEqual(stopBody.task_id, null);
  serverView = workdayView({
    status: "open_shift",
    open: true,
    clocked_in: true,
    revision: 4,
    worked_minutes: 120,
    assignments: undefined,
    break_minutes: 0,
    assigned_minutes: 60,
    unassigned_minutes: 60,
    allocations: [
      { task_id: TASK_A, title: "Task A", project_id: null, minutes: 60, status: "open_shift", provisional: true },
    ],
    running_task: null,
  });
  stopDeferred.resolve(jsonResponse(200, {
    previous_task_id: TASK_A,
    current_task: null,
    changed: true,
    pending: false,
    workday: serverView,
  }));
  await flush();
  assert.match(h1.host.innerHTML, /data-gb-alloc-start="1"/, "stop keeps the shift open");
  assert.ok(h1.storage["gb-timeclock-allocation-ping"], "committed change broadcasts to other panes");

  // Start A again, then switch A -> B in window 1 while window 2 still shows A.
  serverView = workdayView({
    status: "open_shift",
    open: true,
    clocked_in: true,
    revision: 5,
    worked_minutes: 120,
    break_minutes: 0,
    assigned_minutes: 60,
    unassigned_minutes: 60,
    allocations: [
      { task_id: TASK_A, title: "Task A", project_id: null, minutes: 60, status: "open_shift", provisional: true },
    ],
    running_task: { task_id: TASK_A, title: "Task A", project_id: null, available: true },
  });
  h1.setFetch((call) => {
    if (call.method === "GET") return Promise.resolve(jsonResponse(200, serverView));
    return Promise.resolve(jsonResponse(200, {
      previous_task_id: null,
      current_task: serverView.running_task,
      changed: true,
      pending: false,
      workday: serverView,
    }));
  });
  h1.sandbox.TasksState.selectedTaskId = TASK_A;
  h1.sandbox.GBTasksAllocation.render({ id: TASK_A, title: "Task A" });
  await flush();
  h1.click("data-gb-alloc-start");
  await flush();
  assert.match(h1.host.innerHTML, /gb-alloc-running-title">Task A/);

  h1.sandbox.TasksState.selectedTaskId = TASK_B;
  h1.sandbox.GBTasksAllocation.render({ id: TASK_B, title: "Task B" });
  await flush();
  assert.match(h1.host.innerHTML, /Switch task/);
  let switchDeferred = deferred();
  h1.setFetch((call) => {
    if (call.method === "GET") return Promise.resolve(jsonResponse(200, serverView));
    return switchDeferred.promise;
  });
  h1.click("data-gb-alloc-start");
  await flush(1);
  const switchBody = h1.getPosts().slice(-1)[0].body;
  assert.strictEqual(switchBody.task_id, TASK_B);
  assert.strictEqual(switchBody.expected_revision, 5);
  serverView = workdayView({
    status: "open_shift",
    open: true,
    clocked_in: true,
    revision: 6,
    worked_minutes: 120,
    break_minutes: 0,
    assigned_minutes: 120,
    unassigned_minutes: 0,
    allocations: [
      { task_id: TASK_A, title: "Task A", project_id: null, minutes: 60, status: "open_shift", provisional: true },
      { task_id: TASK_B, title: "Task B", project_id: null, minutes: 60, status: "open_shift", provisional: true },
    ],
    running_task: { task_id: TASK_B, title: "Task B", project_id: null, available: true },
  });
  switchDeferred.resolve(jsonResponse(200, {
    previous_task_id: TASK_A,
    current_task: serverView.running_task,
    changed: true,
    pending: false,
    workday: serverView,
  }));
  await flush();
  assert.match(h1.host.innerHTML, /gb-alloc-running-title">Task B/);
  assert.match(h1.host.innerHTML, /data-gb-alloc-stop="1"/);
  // Window 2 selected A, receives the broadcast key and reloads the committed B state.
  h2.triggerStorage("gb-timeclock-allocation-ping");
  await flush();
  assert.match(h2.host.innerHTML, /gb-alloc-running-title">Task B/);
  assert.match(h2.host.innerHTML, /Resume task/, "returning to A requires an explicit resume without overlap");
  assert.doesNotMatch(h2.host.innerHTML, /gb-alloc-running-title">Task A/);
}

async function testLateResponseIsolationAndEmployeeChange() {
  let serverView = workdayView({
    status: "open_shift",
    open: true,
    clocked_in: true,
    revision: 3,
    worked_minutes: 60,
    break_minutes: 0,
    assigned_minutes: 0,
    unassigned_minutes: 60,
    allocations: [],
    running_task: null,
  });
  const postA = deferred();
  const postB = deferred();
  const h = makeHarness((call) => {
    if (call.method === "GET") return Promise.resolve(jsonResponse(200, serverView));
    if (call.body.task_id === TASK_A) return postA.promise;
    return postB.promise;
  });
  h.sandbox.GBTasksAllocation.render({ id: TASK_A, title: "Task A" });
  await flush();
  h.click("data-gb-alloc-start");
  await flush(1);
  assert.strictEqual(h.getPosts().length, 1);

  // Switch to B before A's response arrives, then start B.
  h.sandbox.TasksState.selectedTaskId = TASK_B;
  h.sandbox.GBTasksAllocation.render({ id: TASK_B, title: "Task B" });
  await flush();
  h.click("data-gb-alloc-start");
  await flush(1);
  assert.strictEqual(h.getPosts().length, 2);

  // Late A response must not overwrite B's pane or clear B's in-flight request.
  postA.resolve(jsonResponse(200, {
    previous_task_id: null,
    current_task: { task_id: TASK_A, title: "Task A", project_id: null, available: true },
    changed: true,
    pending: false,
    workday: workdayView({
      status: "open_shift", open: true, clocked_in: true, revision: 4,
      worked_minutes: 60, break_minutes: 0, assigned_minutes: 60, unassigned_minutes: 0,
      allocations: [{ task_id: TASK_A, title: "Task A", project_id: null, minutes: 60, status: "open_shift", provisional: true }],
      running_task: { task_id: TASK_A, title: "Task A", project_id: null, available: true },
    }),
  }));
  await flush();
  assert.doesNotMatch(h.host.innerHTML, /gb-alloc-running-title">Task A/, "late A response is ignored for B");
  assert.match(h.host.innerHTML, /data-gb-alloc-start="1" disabled/, "B request remains in flight");
  assert.strictEqual(h.getPosts().length, 2, "late response does not re-enable a second B action");

  postB.resolve(jsonResponse(200, {
    previous_task_id: null,
    current_task: { task_id: TASK_B, title: "Task B", project_id: null, available: true },
    changed: true,
    pending: false,
    workday: workdayView({
      status: "open_shift", open: true, clocked_in: true, revision: 5,
      worked_minutes: 60, break_minutes: 0, assigned_minutes: 60, unassigned_minutes: 0,
      allocations: [{ task_id: TASK_B, title: "Task B", project_id: null, minutes: 60, status: "open_shift", provisional: true }],
      running_task: { task_id: TASK_B, title: "Task B", project_id: null, available: true },
    }),
  }));
  await flush();
  assert.match(h.host.innerHTML, /gb-alloc-running-title">Task B/);

  // A current GET for a different signed-in employee replaces the view once,
  // without a reload loop or applying the old employee's allocation.
  let employeeBPayload = 0;
  h.setFetch((call) => {
    if (call.method === "GET") {
      employeeBPayload += 1;
      return Promise.resolve(jsonResponse(200, workdayView({
        employee_id: EMPLOYEE_B,
        revision: 1,
        assigned_minutes: 0,
        unassigned_minutes: 0,
        worked_minutes: 0,
        break_minutes: 0,
        allocations: [],
        running_task: null,
        status: "unassigned",
      })));
    }
    return Promise.resolve(jsonResponse(200, {}));
  });
  h.click("data-gb-alloc-refresh");
  await flush(10);
  assert.strictEqual(employeeBPayload, 1, "employee change reloads once, never loops");
  assert.match(h.host.innerHTML, /data-gb-alloc-unassigned="1">0h 00m/);
  assert.doesNotMatch(h.host.innerHTML, /gb-alloc-running-title">Task B/);
}

async function testDeniedStartIsTruthfulAndCreatesNoClientSideRecord() {
  const view = workdayView({
    status: "open_shift",
    open: true,
    clocked_in: true,
    running_task: null,
    allocations: [],
    assigned_minutes: 0,
    unassigned_minutes: 0,
  });
  const h = makeHarness((call) => {
    if (call.method === "GET") return Promise.resolve(jsonResponse(200, view));
    return Promise.resolve(jsonResponse(403, {
      error: "Your account is not verified for this employee. Attendance is still available, but task hours cannot be credited.",
      code: "unlinked_employee",
      message_key: "timeclock-allocation-unlinked",
    }));
  });
  h.sandbox.GBTasksAllocation.render({ id: TASK_A, title: "Task A" });
  await flush();
  h.click("data-gb-alloc-start");
  await flush();
  assert.strictEqual(h.getPosts().length, 1);
  assert.match(h.host.innerHTML, /not verified for this employee/);
  assert.ok(!h.storage["gb-timeclock-allocation-ping"], "denied action does not broadcast a committed change");
  assert.match(h.host.innerHTML, /data-gb-alloc-start="1"/, "the worker can correct or retry after refusal");
  assert.doesNotMatch(h.host.innerHTML, /data-gb-alloc-stop="1"/);

  // Server ordering: authorization is rejected before any attribution row can be inserted.
  const functionStart = service.indexOf("pub fn set_task_allocation");
  const accessCheck = service.indexOf("if !access.can_allocate", functionStart);
  const insertCall = service.indexOf("insert_attribution_on", functionStart);
  assert.ok(functionStart >= 0 && accessCheck > functionStart && insertCall > accessCheck,
    "denied start exits before attribution insert");
  assert.match(service, /source_event_id/);
  assert.match(workdayQueries, /resolve_explicit_access/);
  assert.match(allocationReconcile, /event\.employee_id != input\.employee_id/,
    "allocations stay scoped to the worker who earned them");
  assert.match(allocationReconcile, /event\.branch_id != input\.branch_id/);
  for (const needle of [
    'No task selected; time stays unallocated',
    'running.available',
    'timeclock-allocation-task-unavailable',
    'task_link(running.task_id, running.title.as_deref(), running.project_id)',
    '/api/timeclock/forms/task-stop',
    'data-worked-minutes',
  ]) {
    assert.ok(fragment.includes(needle), `Timeclock fragment contract: ${needle}`);
  }
  assert.match(fragment, /if view\.can_allocate \{[\s\S]*?task-stop/is,
    "stop remains available even when the running task is archived");

  // Safe synthetic sample-pack setup creates and links the sample actor to
  // the first synthetic employee so live UAT can start/switch/stop.
  assert.match(fixturePlan, /pub struct FixtureIdentityLink/);
  assert.match(fixturePlan, /employee-link-1/);
  assert.match(fixturePlan, /rows\.push\(\("timeclock_employee_links"/);
  assert.match(fixtureSeed, /INSERT INTO timeclock_employee_links/);
  assert.match(fixtureSeed, /plan\.identity_link/);
  assert.match(fixtureSeed, /pub fn ensure_fixture_schema_on/);
  assert.match(branchPack, /"hr" => bottimeclock::ensure_fixture_schema_on\(conn\)/,
    "branch sample pack prepares the Timeclock tables before its table preflight");
}

function testResponsiveCssAndDesktopContract() {
  assert.match(tasksHtml, /name="viewport" content="width=device-width/);
  assert.match(allocationCss, /@media \(max-width: 480px\)/, "covers a 360px pane");
  assert.match(allocationCss, /overflow-wrap: anywhere/);
  assert.match(allocationCss, /min-height: 44px/);
  assert.match(allocationCss, /box-shadow: var\(--id-focus\)/);
  assert.doesNotMatch(allocationCss.replace(/\/\*[\s\S]*?\*\//g, ""), /#[0-9a-fA-F]{3,8}\b/,
    "no ad-hoc colors");
  assert.match(allocationCss, /flex: 1 1 100%/);
  // Desktop keeps inline controls and visible status/focus semantics.
  assert.match(allocationJs, /aria-live="polite"/);
  assert.match(allocationJs, /data-gb-alloc-refresh/);
  assert.match(allocationJs, /gb-alloc-running-title/);
}

(async () => {
  await testReferenceDayAndUnassignedTail();
  await testNoTaskBreakAndNotClockedInStates();
  await testDoubleTapSwitchAndConvergenceAcrossWindows();
  await testLateResponseIsolationAndEmployeeChange();
  await testDeniedStartIsTruthfulAndCreatesNoClientSideRecord();
  testResponsiveCssAndDesktopContract();
  console.log("issue 4532 task allocation end-to-end offline: PASS");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
