#!/usr/bin/env node
"use strict";
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const chatHtml = read("botui/ui/suite/partials/chat.html");
assert.match(chatHtml, /chat-task-deadlines\.js\?v=2/);
const wsB = read("botui/ui/suite/chat/chat-websocket_b.js");
assert.ok(!/ws\.close\(1008/.test(wsB), "WebSocket close must use a browser-valid code");
assert.match(wsB, /ws\.close\(4008, "Session mismatch"\)/);
const multi = read("botui/ui/suite/chat/modules/multichat/04_socket.js");
assert.ok(!/ws\.close\(1008/.test(multi));
assert.match(multi, /ws\.close\(4008, "Session mismatch"\)/);

function fixedDateClass(fixedNow) {
  if (fixedNow == null) return Date;
  return class FixedDate extends Date {
    constructor(...args) { super(...(args.length ? args : [fixedNow])); }
    static now() { return fixedNow; }
  };
}

function loadChat(overrides) {
  const messages = [];
  const statuses = [];
  const doc = {
    cookie: "csrf_token=csrf-123",
    getElementById: function (id) {
      if (id === "messageInput") return overrides.input || { value: "", style: {} };
      if (id === "messageFile") return { files: [] };
      return null;
    },
  };
  const win = {
    document: doc,
    addMessage: function (sender, content) { messages.push({ sender, content }); },
    setChatStatus: function (text) { statuses.push(text); },
    sessionStorage: { getItem: () => null, setItem: () => {} },
    TasksState: { selectedTaskId: overrides.selectedTaskId || null },
    fetch: overrides.fetch,
    gbT: function (key, fallback, params) {
      let text = fallback == null ? key : fallback;
      Object.keys(params || {}).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
      return text;
    },
  };
  const ctx = {
    window: win, document: doc, console: console,
    fetch: function () { return win.fetch.apply(win, arguments); },
    Intl: Intl, Date: fixedDateClass(overrides.now), Object: Object, Array: Array, String: String, Number: Number,
    JSON: JSON, Promise: Promise, RegExp: RegExp, Error: Error,
    encodeURIComponent: encodeURIComponent, decodeURIComponent: decodeURIComponent,
    setTimeout: setTimeout,
  };
  vm.createContext(ctx);
  const file = path.join(ROOT, "botui/ui/suite/chat/chat-task-deadlines.js");
  vm.runInContext(fs.readFileSync(file, "utf8"), ctx, { filename: file });
  return { win: win, doc: doc, messages: messages, statuses: statuses, api: win.GBTasksChatDeadlines };
}

const NOW = Date.parse("2026-12-23T12:00:00Z"); // 09:00 America/Sao_Paulo
const BASE_TASK = {
  id: "33333333-3333-3333-3333-333333333333",
  title: "Launch campaign",
  updated_at: "2026-12-23T12:00:00Z",
  due_timezone: "America/Sao_Paulo",
  due_date: "2026-12-24T15:00:00Z", // 12:00 America/Sao_Paulo
};

function payloadFor(text, task, now) {
  const chat = loadChat({ fetch: async () => ({ ok: true, status: 200, text: async () => "{}" }) });
  return chat.api.buildFollowUpPayload(Object.assign({}, BASE_TASK, task || {}), text, now == null ? NOW : now);
}

function wait(ms) { return new Promise(r => setTimeout(r, ms)); }

(async () => {
  // Detection and scope guards.
  let calls = [];
  let chat = loadChat({
    fetch: async function (url, init) {
      calls.push({ url, method: (init && init.method) || "GET", body: init && init.body ? JSON.parse(init.body) : null });
      if (url.indexOf("/api/tasks/deadlines/overdue") === 0) {
        return { ok: true, status: 200, text: async () => JSON.stringify({
          tasks: [{ id: "11111111-1111-1111-1111-111111111111", title: "Close quarter close", due_date: "2026-12-17T15:00:00Z", due_timezone: "America/Sao_Paulo" }],
          total: 1, count: 1, visible: 1, has_more: false, read_only: true,
        }) };
      }
      return { ok: true, status: 200, text: async () => "{}" };
    },
  });
  assert.strictEqual(chat.api.isReadOnlyQuery("Quais tarefas do meu projeto venceram?"), true);
  assert.strictEqual(chat.api.isReadOnlyQuery("Which tasks are overdue?"), true);
  assert.strictEqual(chat.api.isFollowUpRequest("Cobre só a tarefa selecionada amanhã às 9h"), true);
  assert.strictEqual(chat.api.isRedistributeRequest("Redistribua se atrasar"), true);
  chat.api.intercept("Quais tarefas do meu projeto venceram?", {});
  await wait(20);
  assert.strictEqual(calls.length, 0, "project status query without project context must ask, not default to branch");
  assert.match(chat.messages[chat.messages.length - 1].content, /Select a task, project or owner/);
  assert.match(chat.messages[chat.messages.length - 1].content, /No change was made/);

  // Read-only PT/EN status queries: GET only, zero writes/AutoTask.
  calls = [];
  chat.messages.length = 0;
  chat.api.reset();
  chat.api.intercept("minhas tarefas atrasadas", {});
  await wait(20);
  assert.strictEqual(calls.length, 1);
  assert.strictEqual(calls[0].method, "GET");
  assert.ok(calls[0].url.indexOf("/api/tasks/deadlines/overdue?mine=true") === 0);
  let reply = chat.messages[chat.messages.length - 1].content;
  assert.match(reply, /11111111-1111-1111-1111-111111111111/);
  assert.match(reply, /2026/);
  assert.match(reply, /Read-only: 0 sends, 0 writes, 0 AutoTask executions/);
  assert.match(reply, /app:\/\/tasks\?task_id=11111111-1111-1111-1111-111111111111/);
  assert.ok(calls.every(c => c.method === "GET"));

  calls = [];
  chat.messages.length = 0;
  chat.api.reset();
  chat.api.intercept("Which tasks are overdue in this project?", { project_context: { project_id: "22222222-2222-2222-2222-222222222222", project_name: "Atlas" } });
  await wait(20);
  assert.strictEqual(calls.length, 1);
  assert.ok(calls[0].url.indexOf("project_id=22222222-2222-2222-2222-222222222222") > 0);
  assert.ok(calls.every(c => c.method === "GET"));

  calls = [];
  chat.messages.length = 0;
  chat.api.reset();
  chat.api.intercept("Which tasks are overdue", {});
  await wait(20);
  assert.strictEqual(calls.length, 0, "ambiguous/unscoped query asks clarification");
  assert.match(chat.messages[chat.messages.length - 1].content, /Select a task, project or owner/);

  // Natural-language requested follow-up time maps to the deadline policy offsets.
  let built = payloadFor("Cobre só a tarefa selecionada amanhã às 9h");
  assert.strictEqual(built.requestedMs, Date.parse("2026-12-24T12:00:00Z"));
  assert.strictEqual(built.payload.advance_minutes, 180);
  assert.strictEqual(built.payload.grace_minutes, 0);
  built = payloadFor("Cobre a tarefa amanha as 9h");
  assert.strictEqual(built.payload.advance_minutes, 180);
  assert.strictEqual(built.payload.grace_minutes, 0);
  built = payloadFor("Cobre a tarefa hoje às 17h30");
  assert.strictEqual(built.payload.advance_minutes, 1110); // 17:30 Sao_Paulo = 20:30Z, 18h30 before due
  assert.strictEqual(built.payload.grace_minutes, 0);
  built = payloadFor("Follow up tomorrow at 9am");
  assert.strictEqual(built.payload.advance_minutes, 180);
  assert.strictEqual(built.payload.grace_minutes, 0);
  built = payloadFor("Follow up in 2 hours");
  assert.strictEqual(built.payload.advance_minutes, 1500); // 14:00Z vs 15:00Z next day
  assert.strictEqual(built.payload.grace_minutes, 0);
  built = payloadFor("Cobre em 2 horas");
  assert.strictEqual(built.payload.advance_minutes, 1500);
  assert.strictEqual(built.payload.grace_minutes, 0);
  built = payloadFor("Cobre a tarefa selecionada sem horário");
  assert.strictEqual(built.payload.advance_minutes, 60);
  assert.strictEqual(built.payload.grace_minutes, 30);
  built = payloadFor("Cobre amanhã às 9h", { due_date: "2026-12-24T10:00:00Z" });
  assert.strictEqual(built.payload.advance_minutes, 0);
  assert.strictEqual(built.payload.grace_minutes, 120);
  assert.strictEqual(payloadFor("Cobre hoje às 8h").error.reason, "past");
  assert.strictEqual(payloadFor("Cobre hoje às 9h", {}, NOW + 3600000).error.reason, "past");
  assert.strictEqual(payloadFor("Cobre tomorrow at 9").error.reason, "ambiguous");
  assert.strictEqual(payloadFor("Cobre amanhã às 25h").error.reason, "ambiguous");

  // Past/ambiguous requests never post a preview policy.
  chat = loadChat({
    now: NOW,
    selectedTaskId: "33333333-3333-3333-3333-333333333333",
    fetch: async function (url, init) {
      calls.push({ url, method: (init && init.method) || "GET", body: init && init.body ? JSON.parse(init.body) : null });
      if (url.indexOf("/deadline") >= 0 && url.indexOf("/deadline/policy") < 0) {
        return { ok: true, status: 200, text: async () => JSON.stringify({ task: BASE_TASK, deadline: {} }) };
      }
      return { ok: true, status: 200, text: async () => "{}" };
    },
  });
  calls = [];
  chat.api.intercept("Cobre hoje às 8h", {});
  await wait(20);
  assert.strictEqual(calls.filter(c => c.body && c.body.action === "preview").length, 0);
  assert.match(chat.messages[chat.messages.length - 1].content, /already in the past.*no policy was created/i);
  calls = [];
  chat.api.intercept("Cobre tomorrow at 9", {});
  await wait(20);
  assert.strictEqual(calls.filter(c => c.body && c.body.action === "preview").length, 0);
  assert.match(chat.messages[chat.messages.length - 1].content, /could not resolve a single future time/i);

  // Follow-up preview: preview only writes=0 sends=0, cancel is local, approve twice schedules once.
  const taskId = "33333333-3333-3333-3333-333333333333";
  calls = [];
  chat = loadChat({
    now: NOW,
    selectedTaskId: taskId,
    fetch: async function (url, init) {
      const body = init && init.body ? JSON.parse(init.body) : null;
      calls.push({ url, method: (init && init.method) || "GET", body: body });
      if (url.indexOf("/deadline") >= 0 && url.indexOf("/deadline/policy") < 0) {
        return { ok: true, status: 200, text: async () => JSON.stringify({ task: { id: taskId, title: "Launch campaign", updated_at: "2026-12-23T12:00:00Z", due_timezone: "America/Sao_Paulo", due_date: "2026-12-24T15:00:00Z" }, deadline: {} }) };
      }
      if (url.indexOf("/deadline/policy") >= 0 && body && body.action === "preview") {
        return { ok: true, status: 200, text: async () => JSON.stringify({
          preview: true, task_id: taskId, task_updated_at: "2026-12-23T12:00:00Z", owner_id: "owner-1",
          policy: { mode: "follow_up_only", timezone: "America/Sao_Paulo", grace_minutes: body.grace_minutes, advance_minutes: body.advance_minutes, max_attempts: 1 },
          next_action: { next_stage: "advance", stages: [{ stage: "advance", scheduled_for: "2026-12-24T12:00:00Z" }] }, writes: 0, sends: 0,
        }) };
      }
      if (url.indexOf("/deadline/policy") >= 0 && body && body.action === "approve") {
        return { ok: true, status: 200, text: async () => JSON.stringify({ policy: { status: "active", mode: "follow_up_only" }, request_id: body.request_id }) };
      }
      if (url.indexOf("/deadline/policy") >= 0 && body && body.action === "pause") {
        return { ok: true, status: 200, text: async () => JSON.stringify({ policy: { status: "paused", mode: "follow_up_only" } }) };
      }
      return { ok: true, status: 200, text: async () => "{}" };
    },
  });
  chat.api.intercept("Cobre só a tarefa selecionada amanhã às 9h", {});
  await wait(30);
  const previewCall = calls.find(c => c.body && c.body.action === "preview");
  assert.ok(previewCall);
  assert.strictEqual(previewCall.method, "POST");
  assert.strictEqual(previewCall.body.mode, "follow_up_only");
  assert.strictEqual(previewCall.body.max_attempts, 1);
  assert.strictEqual(previewCall.body.timezone, "America/Sao_Paulo");
  assert.strictEqual(previewCall.body.advance_minutes, 180);
  assert.strictEqual(previewCall.body.grace_minutes, 0);
  assert.ok(previewCall.body.request_id.indexOf("chat-followup:") === 0);
  assert.ok(calls.every(c => !(c.body && c.body.action === "approve")), "preview must not approve or write");
  reply = chat.messages[chat.messages.length - 1].content;
  assert.match(reply, /Follow-up preview/);
  assert.match(reply, /no message sent yet/i);
  assert.match(reply, /America\/Sao_Paulo/);
  assert.match(reply, /Preview writes: 0; sends: 0/);
  assert.match(reply, /no transfer/);
  assert.ok(chat.api.pending());
  assert.strictEqual(chat.api.pending().approved, false);

  // Cancel makes zero API calls and clears pending.
  calls = [];
  chat.api.intercept("cancelar", {});
  await wait(20);
  assert.strictEqual(calls.length, 0);
  assert.strictEqual(chat.api.pending(), null);
  assert.match(chat.messages[chat.messages.length - 1].content, /cancelled.*No policy was approved/i);

  // New preview then approve twice: only one approve POST, same request id.
  chat.api.reset();
  calls = [];
  chat.api.intercept("Cobre só a tarefa selecionada amanhã às 9h", {});
  await wait(30);
  calls = [];
  chat.api.intercept("aprovar", {});
  await wait(30);
  const approveCalls1 = calls.filter(c => c.body && c.body.action === "approve");
  assert.strictEqual(approveCalls1.length, 1);
  const rid = approveCalls1[0].body.request_id;
  assert.ok(rid.indexOf("chat-followup:") === 0);
  assert.strictEqual(approveCalls1[0].body.expected_updated_at, "2026-12-23T12:00:00Z");
  assert.match(chat.messages[chat.messages.length - 1].content, /Follow-up policy approved/);
  calls = [];
  chat.api.intercept("aprovar", {});
  await wait(30);
  assert.strictEqual(calls.filter(c => c.body && c.body.action === "approve").length, 0,
    "second approve must not create/schedule a duplicate follow-up");
  assert.match(chat.messages[chat.messages.length - 1].content, /already approved.*no duplicate follow-up/i);

  // Pause goes through service and reports paused.
  calls = [];
  chat.api.intercept("pausar", {});
  await wait(30);
  assert.ok(calls.some(c => c.body && c.body.action === "pause"));
  assert.match(chat.messages[chat.messages.length - 1].content, /paused.*Pending sends are suppressed/i);

  // Redistribute: no selected task asks instead of writing; with selected previews only.
  calls = [];
  chat = loadChat({
    fetch: async function (url, init) {
      const body = init && init.body ? JSON.parse(init.body) : null;
      calls.push({ url, method: (init && init.method) || "GET", body: body });
      if (url.indexOf("/redistribution-preview") >= 0) {
        return { ok: true, status: 200, text: async () => JSON.stringify({
          evaluation: { proposed_assignee_id: "backup-1", eligible: [{ user_id: "backup-1" }], excluded: [], requires_approval: true, capacity_before: 4, capacity_after: 12 }, writes: 0, transfers: 0,
        }) };
      }
      return { ok: true, status: 200, text: async () => "{}" };
    },
  });
  chat.api.intercept("Redistribua se atrasar", {});
  await wait(20);
  assert.strictEqual(calls.length, 0);
  assert.match(chat.messages[chat.messages.length - 1].content, /Unresolved conditions/);
  assert.match(chat.messages[chat.messages.length - 1].content, /Select a task first/);
  assert.match(chat.messages[chat.messages.length - 1].content, /nothing transferred/i);
  calls = [];
  chat.messages.length = 0;
  chat.api.reset();
  chat.win.TasksState.selectedTaskId = taskId;
  chat.api.intercept("Redistribua se atrasar", {});
  await wait(30);
  assert.strictEqual(calls.length, 1);
  assert.ok(calls[0].url.indexOf("/redistribution-preview") >= 0);
  assert.strictEqual(calls[0].body.policy.mode, "propose");
  assert.strictEqual(calls[0].body.policy.active, false);
  assert.ok(calls.every(c => !(c.url.indexOf("redistribution-execute") >= 0)));
  reply = chat.messages[chat.messages.length - 1].content;
  assert.match(reply, /nothing transferred/i);
  assert.match(reply, /requires approval: yes/i);
  assert.match(reply, /transfers: 0/);

  // Identical titles without selected task ask for clarification and do not write.
  calls = [];
  chat = loadChat({
    fetch: async function (url, init) { calls.push({ url, init }); return { ok: true, status: 200, text: async () => "{}" }; },
  });
  chat.win.__gbTaskCatalog = [
    { id: "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa", title: "Daily close" },
    { id: "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb", title: "Daily close" },
  ];
  chat.api.intercept("Cobre Daily close amanhã", {});
  await wait(20);
  assert.strictEqual(calls.length, 0);
  assert.match(chat.messages[chat.messages.length - 1].content, /Several tasks match that title.*nothing was changed/i);

  // Failed API call cannot produce success claim.
  calls = [];
  chat = loadChat({
    selectedTaskId: taskId,
    fetch: async function (url, init) {
      calls.push({ url, init });
      return { ok: false, status: 503, text: async () => JSON.stringify({ error: "service_unavailable", message: "down" }) };
    },
  });
  chat.api.intercept("Cobre só a tarefa selecionada amanhã às 9h", {});
  await wait(30);
  reply = chat.messages[chat.messages.length - 1].content;
  assert.match(reply, /did not confirm the operation.*No success is claimed/i);
  assert.ok(calls.every(c => !/approved|scheduled/i.test(String(c.url))));

  console.log("issue 4302 Tasks chat deadline separation offline: PASS");
})().catch(function (error) {
  console.error(error);
  process.exit(1);
});
