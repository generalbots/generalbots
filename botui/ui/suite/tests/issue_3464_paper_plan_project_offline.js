#!/usr/bin/env node
"use strict";

/*
 * #3464 — Paper, Plan and Project are source-only: no offline regression drove
 * the shipped modules. This test loads the real files against the narrow
 * mini_dom and proves the primary interaction plus a failure/recovery path.
 *
 * Sources under test:
 *   botui/ui/suite/paper/modules/01_paper_core.js + 02_paper_toolbar.js
 *   botui/ui/suite/plan/modules/01_state_helpers.js + 02_render.js +
 *     03_editor_actions.js + 04_boot.js + 05_selection_move.js
 *   botui/ui/suite/project/project-gantt.js + project-state_a.js +
 *     project-state_b.js + project-import.js + project-status-panel.js
 *
 * Run: node botui/ui/suite/tests/issue_3464_paper_plan_project_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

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
  return {
    getItem(key) { return map.has(String(key)) ? map.get(String(key)) : null; },
    setItem(key, value) { map.set(String(key), String(value)); },
    removeItem(key) { map.delete(String(key)); },
    clear() { map.clear(); },
    get length() { return map.size; },
    _map: map,
  };
}

function makeSandbox(doc, options) {
  const sandbox = {
    console,
    JSON,
    Date,
    Math,
    Object,
    Array,
    String,
    Number,
    Boolean,
    Error,
    RegExp,
    Promise,
    parseInt,
    parseFloat,
    isNaN,
    encodeURIComponent,
    setTimeout,
    clearTimeout,
    setInterval: () => 0,
    clearInterval: () => {},
    document: doc,
    localStorage: options.localStorage || memoryStorage(),
    sessionStorage: options.sessionStorage || memoryStorage(),
    fetch: options.fetch,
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
  Object.assign(sandbox, options.extra || {});
  vm.createContext(sandbox);
  return sandbox;
}

function load(sandbox, files) {
  for (const file of files) {
    vm.runInContext(read(file), sandbox, { filename: path.basename(file) });
  }
}

function innerText(node) {
  Object.defineProperty(node, "innerText", {
    configurable: true,
    get() { return this.textContent; },
    set(value) { this.textContent = value; },
  });
  return node;
}

function append(doc, tag, attrs, parent) {
  const node = doc.createElement(tag);
  for (const key of Object.keys(attrs || {})) node.setAttribute(key, attrs[key]);
  (parent || doc.body).appendChild(node);
  return node;
}

/* ── Paper: create/open, edit, failed save keeps the draft ─────────────── */

function buildPaperDoc(noteId) {
  const doc = createDocument();
  const appRoot = append(doc, "div", { id: "paper-app" });
  if (noteId) appRoot.setAttribute("data-note-id", noteId);
  const editor = innerText(append(doc, "div", {
    id: "editor-content", class: "editor-content", contenteditable: "true",
  }, appRoot));
  const title = innerText(append(doc, "div", { id: "paper-title", class: "paper-title" }, appRoot));
  const slashMenu = append(doc, "div", { id: "slash-menu", class: "slash-menu hidden" }, appRoot);
  const aiPanel = append(doc, "div", { id: "ai-panel", class: "ai-panel hidden" }, appRoot);
  append(doc, "aside", { id: "paper-sidebar", class: "paper-sidebar" }, appRoot);
  const status = append(doc, "span", {
    id: "save-status", class: "status-item save-status", "data-state": "saved",
  }, appRoot);
  append(doc, "span", { id: "word-count" }, appRoot);
  append(doc, "span", { id: "char-count" }, appRoot);
  append(doc, "select", { id: "heading-select" }, appRoot);
  append(doc, "button", { id: "toggle-sidebar" }, appRoot);
  append(doc, "button", { id: "ai-assist-btn" }, appRoot);
  append(doc, "button", { id: "close-ai-panel" }, appRoot);
  append(doc, "button", { id: "export-btn" }, appRoot);
  append(doc, "input", { id: "selected-text-input" }, appRoot);
  append(doc, "div", { id: "export-modal", class: "modal hidden" }, appRoot);
  const range = {
    startContainer: editor,
    startOffset: 0,
    getBoundingClientRect: () => ({ top: 0, bottom: 0, left: 0, right: 0 }),
    cloneRange() { return this; },
    toString() { return editor.textContent; },
  };
  return { doc, appRoot, editor, title, status, range, slashMenu, aiPanel };
}

