#!/usr/bin/env node
"use strict";

/*
 * #3995 — reopening a deliberately empty plan used to seed seven demo tasks
 * and write them back. This regression loads the shipped Plan modules against
 * the narrow mini_dom and proves:
 *   - a saved empty task array stays empty across two visits and never writes;
 *   - sample work exists only behind an explicit action and never replaces a
 *     populated plan;
 *   - an empty JSON import round-trips;
 *   - unreadable JSON is reported and left untouched (no seed, no overwrite);
 *   - empty, unreadable and loading states are distinguishable.
 *
 * Sources under test:
 *   botui/ui/suite/plan/modules/01_state_helpers.js
 *   botui/ui/suite/plan/modules/02_render.js
 *   botui/ui/suite/plan/modules/03_editor_actions.js
 *   botui/ui/suite/plan/modules/04_boot.js
 *   botui/ui/suite/plan/modules/06_empty_state.js
 *
 * Run: node botui/ui/suite/tests/issue_3995_plan_empty_offline.js
 */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const CACHE_KEY = "gb-plan-data:default:anonymous";
const SERVER_ID = "12345678-1234-1234-1234-123456789012";

const nextTurn = () => new Promise((resolve) => setImmediate(resolve));
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

// Load the same module order the shipped page loads, so a rename in a sibling
// lane cannot silently point this regression at a file that no longer exists.
function planModules() {
  const html = read("botui/ui/suite/plan/plan.html");
  const pattern = /<script src="\/suite\/plan\/modules\/([^"]+)"><\/script>/g;
  const found = [];
  let match;
  while ((match = pattern.exec(html)) !== null) {
    found.push("botui/ui/suite/plan/modules/" + match[1]);
  }
  return found;
}
const FILES = planModules();

let passed = 0;
let failed = 0;
const failures = [];

async function step(label, fn) {
  try {
    await fn();
    passed += 1;
    console.log("PASS " + label);
  } catch (error) {
    failed += 1;
    failures.push(label + " — " + (error && error.message ? error.message : String(error)));
    console.error("FAIL " + label + " — " + (error && error.message ? error.message : String(error)));
  }
}

function planJson(title, tasks, id) {
  return JSON.stringify({
    id: id || "default", title, tasks: tasks || [], members: [], createdAt: 1,
  });
}

function taskJson(id, title) {
  return {
    id, title, status: "todo", priority: "medium", start: 1, end: 2,
    progress: 0, assignee: "", tags: [], depends: [],
  };
}

function memoryStorage() {
  const map = new Map();
  return {
    getItem(key) { return map.has(String(key)) ? map.get(String(key)) : null; },
    setItem(key, value) { map.set(String(key), String(value)); },
    removeItem(key) { map.delete(String(key)); },
    clear() { map.clear(); },
    get length() { return map.size; },
    _map: map,
  };
}

function append(doc, tag, attrs, parent) {
  const node = doc.createElement(tag);
  for (const key of Object.keys(attrs || {})) node.setAttribute(key, attrs[key]);
  (parent || doc.body).appendChild(node);
  return node;
}

function buttonByText(root, text) {
  return Array.from(root.querySelectorAll("button"))
    .find((button) => button.textContent === text) || null;
}

function mountDom() {
  const doc = createDocument();
  const appRoot = append(doc, "div", { id: "plan-app", class: "plan-app" });
  append(doc, "input", { id: "planTitle" }, appRoot);
  append(doc, "span", { id: "saveStatus", role: "status" }, appRoot);
  ["newTaskBtn", "aiAssistBtn", "exportBtn", "importBtn"].forEach((id) => {
    append(doc, "button", { id }, appRoot);
  });
  append(doc, "div", { id: "collaborators" }, appRoot);
  append(doc, "div", {
    id: "plan-empty-state", role: "status", "aria-live": "polite", hidden: "hidden",
  }, appRoot);
  append(doc, "div", { id: "plan-content" }, appRoot);
  append(doc, "div", { id: "plan-modal-container" }, appRoot);
  return { doc, host: doc.getElementById("plan-empty-state"), content: doc.getElementById("plan-content") };
}

