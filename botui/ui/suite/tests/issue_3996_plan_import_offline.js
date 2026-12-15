#!/usr/bin/env node
"use strict";

/*
 * #3996 — a rejected Plan JSON import must leave the active plan, its local
 * cache and the pending sync untouched. Drives the shipped modules on mini_dom.
 * Run: node botui/ui/suite/tests/issue_3996_plan_import_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const flush = (times) => Promise.all(Array.from({ length: times || 4 }, () => new Promise((resolve) => setTimeout(resolve, 0))));

let passed = 0;
let failed = 0;
const failures = [];

function record(label, success, detail) {
  if (success) {
    passed += 1;
    console.log("PASS " + label);
  } else {
    failed += 1;
    failures.push(label + (detail ? " — " + detail : ""));
    console.error("FAIL " + label + (detail ? " — " + detail : ""));
  }
}

async function step(label, fn) {
  try {
    await fn();
    record(label, true);
  } catch (error) {
    record(label, false, error && (error.message || String(error)));
  }
}

function memoryStorage() {
  const map = new Map();
  const storage = {
    writes: 0,
    getItem(key) { return map.has(String(key)) ? map.get(String(key)) : null; },
    setItem(key, value) { storage.writes += 1; map.set(String(key), String(value)); },
    removeItem(key) { map.delete(String(key)); },
    clear() { map.clear(); },
    get length() { return map.size; },
    _map: map,
  };
  return storage;
}

function parseFtl(locale) {
  const source = read("botlib/locales/" + locale + "/plan-import.ftl");
  const table = {};
  source.split("\n").forEach((line) => {
    const trimmed = line.trim();
    if (!trimmed || trimmed.charAt(0) === "#") return;
    const eq = trimmed.indexOf("=");
    if (eq < 0) return;
    table[trimmed.slice(0, eq).trim()] = trimmed.slice(eq + 1).trim();
  });
  return table;
}

const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const CATALOGS = {};
LOCALES.forEach((locale) => { CATALOGS[locale] = parseFtl(locale); });
let locale = "en";

function withParams(text, params) {
  if (!params || typeof params !== "object") return String(text);
  return String(text).replace(/\{\s*([^{}]+?)\s*\}/g, (token, name) =>
    Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token);
}

function fakeGbT(key, fallback, params) {
  const table = CATALOGS[locale] || {};
  const text = Object.prototype.hasOwnProperty.call(table, key) ? table[key] : fallback;
  return withParams(text == null ? key : text, params);
}

function buildPlanDoc() {
  const doc = createDocument();
  const appRoot = doc.createElement("div");
  appRoot.setAttribute("id", "plan-app");
  doc.body.appendChild(appRoot);
  const content = doc.createElement("div");
  content.setAttribute("id", "plan-content");
  appRoot.appendChild(content);
  const status = doc.createElement("span");
  status.setAttribute("id", "saveStatus");
  appRoot.appendChild(status);
  const modal = doc.createElement("div");
  modal.setAttribute("id", "plan-modal-container");
  appRoot.appendChild(modal);
  return { doc, appRoot, content };
}

function makeSandbox(doc, storage, fetchImpl, modal) {
  const sandbox = {
    console, JSON, Date, Math, Object, Array, String, Number, Boolean, Error,
    RegExp, Promise, parseInt, parseFloat, isNaN, encodeURIComponent,
    setTimeout, clearTimeout, setInterval: () => 0, clearInterval: () => {},
    document: doc,
    localStorage: storage,
    sessionStorage: memoryStorage(),
    fetch: fetchImpl,
    GBModal: modal,
    gbFormatDate: () => "date",
    gbT: fakeGbT,
    alert: (message) => { modal.alerts.push(String(message)); },
    Event: function Event(type) {
      this.type = String(type);
      this.preventDefault = function () {};
      this.stopPropagation = function () {};
    },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  const listeners = Object.create(null);
  sandbox.addEventListener = (type, handler) => {
    (listeners[type] || (listeners[type] = [])).push(handler);
  };
  sandbox.removeEventListener = (type, handler) => {
    listeners[type] = (listeners[type] || []).filter((item) => item !== handler);
  };
  sandbox.dispatchEvent = (event) => {
    if (!event.target) event.target = sandbox;
    (listeners[event.type] || []).slice().forEach((handler) => handler.call(sandbox, event));
    return true;
  };
  vm.createContext(sandbox);
  return sandbox;
}

function file(text, reject) {
  return {
    text() {
      return reject ? Promise.reject(new Error("read failed")) : Promise.resolve(text);
    },
  };
}

function makeTasks(count) {
  const now = Date.now();
  return Array.from({ length: count }, (_, index) => ({
    id: "t-" + (index + 1),
    title: "Task " + (index + 1),
    status: ["todo", "inprogress", "review", "done"][index % 4],
    priority: ["low", "medium", "high", "urgent"][index % 4],
    start: now + index * 86400000,
    end: now + (index + 2) * 86400000,
    progress: 10 * index,
    assignee: "Ana",
    tags: ["tag"],
    depends: [],
  }));
}

const PLAN_ID = "11111111-1111-1111-1111-111111111111";

function seedPlan(count) {
  return {
    id: PLAN_ID,
    title: "Release plan",
    tasks: makeTasks(count),
    members: [],
    createdAt: Date.now(),
  };
}

async function boot(seed) {
  const ctx = buildPlanDoc();
  const storage = memoryStorage();
  const key = "gb-plan-data:default:anonymous";
  storage.setItem(key, JSON.stringify(seed));
  storage.writes = 0;
  const calls = [];
  const modal = { alerts: [], confirms: [], answer: true };
  modal.alert = function (message) { modal.alerts.push(String(message)); return Promise.resolve(); };
  modal.confirm = function (message, title) {
    modal.confirms.push({ message: String(message), title: String(title) });
    return Promise.resolve(modal.answer);
  };
  const sandbox = makeSandbox(ctx.doc, storage, function (url, options) {
    const target = String(url);
    calls.push({ url: target, options });
    if (target === "/api/plan") {
      return Promise.resolve({
        ok: true, status: 200,
        json: () => Promise.resolve({ ok: true, plan: { id: "22222222-2222-2222-2222-222222222222" } }),
      });
    }
    return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve({ ok: true }) });
  }, modal);
  const files = [
    "botui/ui/suite/plan/modules/01_state_helpers.js",
    "botui/ui/suite/plan/modules/02_render.js",
    "botui/ui/suite/plan/modules/03_editor_actions.js",
    "botui/ui/suite/plan/modules/03b_import.js",
    "botui/ui/suite/plan/modules/04_boot.js",
    "botui/ui/suite/plan/modules/05_selection_move.js",
  ];
  files.forEach((rel) => vm.runInContext(read(rel), sandbox, { filename: path.basename(rel) }));
  sandbox.dispatchEvent({ type: "DOMContentLoaded", target: sandbox });
  await flush(3);
  calls.length = 0;
  storage.writes = 0;
  modal.alerts.length = 0;
  modal.confirms.length = 0;
  return { ctx, sandbox, storage, calls, modal, key };
}

function snapshot(run) {
  const app = run.sandbox.__gbPlan;
  return {
    data: JSON.stringify(app.Store.data),
    cache: run.storage.getItem(run.key),
    writes: run.storage.writes,
    calls: run.calls.length,
    alerts: run.modal.alerts.length,
  };
}

function unchanged(run, before, label) {
  const after = snapshot(run);
  assert.strictEqual(after.data, before.data, label + ": Store.data changed");
  assert.strictEqual(after.cache, before.cache, label + ": local cache changed");
  assert.strictEqual(after.writes, before.writes, label + ": storage was written");
  assert.strictEqual(after.calls, before.calls, label + ": a sync request was sent");
}

async function importText(run, text, reject) {
  const app = run.sandbox.__gbPlan;
  const input = run.ctx.doc.createElement("input");
  input.type = "file";
  input.value = "C:\\fakepath\\plan.json";
  input.files = [file(text, reject)];
  await app.onImportFile({ target: input });
  await flush(3);
  return input;
}

/* ── validation units ─────────────────────────────────────────────────── */