function paperSandbox(ctx, fetchImpl) {
  const sandbox = makeSandbox(ctx.doc, { fetch: fetchImpl });
  sandbox.getSelection = () => ({
    rangeCount: 1,
    getRangeAt: () => ctx.range,
    toString: () => ctx.editor.textContent,
    removeAllRanges() {},
    addRange() {},
  });
  load(sandbox, [
    "botui/ui/suite/paper/modules/01_paper_core.js",
    "botui/ui/suite/paper/modules/02_paper_toolbar.js",
  ]);
  return sandbox;
}

async function paperCreateEditFailure() {
  const ctx = buildPaperDoc("");
  const store = memoryStorage();
  const requests = [];
  let offline = true;
  const sandbox = makeSandbox(ctx.doc, {
    localStorage: store,
    fetch(url, options) {
      requests.push({ url, options });
      return offline
        ? Promise.reject(new Error("offline"))
        : Promise.resolve({ ok: true, status: 200 });
    },
  });
  sandbox.getSelection = () => ({
    rangeCount: 1,
    getRangeAt: () => ctx.range,
    toString: () => ctx.editor.textContent,
    removeAllRanges() {},
    addRange() {},
  });
  load(sandbox, [
    "botui/ui/suite/paper/modules/01_paper_core.js",
    "botui/ui/suite/paper/modules/02_paper_toolbar.js",
  ]);
  const app = sandbox.__gbPaper;

  await step("paper: shipped editor boots", () => {
    assert.strictEqual(typeof app.saveDocument, "function");
    assert.strictEqual(typeof app.persistLocalDraft, "function");
  });

  ctx.editor.innerHTML = "<p>Draft edit</p>";
  ctx.title.innerText = "Issue 3464 note";
  ctx.range.startOffset = ctx.editor.textContent.length;
  ctx.editor.dispatchEvent({ type: "input", bubbles: true });

  await step("paper: edit updates the live word/char counts", () => {
    assert.strictEqual(ctx.doc.getElementById("word-count").textContent, "2 words");
    assert.strictEqual(ctx.doc.getElementById("char-count").textContent, "10 characters");
  });

  app.saveDocument();
  await flush();
  await flush();

  const noteId = ctx.appRoot.getAttribute("data-note-id");
  await step("paper: a new note gets a stable client note id", () => {
    assert(noteId && noteId.indexOf("note-") === 0, "generated id: " + noteId);
    assert.strictEqual(ctx.appRoot.getAttribute("data-note-id"), noteId);
    assert.strictEqual(requests.length, 1);
    assert.strictEqual(requests[0].url, "/api/ui/paper/save");
  });

  await step("paper: failed save is reported, never announced as saved", () => {
    assert.strictEqual(ctx.status.getAttribute("data-state"), "error");
    assert(/Saved locally|Not saved/.test(ctx.status.textContent), ctx.status.textContent);
    assert.strictEqual(typeof ctx.status.onclick, "function");
  });

  await step("paper: failed save keeps the draft in the editor and locally", () => {
    assert.strictEqual(ctx.editor.textContent, "Draft edit");
    const raw = store.getItem("gb-paper-local:" + noteId);
    assert(raw, "local draft was written");
    const draft = JSON.parse(raw);
    assert.strictEqual(draft.content, ctx.editor.innerHTML);
    assert.strictEqual(draft.title, "Issue 3464 note");
    const body = JSON.parse(requests[0].options.body);
    assert.strictEqual(body.id, noteId);
    assert.strictEqual(body.content, ctx.editor.innerHTML);
  });

  offline = false;
  ctx.status.onclick();
  await flush();
  await flush();

  await step("paper: retry saves the same draft and clears the local copy", () => {
    assert.strictEqual(requests.length, 2);
    assert.strictEqual(ctx.status.getAttribute("data-state"), "saved");
    assert.strictEqual(ctx.status.textContent, "Saved");
    assert.strictEqual(store.getItem("gb-paper-local:" + noteId), null);
    const body = JSON.parse(requests[1].options.body);
    assert.strictEqual(body.content, "<p>Draft edit</p>");
  });
}

