#!/usr/bin/env node
"use strict";
/*
 * #4311 — redistribution checklist: deterministic 6h/2h proposal with only the
 * 5h backup eligible, zero-write preview, approve once + retry idempotency,
 * stale/blocked explanations, and server reservation/notification/audit
 * contracts.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const dataJs = read("botui/ui/suite/tasks/tasks-redistribution-data.js");
const uiJs = read("botui/ui/suite/tasks/tasks-redistribution.js");
const handler = read("botserver/crates/bottasks/src/task_api/redistribution_handlers.rs");
const support = read("botserver/crates/bottasks/src/task_api/redistribution_support.rs");
const migration = read("botserver/migrations/6.10.3-task-redistribution/up.sql");
const rustTests = read("botserver/crates/bottasks/src/task_api/redistribution_tests.rs");

const TASK = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const OWNER = "11111111-1111-4111-8111-111111111111";
const LEAD = "22222222-2222-4222-8222-222222222222";
const BACKUP_5H = "33333333-3333-4333-8333-333333333333";
const BACKUP_3H = "44444444-4444-4444-8444-444444444444";
const ON_LEAVE = "55555555-5555-4555-8555-555555555555";
const UNSKILLED = "66666666-6666-4666-8666-666666666666";
const DEPENDENCY = "77777777-7777-4777-8777-777777777777";
const UPDATED_AT = "2026-12-22T12:00:00Z";
const PREVIEWED_AT = "2026-12-22T12:00:05Z";

function element(tag) {
  const node = {
    tagName: String(tag || "div").toUpperCase(),
    children: [],
    className: "",
    style: {},
    attrs: {},
    value: "",
    options: [],
    selectedOptions: [],
    disabled: false,
    _text: "",
    classList: { toggle() {}, add() {}, remove() {} },
    setAttribute(name, value) { this.attrs[name] = String(value); },
    removeAttribute(name) { delete this.attrs[name]; },
    getAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attrs, name) ? this.attrs[name] : null; },
    addEventListener(type, fn) { (this.listeners = this.listeners || {})[type] = fn; },
    appendChild(child) { this.children.push(child); return child; },
  };
  Object.defineProperty(node, "textContent", {
    get() { return this._text + this.children.map((child) => child.textContent).join(""); },
    set(value) { this._text = String(value); this.children = []; },
  });
  return node;
}

function evaluation(overrides) {
  const base = {
    task_id: TASK,
    action: "propose",
    proposed_assignee_id: BACKUP_5H,
    reason: "eligible_backup",
    requires_approval: true,
    requires_review: false,
    intervention_due: true,
    trigger_reason: "overdue_beyond_grace",
    last_owner_response_at: null,
    original_due_at: "2026-12-17T12:00:00Z",
    blocked_by: [],
    blocked_by_task_id: null,
    remaining_hours: 4,
    capacity_before: 5,
    capacity_after: 1,
    owner_capacity_before: null,
    eligible: [{ user_id: BACKUP_5H, free_before: 5, free_after: 1 }],
    excluded: [
      { user_id: BACKUP_3H, reason: "insufficient_capacity" },
      { user_id: ON_LEAVE, reason: "on_leave" },
      { user_id: UNSKILLED, reason: "missing_skill" },
    ],
    candidates: [
      { user_id: BACKUP_5H, eligible: true, reason: null, free_before: 5, free_after: 1 },
      { user_id: BACKUP_3H, eligible: false, reason: "insufficient_capacity", free_before: 3, free_after: 0 },
      { user_id: ON_LEAVE, eligible: false, reason: "on_leave", free_before: 8, free_after: 4 },
      { user_id: UNSKILLED, eligible: false, reason: "missing_skill", free_before: 8, free_after: 4 },
    ],
  };
  return Object.assign(base, overrides || {});
}

function previewPayload(evalResult, overrides) {
  const value = evalResult || evaluation();
  return Object.assign({}, value, {
    preview: value,
    writes: 0,
    transfers: 0,
    task_updated_at: UPDATED_AT,
    previewed_at: PREVIEWED_AT,
  }, overrides || {});
}

function jsonResponse(status, body) {
  return {
    ok: status >= 200 && status < 300,
    status: status,
    text: () => Promise.resolve(JSON.stringify(body)),
  };
}

async function flush(rounds) {
  for (let i = 0; i < (rounds || 8); i += 1) {
    await new Promise((resolve) => setImmediate(resolve));
  }
}

function makeHarness(handlers) {
  const ids = {
    "task-redistribute-modal": element("div"),
    "task-redistribute-preview": element("div"),
    "task-redistribute-status": element("div"),
    "task-redistribute-accept-btn": element("button"),
    "task-redistribute-mode": element("select"),
    "task-redistribute-active": element("input"),
    "task-redistribute-trigger": element("select"),
    "task-redistribute-grace": element("input"),
    "task-redistribute-skills": element("input"),
    "task-redistribute-max-moves": element("input"),
    "task-redistribute-cooldown": element("input"),
    "task-redistribute-teams": element("select"),
    "task-redistribute-projects": element("select"),
    "task-redistribute-pool": element("select"),
  };
  ids["task-redistribute-mode"].value = "propose";
  ids["task-redistribute-trigger"].value = "overdue";
  ids["task-redistribute-grace"].value = "1";
  ids["task-redistribute-max-moves"].value = "1";
  ids["task-redistribute-cooldown"].value = "7";
  ids["task-redistribute-active"].checked = false;
  ids["task-redistribute-modal"].style.display = "none";
  const calls = [];
  const toasts = [];
  const loadDetails = [];
  const htmxTriggers = [];
  const sandbox = {
    document: {
      cookie: "csrf_token=csrf-123",
      getElementById(id) {
        if (!ids[id]) ids[id] = element("div");
        return ids[id];
      },
      createElement(tag) { return element(tag); },
    },
    TasksState: { selectedTaskId: TASK, tasks: [{ id: TASK, title: "Six hour task" }] },
    fetch(url, init) {
      const body = init && init.body ? JSON.parse(init.body) : null;
      const call = { url: url, method: (init && init.method) || "GET", body: body };
      calls.push(call);
      if (handlers && typeof handlers[url] === "function") {
        return handlers[url](call);
      }
      if (handlers && typeof handlers.default === "function") {
        return handlers.default(call);
      }
      return Promise.resolve(jsonResponse(404, { error: "not_found" }));
    },
    showToast(message, type) { toasts.push({ message: message, type: type }); },
    loadTaskDetails(taskId) { loadDetails.push(taskId); },
    htmx: { trigger(target, name) { htmxTriggers.push(name); } },
    console,
    setTimeout,
    clearTimeout,
  };
  sandbox.window = sandbox;
  vm.runInNewContext(dataJs, sandbox, { filename: "tasks-redistribution-data.js" });
  vm.runInNewContext(uiJs, sandbox, { filename: "tasks-redistribution.js" });
  return {
    sandbox,
    ids,
    calls,
    toasts,
    loadDetails,
    htmxTriggers,
    panelText: () => ids["task-redistribute-preview"].textContent,
    statusText: () => ids["task-redistribute-status"].textContent,
    executeCalls: () => calls.filter((call) => call.url.indexOf("/redistribution-execute") >= 0),
    previewCalls: () => calls.filter((call) => call.url.indexOf("/redistribution-preview") >= 0),
  };
}

function referenceHandlers(options) {
  const opts = options || {};
  return {
    "/api/people?limit=200": () => Promise.resolve(jsonResponse(200, {
      people: [
        { user_id: BACKUP_5H, first_name: "Backup", last_name: "Five", email: "five@example.test", is_active: true },
        { user_id: BACKUP_3H, first_name: "Backup", last_name: "Three", email: "three@example.test", is_active: true },
        { user_id: ON_LEAVE, first_name: "On", last_name: "Leave", email: "leave@example.test", is_active: true },
        { user_id: UNSKILLED, first_name: "Un", last_name: "Skilled", email: "skill@example.test", is_active: true },
      ],
    })),
    "/api/auth/me": () => Promise.resolve(jsonResponse(200, { id: LEAD })),
    "/api/people/teams": () => Promise.resolve(jsonResponse(200, [])),
    "/api/projects": () => Promise.resolve(jsonResponse(200, [])),
    ["/api/tasks/" + TASK]: () => Promise.resolve(jsonResponse(200, {
      task: {
        id: TASK,
        title: "Six hour task",
        status: "open",
        assignee_id: OWNER,
        updated_at: UPDATED_AT,
        due_date: "2026-12-17T12:00:00Z",
        estimated_hours: 6,
        actual_hours: 2,
      },
    })),
    ["/api/tasks/" + TASK + "/redistribution-preview"]: () => Promise.resolve(jsonResponse(200, previewPayload(opts.evaluation))),
    ["/api/tasks/" + TASK + "/redistribution-execute"]: (call) => {
      if (call.body && call.body.decision) {
        return Promise.resolve(jsonResponse(200, { success: true, decision: call.body.decision }));
      }
      if (opts.execute) return opts.execute(call);
      return Promise.resolve(jsonResponse(200, {
        success: true,
        deduped: false,
        event_id: "88888888-8888-4888-8888-888888888888",
        request_id: call.body.request_id,
        task_id: TASK,
        from_assignee_id: OWNER,
        to_assignee_id: BACKUP_5H,
        decision: "moved",
        reason: "eligible_backup",
        automatic: false,
        updated_at: "2026-12-22T12:01:00Z",
        preview: evaluation(),
      }));
    },
  };
}

async function testPreviewZeroWriteAndApproveOnce() {
  const h = makeHarness(referenceHandlers());
  h.sandbox.openTaskRedistribution();
  await flush();
  assert.strictEqual(h.previewCalls().length, 1);
  assert.strictEqual(h.executeCalls().length, 0, "preview makes zero execute/write calls");
  const text = h.panelText();
  assert.match(text, /Eligible|Backup Five|5h → 1h/);
  assert.match(text, /4h/, "shows estimated remaining hours");
  assert.match(text, /insufficient_capacity|Backup Three/);
  assert.match(text, /on_leave|On Leave/);
  assert.match(text, /missing_skill|Un Skilled/);
  assert.match(text, /2026-12-17T12:00:00Z/, "preserves the original deadline");
  assert.strictEqual(h.ids["task-redistribute-accept-btn"].disabled, false);
  assert.strictEqual(h.executeCalls().length, 0);

  const moved = await h.sandbox.acceptTaskRedistribution();
  assert.strictEqual(moved, true);
  assert.strictEqual(h.executeCalls().length, 1);
  const body = h.executeCalls()[0].body;
  assert.strictEqual(body.approved, true);
  assert.strictEqual(body.backup_id, BACKUP_5H);
  assert.strictEqual(body.expected_updated_at, UPDATED_AT);
  assert.strictEqual(body.previewed_at, PREVIEWED_AT);
  assert.strictEqual(body.policy.mode, "propose");
  assert.strictEqual(body.policy.active, false);
  assert.ok(body.request_id.indexOf("redist-" + TASK) === 0);
  assert.strictEqual(h.statusText(), "Task moved once.");
  assert.ok(h.toasts.some((toast) => toast.type === "success"));
  assert.ok(h.htmxTriggers.includes("taskCreated"));
  assert.ok(h.loadDetails.includes(TASK), "the moved task reloads in the inspector");

  const again = await h.sandbox.acceptTaskRedistribution();
  assert.strictEqual(again, false, "a moved preview cannot execute again");
  assert.strictEqual(h.executeCalls().length, 1, "approval moves once");
}

async function testRetryReusesRequestIdAfterLostResponse() {
  let attempts = 0;
  const h = makeHarness(referenceHandlers({
    execute: (call) => {
      attempts += 1;
      if (attempts === 1) return Promise.reject(new Error("network down"));
      return Promise.resolve(jsonResponse(200, {
        success: true,
        deduped: true,
        request_id: call.body.request_id,
        updated_at: "2026-12-22T12:01:00Z",
        preview: evaluation(),
      }));
    },
  }));
  h.sandbox.openTaskRedistribution();
  await flush();
  const first = await h.sandbox.acceptTaskRedistribution();
  assert.strictEqual(first, false);
  assert.match(h.statusText(), /network down/);
  const failedRequestId = h.executeCalls()[0].body.request_id;
  assert.strictEqual(h.toasts.length, 0, "failed delivery is not a success");
  const second = await h.sandbox.acceptTaskRedistribution();
  assert.strictEqual(second, true);
  assert.strictEqual(h.executeCalls().length, 2);
  assert.strictEqual(h.executeCalls()[1].body.request_id, failedRequestId,
    "retry reuses the same idempotency request id");
  assert.strictEqual(h.executeCalls()[1].body.expected_updated_at, UPDATED_AT);
}

async function testStaleConflictAndBlockedDependencyAreExplained() {
  const stale = makeHarness(referenceHandlers({
    execute: () => Promise.resolve(jsonResponse(409, {
      error: "owner_replied",
      message: "The owner replied after this preview; refresh before moving the task",
      preview: evaluation({
        action: "blocked",
        proposed_assignee_id: null,
        reason: "owner_replied",
        eligible: [],
        last_owner_response_at: "2026-12-22T12:00:30Z",
      }),
    })),
  }));
  stale.sandbox.openTaskRedistribution();
  await flush();
  const moved = await stale.sandbox.acceptTaskRedistribution();
  assert.strictEqual(moved, false);
  assert.match(stale.statusText(), /owner replied after this preview/);
  assert.strictEqual(stale.toasts.length, 0, "stale plan never reports a move");
  assert.strictEqual(stale.ids["task-redistribute-accept-btn"].disabled, true,
    "blocked stale preview cannot be accepted again");

  const blocked = makeHarness(referenceHandlers({
    evaluation: evaluation({
      action: "blocked",
      proposed_assignee_id: null,
      reason: "blocked_by_dependency",
      eligible: [],
      blocked_by: [DEPENDENCY],
      blocked_by_task_id: DEPENDENCY,
      capacity_before: null,
      capacity_after: null,
    }),
  }));
  blocked.sandbox.openTaskRedistribution();
  await flush();
  const text = blocked.panelText();
  assert.match(text, new RegExp(DEPENDENCY), "unfinished predecessor is visible to the lead");
  assert.match(text, /No change proposed/);
  assert.strictEqual(blocked.ids["task-redistribute-accept-btn"].disabled, true);
  assert.strictEqual(blocked.executeCalls().length, 0);
}

async function testDeferAndRejectRecordDecisionWithoutTransfer() {
  for (const decision of ["defer", "reject"]) {
    const h = makeHarness(referenceHandlers());
    h.sandbox.openTaskRedistribution();
    await flush();
    const result = decision === "defer"
      ? await h.sandbox.deferTaskRedistribution()
      : await h.sandbox.rejectTaskRedistribution();
    assert.strictEqual(result, true);
    assert.strictEqual(h.executeCalls().length, 1);
    assert.strictEqual(h.executeCalls()[0].body.decision, decision);
    assert.strictEqual(h.executeCalls()[0].body.expected_updated_at, UPDATED_AT);
    assert.match(h.executeCalls()[0].body.request_id, /^redist-(defer|reject)-/);
    assert.strictEqual(h.ids["task-redistribute-modal"].style.display, "none");
  }
}

function testServerChecklistContracts() {
  for (const needle of [
    "pg_advisory_xact_lock",
    "load_branch_tasks(conn, branch_id)",
    "evaluate_redistribution(&task, &candidates, &policy, &owners, now)",
    "task_redistribution_events",
    "deduped",
    "suppress_pending_jobs(conn, branch_id, task_id, \"owner_changed\", Some(caller))",
    "reconcile_task_reminders(conn, &updated)",
    "notify_party_once",
    "record_event",
    "expected_updated_at",
    "previewed_at",
    "expected_last_owner_response_at",
    "UPDATE tasks SET assignee_id = $1, updated_at = NOW()",
  ]) {
    assert.ok(handler.includes(needle), "redistribution execute contract: " + needle);
  }
  assert.ok(support.includes("resolve_assignee(conn, branch_id, recipient).is_err()"),
    "notifications skip deactivated or cross-branch recipients");
  assert.ok(support.includes("ON CONFLICT (user_id, kind, resource_type, resource_id) DO NOTHING"),
    "recipient notifications are deduplicated");
  assert.match(migration, /CREATE UNIQUE INDEX IF NOT EXISTS uq_task_redistribution_request/);
  assert.match(migration, /\(branch_id, request_id\)/);
  assert.match(rustTests, /fn release_fixture_offers_only_the_five_hour_backup_and_reserves_to_one_hour/);
  assert.match(rustTests, /fn concurrent_four_hour_tasks_cannot_both_reserve_the_same_five_free_hours/);
  assert.match(rustTests, /fn cooldown_stale_plan_blocked_dependencies_and_missing_data_stay_visible_to_lead/);
}

(async () => {
  await testPreviewZeroWriteAndApproveOnce();
  await testRetryReusesRequestIdAfterLostResponse();
  await testStaleConflictAndBlockedDependencyAreExplained();
  await testDeferAndRejectRecordDecisionWithoutTransfer();
  testServerChecklistContracts();
  console.log("issue 4311 tasks redistribution release checklist offline: PASS");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