async function validationUnits() {
  const run = await boot(seedPlan(7));
  const app = run.sandbox.__gbPlan;
  const valid = { title: "T", status: "todo", priority: "low", tags: [], depends: [] };
  const cases = [
    [{ tasks: [null] }, "shape"],
    [{ tasks: [{ id: "a", status: "todo" }] }, "title"],
    [{ tasks: [Object.assign({}, valid, { id: "t-1" }), { id: "t-1", title: "dup" }] }, "id"],
    [{ tasks: [{ id: "a", title: "bad", start: "2026-01-01" }] }, "dates"],
    [{ tasks: [{ id: "a", title: "bad", start: 20, end: 10 }] }, "range"],
    [{ tasks: [{ id: "a", title: "bad", progress: 101 }] }, "progress"],
    [{ tasks: [{ id: "a", title: "bad", status: "doing" }] }, "status"],
    [{ tasks: [{ id: "a", title: "bad", priority: "critical" }] }, "priority"],
    [{ tasks: [{ id: "a", title: "bad", tags: "one" }] }, "lists"],
  ];
  await step("validation: each malformed field names the reason and its record", () => {
    cases.forEach(([plan, reason]) => {
      const result = app.validatePlanImport(plan);
      assert.strictEqual(result.error, "task", "expected task error for " + reason);
      assert.strictEqual(result.reason, reason);
      assert.strictEqual(result.index, reason === "id" ? 2 : 1);
    });
    assert.strictEqual(app.validatePlanImport({ title: "Broken", tasks: {} }).error, "plan-import-error-tasks");
    assert.strictEqual(app.validatePlanImport([]).error, "plan-invalid-file");
    assert.deepStrictEqual(app.validatePlanImport({ title: "ok", tasks: [valid] }).tasks.length, 1);
  });
}