async function paperOpenDraft() {
  const noteId = "note-3464-open";
  const ctx = buildPaperDoc(noteId);
  const store = memoryStorage();
  store.setItem("gb-paper-local:" + noteId, JSON.stringify({
    content: "<p>Recovered body</p>",
    title: "Recovered title",
    at: Date.now(),
  }));
  const sandbox = makeSandbox(ctx.doc, {
    localStorage: store,
    fetch: () => Promise.resolve({ ok: true, status: 200 }),
  });
  sandbox.getSelection = () => ({
    rangeCount: 1,
    getRangeAt: () => ctx.range,
    toString: () => ctx.editor.textContent,
    removeAllRanges() {},
    addRange() {},
  });
  load(sandbox, [
    "botui/ui/suite/paper/modules/01_paper_core.js",
    "botui/ui/suite/paper/modules/02_paper_toolbar.js",
  ]);

  await step("paper: opening a note restores its local draft", () => {
    assert.strictEqual(ctx.editor.textContent, "Recovered body");
    assert.strictEqual(ctx.title.textContent, "Recovered title");
    assert.strictEqual(ctx.status.getAttribute("data-state"), "error");
    assert.strictEqual(ctx.status.textContent, "Local draft restored — not yet saved");
    assert.strictEqual(ctx.doc.getElementById("word-count").textContent, "2 words");
  });
}

async function paperNewDraftSurvivesReload() {
  const store = memoryStorage();
  const first = buildPaperDoc("");
  const firstSandbox = makeSandbox(first.doc, {
    localStorage: store,
    fetch() { return Promise.reject(new Error("offline")); },
  });
  firstSandbox.getSelection = () => ({
    rangeCount: 1,
    getRangeAt: () => first.range,
    toString: () => first.editor.textContent,
    removeAllRanges() {},
    addRange() {},
  });
  load(firstSandbox, [
    "botui/ui/suite/paper/modules/01_paper_core.js",
    "botui/ui/suite/paper/modules/02_paper_toolbar.js",
  ]);
  first.title.innerText = "Offline recovery note";
  first.editor.innerHTML = "<p>Alpha</p>";
  firstSandbox.__gbPaper.saveDocument();
  await flush();
  await flush();
  const id = first.appRoot.getAttribute("data-note-id");
  assert(store.getItem("gb-paper-local:" + id), "the failed first save is indexed locally");

  const second = buildPaperDoc("");
  const secondSandbox = makeSandbox(second.doc, {
    localStorage: store,
    fetch() { return Promise.reject(new Error("offline")); },
  });
  secondSandbox.getSelection = () => ({
    rangeCount: 1,
    getRangeAt: () => second.range,
    toString: () => second.editor.textContent,
    removeAllRanges() {},
    addRange() {},
  });
  load(secondSandbox, [
    "botui/ui/suite/paper/modules/01_paper_core.js",
    "botui/ui/suite/paper/modules/02_paper_toolbar.js",
  ]);
  await step("paper: a new failed draft is restored after reload", () => {
    assert.strictEqual(second.appRoot.getAttribute("data-note-id"), id);
    assert.strictEqual(second.editor.textContent, "Alpha");
    assert.strictEqual(second.title.innerText, "Offline recovery note");
    assert.strictEqual(second.status.getAttribute("data-state"), "error");
  });
}

/* ── Plan: load, toggle an item, failed update + retry ─────────────────── */

function buildPlanDoc() {
  const doc = createDocument();
  const content = append(doc, "div", { id: "plan-content" });
  append(doc, "span", { id: "saveStatus" });
  append(doc, "div", { id: "plan-modal-container" });
  return { doc, content };
}

