#!/usr/bin/env node
"use strict";
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const flush = () => new Promise((resolve) => setImmediate(resolve));

const html = read("botui/ui/suite/tasks/tasks.html");
const bootPos = html.indexOf("/suite/tasks/tasks-standalone-boot.js");
const intentPos = html.indexOf("/suite/tasks/tasks-intent-security.js");
assert.ok(bootPos >= 0, "tasks.html loads standalone boot");
assert.ok(intentPos > bootPos, "standalone boot runs before Tasks modules");
assert.match(html, /id="task-list"/);
assert.match(html, /id="task-deadline-section"/);
assert.match(html, /id="task-redistribute-modal"/);
assert.match(html, /tasks-standalone-boot\.js\?v=2/);
assert.match(html, /tasks-scoped-decisions\.js\?v=3/);
assert.match(html, /tasks-scoped-filters\.js\?v=8/);
assert.match(html, /tasks-scoped-actions\.js\?v=2/);
assert.match(html, /tasks-scoped-state\.js\?v=2/);

const boot = read("botui/ui/suite/tasks/tasks-standalone-boot.js");
assert.match(boot, /window\.htmx/);
assert.match(boot, /\/suite\/js\/vendor\/htmx\.min\.js/);
assert.match(boot, /\/suite\/js\/htmx-auth\.js/);
assert.match(boot, /app\.id = "window-tasks"/);
assert.match(boot, /body > \.gb-state/);
assert.match(boot, /htmx\.process\(document\.body\)/);
assert.match(boot, /window\.gbLog/);
assert.match(boot, /\/api\/tasks/);
assert.match(boot, /TasksState\.tasks/);
assert.match(boot, /data-gb-task-state="empty"/);
assert.match(boot, /data-gb-task-state="error"/);
assert.match(boot, /data-gb-tasks-retry/);
assert.match(boot, /later\(done, timeoutMs/);
assert.ok(!/(?<!window\.)\bhtmx\.(process|trigger|ajax)\(/.test(boot),
  "standalone boot never calls bare htmx globals");

const decisions = read("botui/ui/suite/tasks/tasks-scoped-decisions.js");
const match = decisions.match(/function authHeaders\(extra\) \{[\s\S]*?\n\}/);
assert.ok(match, "global authHeaders present");
const doc = {
  cookie: "csrf_token=abc%20123; other=1",
  addEventListener: function () {},
  getElementById: function () { return null; },
  querySelectorAll: function () { return []; },
};
const win = { document: doc };
const ctx = { window: win, document: doc, Object: Object, Array: Array, String: String, decodeURIComponent: decodeURIComponent };
vm.runInNewContext(match[0] + "; window.authHeaders = authHeaders;", ctx);
const h1 = win.authHeaders({ "Content-Type": "application/json" });
assert.strictEqual(h1["X-CSRF-Token"], "abc 123");
assert.strictEqual(h1["Content-Type"], "application/json");
win.GBSecurity = { buildAuthHeaders: (base) => Object.assign({}, base, { Authorization: "Bearer test.jwt.token" }) };
const h2 = win.authHeaders({});
assert.strictEqual(h2.Authorization, "Bearer test.jwt.token");
assert.strictEqual(h2["X-CSRF-Token"], "abc 123");
assert.match(decisions, /function updateScopedTask\(/);
assert.match(decisions, /TasksState\.selectedDecision = null/);
assert.match(decisions, /updateScopedTask\(taskId, nextTask, false\)/);
assert.match(decisions, /updateScopedTask\(taskId, null, true\)/);
assert.ok(!/(?<!window\.)\bhtmx\.(process|trigger|ajax)\(/.test(decisions),
  "scoped decisions guard every htmx call");

const filters = read("botui/ui/suite/tasks/tasks-scoped-filters.js");
assert.match(filters, /showTaskListError\(list, error && error\.status/);
assert.match(filters, /if \(typeof window\.syncTaskFilters === "function"\)[\s\S]*window\.syncTaskFilters\(\);/);
assert.match(filters, /window\.syncTaskFilters\(\);\s*\} else \{\s*loadTaskList\("\/api\/ui\/tasks\?filter=all"/);

const deadline = read("botui/ui/suite/tasks/tasks-deadline-response.js");
assert.match(deadline, /\/api\/tasks\/" \+ encodeURIComponent\(state\.taskId\) \+ "\/deadline\/respond"/);
assert.match(deadline, /expected_updated_at: state\.task/);
const reminders = read("botui/ui/suite/tasks/tasks-reminders.js");
assert.match(reminders, /\/deadline\/policy/);
assert.match(reminders, /data-gb-reminder-action="pause"/);
assert.match(reminders, /host\.id = "task-deadline-panel"/);
const redistribution = read("botui/ui/suite/tasks/tasks-redistribution.js");
assert.match(redistribution, /\/redistribution-preview/);
assert.match(redistribution, /\/redistribution-execute/);
assert.match(redistribution, /request_id: state\.requestId/);
assert.match(redistribution, /expected_updated_at: state\.task\.updated_at/);

function makeClassList() {
  const classes = new Set();
  return {
    add: function () { Array.prototype.forEach.call(arguments, (c) => classes.add(c)); },
    remove: function () { Array.prototype.forEach.call(arguments, (c) => classes.delete(c)); },
    contains: function (name) { return classes.has(name); },
  };
}

function bootContext(fetchImpl, preloadedTasks, lateHtmx) {
  const root = {
    id: "window-tasks",
    style: {},
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; },
  };
  const list = {
    id: "task-list",
    style: {},
    attrs: {},
    innerHTML: '<div class="loading-state">Loading tasks...</div>',
    setAttribute: function (key, value) { this.attrs[key] = String(value); },
    getAttribute: function (key) { return this.attrs[key] === undefined ? null : this.attrs[key]; },
    addEventListener: function () {},
    querySelector: function (selector) {
      if (selector === ".task-card") return this.innerHTML.indexOf('class="task-card') !== -1 ? {} : null;
      if (selector === "[data-gb-task-state]") return this.innerHTML.indexOf("data-gb-task-state") !== -1 ? {} : null;
      if (selector === ".tw-task-list-empty") return this.innerHTML.indexOf("tw-task-list-empty") !== -1 ? {} : null;
      if (selector === "[data-gb-states-block]") return this.innerHTML.indexOf("data-gb-states-block") !== -1 ? {} : null;
      return null;
    },
    querySelectorAll: function () { return []; },
  };
  const appendedScripts = [];
  const documentStub = {
    readyState: "complete",
    cookie: "",
    head: lateHtmx ? { appendChild: function (script) { appendedScripts.push(script); } } : null,
    documentElement: lateHtmx ? { appendChild: function (script) { appendedScripts.push(script); } } : null,
    getElementById: function (id) {
      if (id === "window-tasks") return root;
      if (id === "task-list") return list;
      return null;
    },
    querySelector: function (selector) {
      if (selector === '[data-gb-app="tasks"]') return root;
      if (selector === "#task-list") return list;
      return null;
    },
    querySelectorAll: function () { return []; },
    addEventListener: function () {},
    createElement: lateHtmx ? function (tag) {
      return { tagName: tag, setAttribute: function () {}, getAttribute: function () { return null; } };
    } : undefined,
  };
  const context = {
    document: documentStub,
    console,
    Promise,
    Date,
    Object,
    Array,
    String,
    Number,
    isFinite,
    decodeURIComponent,
    setTimeout: function (fn, ms) { if (!ms) setImmediate(fn); return 1; },
    clearTimeout: function () {},
    fetch: fetchImpl,
  };
  context.window = context;
  if (preloadedTasks) {
    context.TasksState = {
      selectedTaskId: null,
      currentFilter: "all",
      tasks: preloadedTasks.slice(),
    };
  }
  vm.runInNewContext(boot, context, { filename: "tasks-standalone-boot.js" });
  return { ctx: context, list: list, appendedScripts: appendedScripts };
}

function okResponse(tasks) {
  return {
    ok: true,
    status: 200,
    json: function () { return Promise.resolve({ tasks: tasks }); },
  };
}

async function main() {
  let fetchCalls = 0;
  const rendered = bootContext(function (url, options) {
    fetchCalls += 1;
    assert.strictEqual(url, "/api/tasks");
    assert.strictEqual(options.method, "GET");
    assert.strictEqual(options.credentials, "same-origin");
    return Promise.resolve(okResponse([
      { id: "t1", title: "Fix deploy", status: "running", priority: "high", progress: 50 },
    ]));
  });
  await flush();
  assert.strictEqual(fetchCalls, 1, "standalone boot fetches JSON tasks without htmx");
  assert.match(rendered.list.innerHTML, /class="task-card /);
  assert.match(rendered.list.innerHTML, /data-task-id="t1"/);
  assert.match(rendered.list.innerHTML, /Fix deploy/);
  assert.strictEqual(rendered.list.attrs["aria-busy"], "false");
  assert.strictEqual(rendered.ctx.TasksState.tasks.length, 1, "API tasks stored in TasksState");
  assert.strictEqual(rendered.ctx.TasksState.tasks[0].title, "Fix deploy");
  assert.doesNotThrow(function () { rendered.ctx.GBTasksStandalone.processPage(); },
    "processPage is safe with htmx undefined");

  const late = bootContext(function () {
    return Promise.resolve(okResponse([{ id: "t2", title: "Late htmx card", status: "todo" }]));
  }, null, true);
  await flush();
  assert.ok(late.appendedScripts.some((script) => script.src.indexOf("htmx") !== -1),
    "standalone boot still tries to load htmx in the background");
  assert.match(late.list.innerHTML, /Late htmx card/,
    "late/blocked htmx never blocks API card rendering");

  const empty = bootContext(function () {
    return Promise.resolve(okResponse([]));
  });
  await flush();
  assert.match(empty.list.innerHTML, /data-gb-task-state="empty"/);
  assert.match(empty.list.innerHTML, /No tasks yet/);
  assert.strictEqual(empty.ctx.TasksState.tasks.length, 0);

  const failed = bootContext(function () {
    return Promise.resolve({ ok: false, status: 503, json: function () { return Promise.resolve({}); } });
  });
  await flush();
  assert.match(failed.list.innerHTML, /data-gb-task-state="error"/);
  assert.match(failed.list.innerHTML, /Could not load tasks/);
  assert.match(failed.list.innerHTML, /503/);
  assert.match(failed.list.innerHTML, /data-gb-tasks-retry/);

  let storeFetch = 0;
  const fromStore = bootContext(function () {
    storeFetch += 1;
    return Promise.resolve(okResponse([]));
  }, [{ id: "s1", title: "From store", status: "todo" }]);
  await flush();
  assert.strictEqual(storeFetch, 0, "stored tasks render without an API request");
  assert.match(fromStore.list.innerHTML, /From store/);
  assert.match(fromStore.list.innerHTML, /data-task-id="s1"/);

  const selectedOption = { classList: makeClassList() };
  const section = {
    style: { display: "flex" },
    querySelector: function () { return null; },
    appendChild: function () {},
  };
  const badge = { textContent: "awaiting", className: "task-card-status blocked" };
  let cardRemoved = false;
  const card = {
    classList: makeClassList(),
    querySelector: function (selector) { return selector === ".task-card-status" ? badge : null; },
    parentNode: { removeChild: function () { cardRemoved = true; } },
  };
  const decisionsRoot = {
    querySelector: function (selector) {
      if (selector === ".decision-option.selected") return selectedOption;
      if (selector === ".decision-required-section") return section;
      if (selector === '.task-card[data-task-id="t1"]') return card;
      if (selector === ".decision-error") return null;
      return null;
    },
    querySelectorAll: function (selector) {
      return selector === ".decision-option" ? [selectedOption] : [];
    },
  };
  const listEl = {
    getAttribute: function () { return "/api/ui/tasks?filter=all"; },
    setAttribute: function () {},
  };
  const fetched = [];
  const toasts = [];
  const listLoads = [];
  const events = [];
  const decisionsCtx = {
    console,
    TasksState: {
      selectedTaskId: "t1",
      selectedDecision: "approve",
      tasks: [{ id: "t1", title: "Needs decision", status: "awaiting" }],
    },
    document: {
      cookie: "",
      body: { dispatchEvent: function (event) { events.push(event.type); } },
      getElementById: function (id) {
        if (id === "window-tasks") return decisionsRoot;
        if (id === "task-list") return listEl;
        return null;
      },
      createElement: function () {
        return { setAttribute: function () {}, appendChild: function () {}, remove: function () {} };
      },
    },
    CustomEvent: function (type, options) { this.type = type; this.detail = options; },
    showToast: function (message, type) { toasts.push({ message: message, type: type }); },
    loadTaskDetails: function () {},
    loadTaskList: function (url, options) { listLoads.push({ url: url, options: options }); },
    gbConfirm: function () { return Promise.resolve(true); },
    setTimeout: function (fn) { setImmediate(fn); return 1; },
    clearTimeout: function () {},
    fetch: function (url, options) {
      fetched.push({ url: url, options: options });
      let body = { success: true };
      if (/\/decide$/.test(url)) body = { success: true, task: { id: "t1", status: "running" } };
      if (/\/complete$/.test(url)) body = { success: true, task: { id: "t1", status: "completed" } };
      if (/\/reopen$/.test(url)) body = { success: true, task: { id: "t1", status: "todo" } };
      return Promise.resolve({
        ok: true,
        status: 200,
        json: function () { return Promise.resolve(body); },
      });
    },
  };
  decisionsCtx.window = decisionsCtx;
  vm.runInNewContext(decisions, decisionsCtx, { filename: "tasks-scoped-decisions.js" });

  decisionsCtx.submitDecision();
  await flush();
  assert.match(fetched[0].url, /\/api\/tasks\/t1\/decide$/);
  assert.strictEqual(fetched[0].options.method, "POST");
  assert.strictEqual(JSON.parse(fetched[0].options.body).decision, "approve");
  assert.strictEqual(decisionsCtx.TasksState.selectedDecision, null,
    "successful decision clears selected decision");
  assert.strictEqual(decisionsCtx.TasksState.tasks[0].status, "running",
    "successful decision updates TasksState task status");
  assert.strictEqual(badge.textContent, "running", "decision updates the visible card status");
  assert.ok(badge.className.indexOf("running") !== -1);
  assert.strictEqual(section.style.display, "none", "decision section hides on success");
  assert.ok(listLoads.length >= 1, "decision refreshes the task list");
  assert.ok(events.indexOf("taskCreated") !== -1, "decision dispatches taskCreated without htmx");
  assert.ok(toasts.some((toast) => toast.type === "success"));

  decisionsCtx.completeTask("t1");
  await flush();
  assert.strictEqual(decisionsCtx.TasksState.tasks[0].status, "completed");
  assert.strictEqual(badge.textContent, "completed");
  assert.ok(badge.className.indexOf("complete") !== -1);

  decisionsCtx.reopenTask("t1");
  await flush();
  assert.strictEqual(decisionsCtx.TasksState.tasks[0].status, "todo");
  assert.strictEqual(badge.textContent, "todo");

  decisionsCtx.deleteTask("t1");
  await flush();
  assert.strictEqual(decisionsCtx.TasksState.tasks.length, 0, "delete removes task from store");
  assert.strictEqual(decisionsCtx.TasksState.selectedTaskId, null, "delete clears selected task");
  assert.strictEqual(cardRemoved, true, "delete removes the card from the DOM");

  console.log("issue 4301 Tasks standalone route and auth headers offline: PASS");
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