function createView(storage, options) {
  const opts = options || {};
  const dom = mountDom();
  const writes = [];
  const calls = [];
  const listeners = Object.create(null);
  const silent = { log() {}, warn() {}, error() {} };
  const local = {
    getItem(key) { return storage.has(String(key)) ? storage.get(String(key)) : null; },
    setItem(key, value) {
      writes.push({ key: String(key), value: String(value) });
      storage.set(String(key), String(value));
    },
    removeItem(key) { storage.delete(String(key)); },
  };
  const sandbox = {
    console: silent,
    JSON, Date, Math, Object, Array, String, Number, Boolean, Error, RegExp, Promise,
    parseInt, parseFloat, isNaN, setTimeout, clearTimeout,
    setInterval: () => 0, clearInterval: () => {},
    document: dom.doc,
    localStorage: local,
    sessionStorage: memoryStorage(),
    addEventListener(type, handler) {
      (listeners[type] || (listeners[type] = [])).push(handler);
    },
    removeEventListener(type, handler) {
      listeners[type] = (listeners[type] || []).filter((item) => item !== handler);
    },
    dispatchEvent(event) {
      (listeners[event.type] || []).slice().forEach((handler) => handler.call(sandbox, event));
      return true;
    },
    gbT(key, fallback) { return fallback || key; },
    gbFormatDate() { return "date"; },
    GBModal: {
      alert() { return Promise.resolve(); },
      confirm(_message, second) {
        // The reset dialog passes a callback; the import dialog expects true.
        if (typeof second === "function") second();
        return true;
      },
    },
    fetch(url, init) {
      const body = init && init.body ? JSON.parse(init.body) : null;
      calls.push({ url: String(url), body });
      if (!opts.online) return Promise.reject(new Error("offline"));
      if (String(url) === "/api/plan") {
        return Promise.resolve({
          ok: true, status: 200,
          json: async () => ({ ok: true, plan: { id: SERVER_ID } }),
        });
      }
      return Promise.resolve({ ok: true, status: 200, json: async () => ({ ok: true }) });
    },
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  for (const file of FILES) {
    vm.runInContext(read(file), sandbox, { filename: path.basename(file) });
  }
  return {
    sandbox, app: sandbox.__gbPlan, doc: dom.doc, host: dom.host, content: dom.content,
    writes, calls,
    boot() { sandbox.dispatchEvent({ type: "DOMContentLoaded", target: sandbox }); },
  };
}

function storedPlan(storage) {
  const raw = storage.get(CACHE_KEY);
  return raw === undefined ? null : JSON.parse(raw);
}

async function run() {
  await step("loading is its own state before the stored plan is read", () => {
    const view = createView(new Map());
    assert.equal(view.app.Store.loadState, "loading");
    assert.match(view.host.textContent, /Loading/);
    assert.equal(view.host.hidden, false);
    assert.equal(view.content.hidden, true);
  });

  await step("first use starts empty, without demo tasks or a write", async () => {
    const storage = new Map();
    const view = createView(storage);
    view.boot();
    await nextTurn();
    assert.equal(view.app.Store.loadState, "ready");
    assert.equal(view.app.Store.firstUse, true);
    assert.equal(view.app.Store.data.tasks.length, 0);
    assert.equal(view.writes.length, 0);
    assert.equal(storage.size, 0);
    assert.match(view.host.textContent, /No tasks yet/);
    assert.match(view.host.textContent, /Add your first task/);
    assert.ok(buttonByText(view.host, "New task"));
    assert.ok(buttonByText(view.host, "Add sample tasks"));
    assert.equal(view.host.getAttribute("role"), "status");
    assert.equal(view.host.getAttribute("aria-live"), "polite");
    assert.equal(view.content.hidden, true);
  });

  await step("a saved empty plan round-trips twice without generated ids or writes", () => {
    const saved = planJson("Alpha", [], SERVER_ID);
    const storage = new Map([[CACHE_KEY, saved]]);
    const first = createView(storage);
    first.boot();
    assert.equal(first.app.Store.loadState, "ready");
    assert.equal(first.app.Store.firstUse, false);
    assert.equal(first.app.Store.data.title, "Alpha");
    assert.equal(first.app.Store.data.tasks.length, 0);
    assert.equal(storage.get(CACHE_KEY), saved);
    assert.equal(first.writes.length, 0);
    assert.equal(first.calls.length, 0);
    assert.match(first.host.textContent, /No tasks yet/);
    assert.equal(first.content.hidden, true);

    const second = createView(storage);
    second.boot();
    assert.equal(second.app.Store.data.tasks.length, 0);
    assert.equal(storage.get(CACHE_KEY), saved);
    assert.equal(second.writes.length, 0);
    assert.equal(second.calls.length, 0);
    assert.deepEqual(JSON.parse(storage.get(CACHE_KEY)).tasks, []);
  });

  await step("a populated plan is preserved and sample work cannot replace it", () => {
    const tasks = [taskJson("t_a", "Keep me"), taskJson("t_b", "And me")];
    const saved = planJson("Existing", tasks, SERVER_ID);
    const storage = new Map([[CACHE_KEY, saved]]);
    const view = createView(storage, { online: true });
    view.boot();
    assert.equal(view.app.Store.data.tasks.length, 2);
    assert.equal(view.app.Store.applySample(), false);
    assert.equal(view.app.Store.seed(), false);
    assert.equal(view.app.Store.data.tasks.length, 2);
    assert.equal(storage.get(CACHE_KEY), saved);
    assert.equal(view.writes.length, 0);
    assert.equal(view.calls.length, 0);
    assert.equal(view.host.hidden, true);
    assert.equal(view.content.hidden, false);
    assert.equal(view.content.querySelectorAll(".plan-card").length, 2);
    assert.equal(buttonByText(view.host, "Add sample tasks"), null);
  });

  await step("the explicit sample action adds seven tasks and persists them", async () => {
    const saved = planJson("Alpha", [], SERVER_ID);
    const storage = new Map([[CACHE_KEY, saved]]);
    const view = createView(storage, { online: true });
    view.boot();
    const sample = buttonByText(view.host, "Add sample tasks");
    assert.ok(sample, "sample action is offered for an empty plan");
    sample.click();
    await nextTurn();
    assert.equal(view.app.Store.data.tasks.length, 7);
    assert.equal(view.app.Store.data.title, "Alpha");
    assert.equal(storedPlan(storage).tasks.length, 7);
    assert.equal(view.writes.length, 1);
    assert.equal(view.calls.filter((call) => call.url === "/api/plan/task").length, 7);
    assert.equal(view.host.hidden, true);
    assert.equal(view.content.hidden, false);
    assert.equal(view.content.querySelectorAll(".plan-card").length, 7);
    const ids = view.app.Store.data.tasks.map((task) => task.id).join(",");
    assert.equal(view.app.Store.applySample(), false);
    assert.equal(view.app.Store.data.tasks.map((task) => task.id).join(","), ids);
  });

  await step("an empty JSON import stays empty when the plan reopens", async () => {
    const storage = new Map();
    const view = createView(storage);
    view.boot();
    await nextTurn();
    const input = view.doc.getElementById("plan-import-input");
    assert.ok(input, "toolbar import input was wired");
    input.files = [{ text: async () => planJson("Empty import", []) }];
    input.dispatchEvent({ type: "change", target: input });
    for (let turn = 0; turn < 6; turn += 1) await nextTurn();
    assert.equal(view.app.Store.data.title, "Empty import");
    assert.equal(view.app.Store.data.tasks.length, 0);
    assert.equal(storedPlan(storage).tasks.length, 0);
    assert.equal(view.writes.length, 1);
    assert.match(view.host.textContent, /No tasks yet/);

    const reopened = createView(storage);
    reopened.boot();
    assert.equal(reopened.app.Store.data.title, "Empty import");
    assert.equal(reopened.app.Store.data.tasks.length, 0);
    assert.equal(reopened.writes.length, 0);
    assert.deepEqual(JSON.parse(storage.get(CACHE_KEY)).tasks, []);
  });

  await step("malformed saved JSON is reported, never seeded or overwritten", () => {
    const damaged = "{ malformed";
    const storage = new Map([[CACHE_KEY, damaged]]);
    const view = createView(storage, { online: true });
    view.boot();
    assert.equal(view.app.Store.loadState, "unreadable");
    assert.match(view.host.textContent, /Couldn't read this plan/);
    assert.equal(view.content.hidden, true);
    assert.equal(view.doc.getElementById("newTaskBtn").disabled, true);
    assert.equal(view.doc.getElementById("importBtn").disabled, true);
    assert.equal(view.doc.getElementById("planTitle").disabled, true);
    assert.equal(view.app.Store.applySample(), false);
    assert.equal(view.app.Store.seed(), false);
    view.app.Store.save();
    assert.equal(storage.get(CACHE_KEY), damaged);
    assert.equal(view.writes.length, 0);
    assert.equal(view.calls.length, 0);
  });

  await step("a saved object whose tasks are not an array is unreadable", () => {
    const damaged = JSON.stringify({ id: "default", title: "Broken", tasks: {} });
    const storage = new Map([[CACHE_KEY, damaged]]);
    const view = createView(storage);
    view.boot();
    assert.equal(view.app.Store.loadState, "unreadable");
    assert.equal(storage.get(CACHE_KEY), damaged);
    assert.equal(view.writes.length, 0);
  });

  await step("retry recovers a repaired plan without writing", () => {
    const damaged = "{ malformed";
    const storage = new Map([[CACHE_KEY, damaged]]);
    const view = createView(storage);
    view.boot();
    buttonByText(view.host, "Try again").click();
    assert.equal(view.app.Store.loadState, "unreadable");
    assert.equal(view.writes.length, 0);

    const repaired = planJson("Alpha", [], SERVER_ID);
    storage.set(CACHE_KEY, repaired);
    buttonByText(view.host, "Try again").click();
    assert.equal(view.app.Store.loadState, "ready");
    assert.equal(view.app.Store.data.title, "Alpha");
    assert.equal(view.app.Store.data.tasks.length, 0);
    assert.equal(storage.get(CACHE_KEY), repaired);
    assert.equal(view.writes.length, 0);
    assert.match(view.host.textContent, /No tasks yet/);
    assert.equal(view.content.hidden, true);
  });

  await step("start a new plan is the only action that replaces unreadable data", () => {
    const damaged = "{ malformed";
    const storage = new Map([[CACHE_KEY, damaged]]);
    const view = createView(storage);
    view.boot();
    buttonByText(view.host, "Start a new plan").click();
    assert.equal(view.app.Store.loadState, "ready");
    assert.equal(view.app.Store.firstUse, true);
    assert.equal(view.app.Store.data.tasks.length, 0);
    assert.equal(view.writes.length, 1);
    assert.notEqual(storage.get(CACHE_KEY), damaged);
    assert.equal(storedPlan(storage).tasks.length, 0);
    assert.match(view.host.textContent, /No tasks yet/);
  });

  await step("all ten locale catalogs define the empty-state copy", () => {
    const keys = [
      "plan-empty-title", "plan-empty-body", "plan-empty-new-task", "plan-empty-sample",
      "plan-empty-unreadable-title", "plan-empty-unreadable-body",
      "plan-empty-retry", "plan-empty-reset", "plan-empty-reset-confirm",
    ];
    for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
      const ftl = read("botlib/locales/" + locale + "/apps.ftl");
      for (const key of keys) {
        assert.match(ftl, new RegExp("^" + key + " = .+", "m"), locale + " is missing " + key);
      }
    }
  });

  await step("the first task action is a real button and focuses the editor", async () => {
    const storage = new Map();
    const view = createView(storage);
    view.boot();
    await nextTurn();
    const action = buttonByText(view.host, "New task");
    assert.ok(action);
    assert.equal(action.getAttribute("type"), "button");
    action.click();
    await nextTurn();
    const titleField = view.doc.getElementById("f-title");
    assert.ok(titleField, "task editor opened");
    assert.equal(view.doc.activeElement, titleField);
  });

  console.log("\n" + passed + " passed, " + failed + " failed");
  if (failed) {
    console.error(failures.join("\n"));
    process.exitCode = 1;
  }
}

run().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