async function planLoadToggleFailure() {
  const ctx = buildPlanDoc();
  const store = memoryStorage();
  const taskId = "t-3464";
  const plan = {
    id: "11111111-1111-1111-1111-111111111111",
    title: "Release plan",
    tasks: [{
      id: taskId, title: "Ship the release", status: "review", priority: "high",
      start: Date.now(), end: Date.now() + 3 * 86400000, progress: 80,
      assignee: "Ana", tags: ["release"], depends: [],
    }],
    members: [], createdAt: Date.now(),
  };
  store.setItem("gb-plan-data:default:anonymous", JSON.stringify(plan));
  let phase = "fail";
  const calls = [];
  const sandbox = makeSandbox(ctx.doc, {
    localStorage: store,
    fetch(url, options) {
      calls.push({ url: String(url), options });
      if (String(url).indexOf("/api/plan/task/update") >= 0) {
        return Promise.resolve(phase === "fail"
          ? { ok: false, status: 500 }
          : { ok: true, status: 200 });
      }
      return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve({ ok: true }) });
    },
  });
  sandbox.gbFormatDate = () => "date";
  load(sandbox, [
    "botui/ui/suite/plan/modules/01_state_helpers.js",
    "botui/ui/suite/plan/modules/02_render.js",
    "botui/ui/suite/plan/modules/03_editor_actions.js",
    "botui/ui/suite/plan/modules/04_boot.js",
    "botui/ui/suite/plan/modules/05_selection_move.js",
  ]);
  sandbox.dispatchEvent({ type: "DOMContentLoaded", target: sandbox });
  await flush();

  await step("plan: shipped boot loads the stored plan", () => {
    assert(sandbox.PlanStore, "PlanStore is exposed");
    assert.strictEqual(sandbox.PlanStore.data.title, "Release plan");
    assert.strictEqual(sandbox.PlanStore.data.tasks.length, 1);
    assert.strictEqual(sandbox.PlanStore.data.tasks[0].id, taskId);
  });

  await step("plan: kanban renders the loaded item", () => {
    const card = ctx.doc.querySelector('#plan-content .plan-card[data-id="' + taskId + '"]');
    assert(card, "task card is rendered");
    assert(card.textContent.indexOf("Ship the release") >= 0);
  });

  const card = ctx.doc.querySelector('#plan-content .plan-card[data-id="' + taskId + '"]');
  card.click();
  ctx.doc.dispatchEvent({
    type: "keydown", key: "ArrowDown", altKey: true, target: card,
    preventDefault() {}, stopPropagation() {},
  });

  await step("plan: keyboard toggle previews the status change without saving", () => {
    assert.strictEqual(sandbox.__gbPlan.selectedTask(), taskId);
    const bar = ctx.doc.getElementById("plan-move-preview-bar");
    assert(bar, "preview bar is shown");
    assert(bar.textContent.indexOf("not saved yet") >= 0, bar.textContent);
    assert.strictEqual(sandbox.PlanStore.data.tasks[0].status, "review");
  });

  let bar = ctx.doc.getElementById("plan-move-preview-bar");
  bar.querySelector("[data-plan-apply]").click();
  await flush();
  await flush();
  await flush();

  await step("plan: rejected update restores the previous placement", () => {
    assert.strictEqual(calls.length, 1);
    assert.strictEqual(calls[0].url, "/api/plan/task/update");
    assert.strictEqual(JSON.parse(calls[0].options.body).status, "done");
    assert.strictEqual(sandbox.PlanStore.data.tasks[0].status, "review");
    assert.strictEqual(ctx.doc.getElementById("saveStatus").getAttribute("data-state"), "error");
    bar = ctx.doc.getElementById("plan-move-preview-bar");
    assert(bar, "preview stays open for retry");
    assert(bar.textContent.indexOf("rejected") >= 0, bar.textContent);
  });

  phase = "ok";
  bar = ctx.doc.getElementById("plan-move-preview-bar");
  bar.querySelector("[data-plan-apply]").click();
  await flush();
  await flush();
  await flush();

  await step("plan: retrying the same move saves and clears the error", () => {
    assert.strictEqual(calls.length, 2);
    assert.strictEqual(sandbox.PlanStore.data.tasks[0].status, "done");
    assert.strictEqual(ctx.doc.getElementById("saveStatus").textContent, "All saved");
    assert.strictEqual(ctx.doc.getElementById("saveStatus").getAttribute("data-state"), null);
    assert.strictEqual(ctx.doc.getElementById("plan-move-preview-bar"), null);
  });
}