/* ── rejections keep the plan ─────────────────────────────────────────── */

async function rejectionsKeepPlan() {
  const run = await boot(seedPlan(7));
  let before = snapshot(run);

  await step("reject: malformed JSON keeps the old plan, cache and sync", async () => {
    const input = await importText(run, '{"title":"Broken",');
    assert(/not valid JSON/.test(run.modal.alerts[run.modal.alerts.length - 1]),
      run.modal.alerts[run.modal.alerts.length - 1]);
    assert.strictEqual(input.value, "", "the picker is reset so the corrected file can be chosen");
    unchanged(run, before, "malformed JSON");
  });

  await step("reject: tasks as an object keeps the old plan and cache", async () => {
    await importText(run, '{"title":"Broken","tasks":{}}');
    assert(/tasks list/.test(run.modal.alerts[run.modal.alerts.length - 1]),
      run.modal.alerts[run.modal.alerts.length - 1]);
    unchanged(run, before, "tasks as object");
  });

  await step("reject: a malformed task halfway through a valid array writes nothing", async () => {
    const plan = {
      title: "Half",
      tasks: [
        { id: "ok-1", title: "First", status: "todo", priority: "low", start: 1, end: 2, progress: 10, tags: [], depends: [] },
        { id: "ok-2", title: "Second", status: "done", priority: "high", start: 1, end: 2, progress: 100, tags: [], depends: [] },
        { id: "bad-3", title: "Third", status: "todo", priority: "low", start: 1, end: 2, progress: 140, tags: [], depends: [] },
      ],
    };
    await importText(run, JSON.stringify(plan));
    const last = run.modal.alerts[run.modal.alerts.length - 1];
    assert(/Task 3/.test(last), last);
    assert(/progress/.test(last), last);
    unchanged(run, before, "malformed task");
  });

  await step("reject: an unreadable file keeps the old plan", async () => {
    await importText(run, "", true);
    assert(/could not be read/.test(run.modal.alerts[run.modal.alerts.length - 1]),
      run.modal.alerts[run.modal.alerts.length - 1]);
    unchanged(run, before, "unreadable file");
  });

  await step("reject: pt-BR copy names the record and the reason", async () => {
    locale = "pt-BR";
    const plan = { title: "Metade", tasks: [makeTasks(2)[0], { id: "bad", title: "Ruim", status: "todo", progress: 999 }] };
    await importText(run, JSON.stringify(plan));
    const last = run.modal.alerts[run.modal.alerts.length - 1];
    assert(/A tarefa 2/.test(last), last);
    assert(/progresso/.test(last), last);
    locale = "en";
    unchanged(run, before, "pt-BR rejection");
  });

  await step("cancel: a valid import keeps the old board and cache", async () => {
    run.modal.answer = false;
    await importText(run, JSON.stringify(seedPlan(2)));
    assert.strictEqual(run.modal.confirms.length, 1, "the replace is previewed first");
    assert(/Import 2 task/.test(run.modal.confirms[0].message), run.modal.confirms[0].message);
    assert(/current plan and its 7 task/.test(run.modal.confirms[0].message), run.modal.confirms[0].message);
    assert(/cancelled/.test(run.modal.alerts[run.modal.alerts.length - 1]),
      run.modal.alerts[run.modal.alerts.length - 1]);
    unchanged(run, before, "cancelled import");
  });
}

/* ── committed import ─────────────────────────────────────────────────── */

