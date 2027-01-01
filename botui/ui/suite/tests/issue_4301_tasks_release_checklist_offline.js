#!/usr/bin/env node
"use strict";
/*
 * #4301 — release checklist offline evidence: fake-clock/captured-notification
 * integration fixture covers 101+ tasks, holiday, missing deadlines, tenant /
 * inaccessible-project isolation, blocker/ETA/grace/escalation branches; chat
 * status queries agree on 101 tasks with zero writes; inaccessible project
 * errors are truthful; server dedupe/audit contracts are present.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const chatSource = read("botui/ui/suite/chat/chat-task-deadlines.js");
const fixture = read("botserver/crates/bottasks/src/deadline_reply_timeline_fixture.rs");
const timelineTests = read("botserver/crates/bottasks/src/deadline_reply_timeline_tests.rs");
const timelineActions = read("botserver/crates/bottasks/src/deadline_reply_actions.rs");
const deliveryTests = read("botserver/crates/bottasks/src/deadline_delivery_tests.rs");
const delivery = read("botserver/crates/bottasks/src/deadline_delivery.rs");
const migration = read("botserver/migrations/6.10.2-tasks-deadlines/up.sql");

function loadChat(fetchImpl, options) {
  const opts = options || {};
  const messages = [];
  const statuses = [];
  const doc = {
    cookie: "csrf_token=csrf-123",
    getElementById() { return null; },
  };
  const win = {
    document: doc,
    addMessage(sender, content) { messages.push({ sender: sender, content: content }); },
    setChatStatus(text) { statuses.push(text); },
    sessionStorage: { getItem: () => null, setItem: () => {} },
    TasksState: { selectedTaskId: opts.selectedTaskId || null },
    fetch: fetchImpl,
    gbT(key, fallback, params) {
      let text = fallback == null ? key : fallback;
      Object.keys(params || {}).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
      return text;
    },
  };
  const ctx = {
    window: win,
    document: doc,
    console: console,
    fetch: function () { return win.fetch.apply(win, arguments); },
    Intl: Intl,
    Date: opts.Date || Date,
    Object: Object,
    Array: Array,
    String: String,
    Number: Number,
    JSON: JSON,
    Promise: Promise,
    RegExp: RegExp,
    Error: Error,
    encodeURIComponent: encodeURIComponent,
    decodeURIComponent: decodeURIComponent,
    setTimeout: setTimeout,
  };
  vm.createContext(ctx);
  vm.runInContext(chatSource, ctx, { filename: "chat-task-deadlines.js" });
  return { win: win, messages: messages, statuses: statuses, api: win.GBTasksChatDeadlines };
}

async function wait(ms) {
  await new Promise((resolve) => setTimeout(resolve, ms));
}

function overduePayload() {
  const tasks = Array.from({ length: 100 }, (_, index) => ({
    id: "10000000-0000-4000-8000-" + String(index).padStart(12, "0"),
    title: "Overdue task " + String(index).padStart(3, "0"),
    due_date: "2026-12-17T15:00:00Z",
    due_timezone: "America/Sao_Paulo",
  }));
  return {
    tasks: tasks,
    count: 100,
    total: 101,
    visible: 100,
    offset: 0,
    limit: 100,
    has_more: true,
    read_only: true,
  };
}

async function testStatusQueriesAgreeAt101TasksWithZeroWrites() {
  for (const [query, extra] of [
    ["minhas tarefas atrasadas", {}],
    ["Which of my tasks are overdue?", {}],
    ["Which tasks are overdue?", { project_context: { project_id: "99999999-9999-4999-8999-999999999999", project_name: "Atlas" } }],
  ]) {
    const calls = [];
    const chat = loadChat(async (url, init) => {
      calls.push({ url: url, method: (init && init.method) || "GET", body: init && init.body ? JSON.parse(init.body) : null });
      return { ok: true, status: 200, text: async () => JSON.stringify(overduePayload()) };
    });
    chat.api.intercept(query, extra);
    await wait(30);
    assert.strictEqual(calls.length, 1);
    assert.strictEqual(calls[0].method, "GET", "status question is read-only");
    assert.ok(calls[0].url.indexOf("/api/tasks/deadlines/overdue?") === 0);
    assert.ok(calls.every((call) => call.method === "GET" && !call.body), "no policy/message/ownership write");
    const reply = chat.messages[chat.messages.length - 1].content;
    assert.match(reply, /Overdue tasks \(101\)/, "reply uses the API total count");
    const bullets = reply.split("\n").filter((line) => line.indexOf("- **") === 0);
    assert.strictEqual(bullets.length, 50, "large risk lists are bounded in chat");
    assert.match(reply, /More tasks exist; narrow the scope to see the rest\./);
    assert.match(reply, /Read-only: 0 sends, 0 writes, 0 AutoTask executions\./);
    assert.match(reply, /app:\/\/tasks\?task_id=10000000-0000-4000-8000-000000000000/);
    if (extra.project_context) {
      assert.ok(calls[0].url.indexOf("project_id=99999999-9999-4999-8999-999999999999") > 0);
    } else {
      assert.ok(calls[0].url.indexOf("mine=true") > 0);
    }
  }
}

async function testInaccessibleProjectIsTruthfulAndZeroWrite() {
  const calls = [];
  const chat = loadChat(async (url, init) => {
    calls.push({ url: url, method: (init && init.method) || "GET" });
    return { ok: false, status: 403, text: async () => JSON.stringify({ error: "forbidden", message: "Project is not accessible" }) };
  });
  chat.api.intercept("Which tasks are overdue?", {
    project_context: { project_id: "99999999-9999-4999-8999-999999999999", project_name: "Restricted" },
  });
  await wait(30);
  assert.strictEqual(calls.length, 1);
  assert.ok(calls.every((call) => call.method === "GET"), "inaccessible project never writes");
  const reply = chat.messages[chat.messages.length - 1].content;
  assert.match(reply, /Project is not accessible/);
  assert.match(reply, /No success is claimed and nothing was changed/);
  assert.doesNotMatch(reply, /Overdue tasks \(/);
}

function testFakeClockCapturedSinkFixtureCoversReleaseChecklist() {
  for (const needle of [
    "FakeClock",
    "CapturedNotificationSink",
    "NotificationSink",
    "TimelineWorld",
    "add_task_without_deadline",
    "holidays",
    "unanswered_business_minutes",
  ]) {
    assert.ok(fixture.includes(needle), "timeline fixture contains " + needle);
  }
  for (const needle of [
    "attach_blocker",
    "submit_reply",
    "review_eta",
    "reassign",
    "close_task",
    "reopen_task",
  ]) {
    assert.ok(timelineActions.includes(needle), "timeline actions contain " + needle);
  }
  for (const needle of [
    "release_checklist_scales_past_100_tasks_with_missing_deadlines_holiday_and_tenant_isolation",
    "for index in 0..101",
    "Missing deadline task",
    "Inaccessible project task",
    "other_branch",
    "holiday-aware escalation job",
    "weekend and the Monday holiday defer escalation to Tuesday",
    "blocker",
    "eta",
    "grace",
    "escalation",
  ]) {
    assert.ok(timelineTests.includes(needle), "timeline tests cover " + needle);
  }
  assert.ok(deliveryTests.includes("fake_clock_records_advance_at_1600_and_grace_at_1730_without_autotask_reminders"));
  assert.ok(deliveryTests.includes("two_workers_restart_after_provider_acceptance_and_replay_emit_one_notice_per_stage"));
  assert.ok(deliveryTests.includes("Weekend + holiday crossing"));
  for (const needle of [
    "FOR UPDATE SKIP LOCKED",
    "ON CONFLICT (user_id, kind, resource_type, resource_id) DO NOTHING",
    "reminder_duplicate_suppressed",
    "reminder_suppressed",
    "delivery_failed",
    "reminder_exception_routed",
    "task_closed",
    "task_paused",
    "policy_inactive",
    "blocked_dependency",
    "deadline_changed",
    "owner_changed",
  ]) {
    assert.ok(delivery.includes(needle), "delivery worker/audit contains " + needle);
  }
  assert.match(migration, /CREATE UNIQUE INDEX IF NOT EXISTS uq_task_reminder_job_key/);
  assert.match(migration, /CREATE UNIQUE INDEX IF NOT EXISTS uq_task_deadline_response_request/);
  assert.match(migration, /CREATE TABLE IF NOT EXISTS task_deadline_events/);
}

(async () => {
  await testStatusQueriesAgreeAt101TasksWithZeroWrites();
  await testInaccessibleProjectIsTruthfulAndZeroWrite();
  testFakeClockCapturedSinkFixtureCoversReleaseChecklist();
  console.log("issue 4301 tasks release checklist offline: PASS");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