/* ── Project: load list, open one, failed service + retry ──────────────── */

function buildProjectDoc() {
  const doc = createDocument();
  const app = append(doc, "div", { class: "project-app" });
  const main = append(doc, "main", { class: "project-main" }, app);
  append(doc, "div", { class: "project-views" }, main);
  append(doc, "nav", { id: "project-list" }, app);
  append(doc, "h1", { id: "project-name" }, app);
  const status = append(doc, "div", { id: "project-status" }, app);
  append(doc, "span", { class: "status-dot" }, status);
  append(doc, "span", {}, status);
  const select = append(doc, "select", { id: "project-status-select" }, app);
  for (const value of ["planning", "active", "on_hold", "completed", "cancelled"]) {
    append(doc, "option", { value }, select);
  }
  const progress = append(doc, "div", { id: "project-progress" }, app);
  append(doc, "span", { class: "progress-value" }, progress);
  append(doc, "button", { id: "add-task-btn" }, app);
  append(doc, "button", { id: "project-export-btn" }, app);
  append(doc, "div", { id: "gantt-table-body" }, app);
  append(doc, "div", { id: "gantt-timeline-header" }, app);
  append(doc, "div", { id: "gantt-chart-body" }, app);
  append(doc, "div", { id: "list-container" }, app);
  append(doc, "div", { id: "board-tasks-not-started" }, app);
  append(doc, "div", { id: "board-tasks-in-progress" }, app);
  append(doc, "div", { id: "board-tasks-completed" }, app);
  append(doc, "div", { id: "timeline-container" }, app);
  append(doc, "div", { id: "resource-container" }, app);
  return { doc, app };
}