async function acceptedImport() {
  const run = await boot(seedPlan(7));
  const app = run.sandbox.__gbPlan;
  run.modal.answer = true;
  const plan = {
    title: "Imported plan",
    tasks: [
      { id: "keep-1", title: "  First  ", status: "review", priority: "urgent", start: 10, end: 20, progress: 50, tags: ["a"], depends: [] },
      { id: "keep-2", title: "Second", status: "done", priority: "low", start: 20, end: 30, progress: 100, tags: [], depends: ["keep-1"] },
      { title: "Only a title" },
    ],
  };
  const input = await importText(run, JSON.stringify(plan));

  await step("accept: a confirmed valid import replaces the plan once", () => {
    assert.strictEqual(run.modal.confirms.length, 1);
    assert(/Import 3 task/.test(run.modal.confirms[0].message), run.modal.confirms[0].message);
    assert.strictEqual(app.Store.data.title, "Imported plan");
    assert.strictEqual(app.Store.data.tasks.length, 3);
    assert.strictEqual(app.Store.data.tasks[0].id, "keep-1");
    assert.strictEqual(app.Store.data.tasks[0].title, "First");
    assert.strictEqual(app.Store.data.tasks[2].id.indexOf("t_"), 0, "a missing id is generated");
    assert.strictEqual(app.Store.data.tasks[2].status, "todo");
    assert.strictEqual(app.Store.data.tasks[2].progress, 0);
    assert(Array.isArray(app.Store.data.tasks[2].tags) && app.Store.data.tasks[2].tags.length === 0);
    assert.strictEqual(input.value, "");
    assert(/imported with 3 task/.test(run.modal.alerts[run.modal.alerts.length - 1]),
      run.modal.alerts[run.modal.alerts.length - 1]);
  });

  await step("accept: the imported plan is cached and its tasks are synced once", async () => {
    await flush(8);
    const cached = JSON.parse(run.storage.getItem(run.key));
    assert.strictEqual(cached.tasks.length, 3);
    const creates = run.calls.filter((call) => call.url === "/api/plan/task");
    assert.strictEqual(creates.length, 3, "one create per imported task");
    assert.strictEqual(run.calls.filter((call) => call.url === "/api/plan").length, 1, "one server plan");
    assert(run.storage.writes > 0, "the accepted plan is persisted locally");
  });

  await step("accept: the next invalid file still leaves the accepted plan alone", async () => {
    const before = snapshot(run);
    await importText(run, '{"title":"Broken","tasks":{}}');
    unchanged(run, before, "rejection after commit");
    assert.strictEqual(app.Store.data.tasks.length, 3);
  });
}

/* ── catalogs ─────────────────────────────────────────────────────────── */

async function catalogs() {
  const REQUIRED = [
    "plan-import-error-read", "plan-import-error-json", "plan-import-error-tasks",
    "plan-import-error-task", "plan-import-reason-shape", "plan-import-reason-title",
    "plan-import-reason-id", "plan-import-reason-dates", "plan-import-reason-range",
    "plan-import-reason-progress", "plan-import-reason-status", "plan-import-reason-priority",
    "plan-import-reason-lists", "plan-import-confirm", "plan-import-confirm-title",
    "plan-import-cancelled",
  ];
  const placeholders = (text) => (String(text).match(/\{[^{}]+?\}/g) || []).sort().join("|");

  await step("catalogs: all ten locales define the import copy with the same placeholders", () => {
    LOCALES.forEach((name) => {
      const table = CATALOGS[name];
      REQUIRED.forEach((key) => {
        assert(Object.prototype.hasOwnProperty.call(table, key), name + " is missing " + key);
        assert.strictEqual(placeholders(table[key]), placeholders(CATALOGS.en[key]),
          name + " placeholders differ for " + key);
      });
    });
  });

  await step("catalogs: pt-BR long labels fit the confirmation copy", () => {
    const confirm = withParams(CATALOGS["pt-BR"]["plan-import-confirm"], { count: 12, current: 34 });
    assert(/Importar 12 tarefa/.test(confirm), confirm);
    assert(confirm.indexOf("Cancelar mantém o plano atual") > 0, confirm);
    assert(confirm.length > 80, "long pt-BR copy is present");
  });
}

/* ── runner ───────────────────────────────────────────────────────────── */

(async function run() {
  for (const scenario of [
    ["validation units", validationUnits],
    ["rejections keep the plan", rejectionsKeepPlan],
    ["accepted import", acceptedImport],
    ["catalogs", catalogs],
  ]) {
    try {
      await scenario[1]();
    } catch (error) {
      record(scenario[0] + " scenario setup", false, error && (error.stack || error.message || String(error)));
    }
  }
  console.log("\n" + passed + " passed, " + failed + " failed");
  if (failures.length) {
    console.error("\nFailures:\n- " + failures.join("\n- "));
    process.exitCode = 1;
  }
})();