async function projectLoadOpenFailureRetry() {
  const ctx = buildProjectDoc();
  const alerts = [];
  const calls = [];
  let project = { id: "p-3464", name: "Alpha", status: "active" };
  const projects = [{ id: "p-3464", name: "Alpha", status: "active" }];
  const tasks = [{
    id: "pt-1", name: "Design", status: "In Progress",
    start_date: "2026-12-01", end_date: "2026-12-10",
    percent_complete: 50, assigned_to: ["r-1"], dependencies: [],
  }];
  const resources = [{ id: "r-1", name: "Ana", resource_type: "work", max_units: 100, standard_rate: 10 }];
  let statusFail = true;
  let statusPosts = 0;
  let projectFail = false;

  const sandbox = makeSandbox(ctx.doc, {
    extra: { GBModal: { alert(message) { alerts.push(String(message)); } } },
    fetch(url, options) {
      const target = String(url);
      const method = (options && options.method) || "GET";
      calls.push({ url: target, method, options });
      if (target === "/api/projects" && method === "GET") {
        return Promise.resolve({ ok: !projectFail, status: projectFail ? 500 : 200, json: () => Promise.resolve(projects) });
      }
      if (target === "/api/projects/p-3464" && method === "GET") {
        return Promise.resolve({ ok: !projectFail, status: projectFail ? 500 : 200, json: () => Promise.resolve(project) });
      }
      if (target === "/api/projects/p-3464/tasks") {
        return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(tasks) });
      }
      if (target === "/api/projects/p-3464/resources") {
        return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(resources) });
      }
      if (target === "/api/projects/p-3464/status" && method === "POST") {
        statusPosts += 1;
        if (statusFail) return Promise.resolve({ ok: false, status: 500 });
        project = Object.assign({}, project, { status: JSON.parse(options.body).status });
        return Promise.resolve({ ok: true, status: 200 });
      }
      return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve({}) });
    },
  });
  sandbox.gbFormatDate = () => "date";
  load(sandbox, [
    "botui/ui/suite/project/project-gantt.js",
    "botui/ui/suite/project/project-state_a.js",
    "botui/ui/suite/project/project-state_b.js",
    "botui/ui/suite/project/project-import.js",
    "botui/ui/suite/project/project-status-panel.js",
  ]);
  await flush();
  await flush();

  await step("project: shipped boot loads the project list", () => {
    const items = ctx.doc.querySelectorAll("#project-list .project-list-item");
    assert.strictEqual(items.length, 1);
    assert(items[0].textContent.indexOf("Alpha") >= 0, items[0].textContent);
  });

  sandbox.selectProject("p-3464");
  await flush();
  await flush();

  await step("project: opening a project loads its header, tasks and resources", () => {
    assert.strictEqual(sandbox.currentProjectId, "p-3464");
    assert(sandbox.currentProjectData && sandbox.currentProjectData.name === "Alpha");
    assert.strictEqual(ctx.doc.getElementById("project-name").textContent, "Alpha");
    assert(ctx.doc.getElementById("gantt-table-body").textContent.indexOf("Design") >= 0);
    assert(ctx.doc.getElementById("list-container").textContent.indexOf("Design") >= 0);
    assert(ctx.doc.getElementById("resource-container").textContent.indexOf("Ana") >= 0);
    assert.strictEqual(ctx.doc.getElementById("add-task-btn").disabled, false);
  });

  await step("project: status panel renders for the loaded project", () => {
    const panel = ctx.doc.getElementById("project-status-panel");
    assert(panel, "status panel is mounted");
    assert(panel.textContent.indexOf("Project status") >= 0, panel.textContent);
  });

  const panel = () => sandbox.ProjectStatusPanel;
  const preview = () => ctx.doc.querySelector(".project-complete-preview");

  assert.strictEqual(panel().requestStatus("completed"), true);
  preview().querySelector("[data-complete-apply]").click();
  await flush();
  await flush();

  await step("project: rejected status service keeps the project unchanged", () => {
    assert.strictEqual(statusPosts, 1);
    assert.strictEqual(project.status, "active");
    assert(sandbox.currentProjectData && sandbox.currentProjectData.status === "active");
    const feedback = ctx.doc.querySelector("#project-status-panel .project-status-feedback");
    assert(feedback && feedback.textContent.indexOf("rejected") >= 0, feedback && feedback.textContent);
    assert.strictEqual(ctx.doc.getElementById("project-status-select").value, "active");
  });

  statusFail = false;
  assert.strictEqual(panel().requestStatus("completed"), true);
  preview().querySelector("[data-complete-apply]").click();
  await flush();
  await flush();
  await flush();

  await step("project: retrying the status service saves and reloads the project", () => {
    assert.strictEqual(statusPosts, 2);
    assert.strictEqual(project.status, "completed");
    assert(sandbox.currentProjectData && sandbox.currentProjectData.status === "completed");
  });

  projectFail = true;
  sandbox.selectProject("p-3464");
  await flush();
  await flush();

  await step("project: failed project load is reported", () => {
    assert(alerts.some((message) => message.indexOf("Could not load the selected project") >= 0), alerts.join(" | "));
    assert.strictEqual(ctx.doc.getElementById("project-name").textContent, "");
  });

  projectFail = false;
  sandbox.selectProject("p-3464");
  await flush();
  await flush();

  await step("project: reselecting the project retries and recovers", () => {
    assert(sandbox.currentProjectData && sandbox.currentProjectData.name === "Alpha");
    assert.strictEqual(ctx.doc.getElementById("project-name").textContent, "Alpha");
  });
}

/* ── runner ────────────────────────────────────────────────────────────── */

(async function run() {
  for (const scenario of [
    ["paper create/edit/failure", paperCreateEditFailure],
    ["paper open draft", paperOpenDraft],
    ["paper new draft recovery", paperNewDraftSurvivesReload],
    ["plan load/toggle/failure", planLoadToggleFailure],
    ["project load/open/failure", projectLoadOpenFailureRetry],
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
