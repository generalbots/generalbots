#!/usr/bin/env node
"use strict";

/*
 * #3786 — a failed project task read rendered "No tasks in this project" and
 * enabled Add task / Export. This loads the shipped Gantt, state and status
 * modules against the narrow mini_dom and asserts:
 *   1. a successful empty task list is still a valid first-use plan;
 *   2. 503, offline, invalid JSON and a non-array payload all show a retryable
 *      inline error in Gantt, list, board and timeline, disable Add task /
 *      Export and never claim the plan is empty;
 *   3. Retry reloads the same selection and restores every view;
 *   4. a late response for project A never paints over the newly selected B.
 *
 * Run: node botui/ui/suite/tests/issue_3786_project_task_fetch_offline.js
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

function makeSandbox(doc, fetchImpl) {
  const sandbox = {
    // Expected load failures log through the shipped module; keep the run quiet.
    console: { log: () => {}, error: () => {}, warn: () => {}, debug: () => {} },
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
    setTimeout,
    clearTimeout,
    setInterval: () => 0,
    clearInterval: () => {},
    document: doc,
    fetch: fetchImpl,
    gbFormatDate: () => "date",
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  sandbox.localStorage = { getItem: () => null, setItem: () => {}, removeItem: () => {} };
  sandbox.sessionStorage = { getItem: () => null, setItem: () => {}, removeItem: () => {} };
  sandbox.addEventListener = () => {};
  sandbox.removeEventListener = () => {};
  sandbox.dispatchEvent = () => true;
  vm.createContext(sandbox);
  return sandbox;
}

function load(sandbox) {
  [
    "botui/ui/suite/project/project-gantt.js",
    "botui/ui/suite/project/project-state_a.js",
    "botui/ui/suite/project/project-state_b.js",
    "botui/ui/suite/project/project-import.js",
    "botui/ui/suite/project/project-status-panel.js",
  ].forEach((file) => {
    vm.runInContext(read(file), sandbox, { filename: path.basename(file) });
  });
}

function append(doc, tag, attrs, parent) {
  const node = doc.createElement(tag);
  for (const key of Object.keys(attrs || {})) node.setAttribute(key, attrs[key]);
  (parent || doc.body).appendChild(node);
  return node;
}

function buildProjectDoc() {
  const doc = createDocument();
  const app = append(doc, "div", { class: "project-app" });
  const main = append(doc, "main", { class: "project-main" }, app);
  append(doc, "div", { class: "project-views" }, main);
  append(doc, "div", { class: "gantt-table" }, main);
  append(doc, "div", { class: "gantt-chart" }, main);

  const info = append(doc, "div", { class: "project-info" }, app);
  append(doc, "h1", { id: "project-name" }, info);
  const status = append(doc, "div", { id: "project-status" }, info);
  append(doc, "span", { class: "status-dot" }, status);
  append(doc, "span", {}, status);
  const select = append(doc, "select", { id: "project-status-select" }, info);
  ["planning", "active", "on_hold", "completed", "cancelled"].forEach((value) => {
    append(doc, "option", { value }, select);
  });
  const progress = append(doc, "div", { id: "project-progress" }, info);
  append(doc, "span", { class: "progress-value" }, progress);

  const actions = append(doc, "div", { class: "project-actions" }, app);
  append(doc, "button", { id: "projectCommentsBtn", disabled: "" }, actions);
  append(doc, "button", { id: "project-export-btn", disabled: "" }, actions);
  append(doc, "button", { id: "add-task-btn", disabled: "" }, actions);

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

function response(status, body, jsonFails) {
  return {
    ok: status >= 200 && status < 300,
    status,
    json() {
      return jsonFails ? Promise.reject(new Error("invalid json")) : Promise.resolve(body);
    },
  };
}

function tasksFor(projectId) {
  return [
    {
      id: projectId + "-t1", name: projectId + " Design", status: "In Progress",
      start_date: "2026-12-01", end_date: "2026-12-10", percent_complete: 50,
      assigned_to: [], dependencies: [],
    },
    {
      id: projectId + "-t2", name: projectId + " Build", status: "Completed",
      start_date: "2026-12-11", end_date: "2026-12-20", percent_complete: 100,
      assigned_to: [], dependencies: [],
    },
  ];
}

const VIEW_IDS = ["gantt-table-body", "gantt-chart-body", "list-container",
  "timeline-container", "board-tasks-not-started", "board-tasks-in-progress",
  "board-tasks-completed"];

function errorIn(doc, id) {
  const container = doc.getElementById(id);
  return container ? container.querySelector(".task-load-error") : null;
}

function makeFetch(state) {
  return function (url, options) {
    const target = String(url);
    const projectMatch = /^\/api\/projects\/([^/]+)$/.exec(target);
    const tasksMatch = /^\/api\/projects\/([^/]+)\/tasks$/.exec(target);
    const resourcesMatch = /^\/api\/projects\/([^/]+)\/resources$/.exec(target);
    state.calls.push({ url: target, options });

    if (tasksMatch) {
      state.taskCalls += 1;
      if (state.onTasks) return state.onTasks(tasksMatch[1]);
      if (state.taskReject) return Promise.reject(new Error("offline"));
      return Promise.resolve(response(state.taskStatus == null ? 200 : state.taskStatus,
        state.tasks == null ? [] : state.tasks, !!state.taskJsonFails));
    }
    if (resourcesMatch) {
      state.resourceCalls += 1;
      if (state.onResources) return state.onResources(resourcesMatch[1]);
      if (state.resourceFail) return Promise.reject(new Error("offline"));
      return Promise.resolve(response(200, state.resources == null ? [] : state.resources));
    }
    if (projectMatch) {
      state.projectCalls += 1;
      const id = projectMatch[1];
      if (state.onProject) return state.onProject(id);
      return Promise.resolve(response(200, { id, name: "Plan " + id, status: "active" }));
    }
    return Promise.resolve(response(200, {}));
  };
}

function boot(state) {
  const ctx = buildProjectDoc();
  const sandbox = makeSandbox(ctx.doc, makeFetch(state));
  load(sandbox);
  return { ctx, sandbox };
}

async function open(sandbox, projectId) {
  sandbox.selectProject(projectId);
  await flush();
  await flush();
}

async function run() {
  await step("empty 200 response is a valid first-use plan", async () => {
    const state = { calls: [], taskCalls: 0, resourceCalls: 0, projectCalls: 0, tasks: [] };
    const { ctx, sandbox } = boot(state);
    await open(sandbox, "p");

    const table = ctx.doc.getElementById("gantt-table-body");
    assert(table.textContent.indexOf("No tasks in this project") >= 0, table.textContent);
    assert.strictEqual(errorIn(ctx.doc, "gantt-table-body"), null);
    assert.strictEqual(sandbox.projectIsLoaded(), true, "loaded");
    assert.strictEqual(ctx.doc.getElementById("add-task-btn").disabled, false, "Add task enabled");
    assert.strictEqual(ctx.doc.getElementById("project-export-btn").disabled, false, "Export enabled");
    assert.strictEqual(ctx.doc.getElementById("project-name").textContent, "Plan p");
  });

  const failureCases = [
    ["503 task response", { taskStatus: 503 }],
    ["offline task request", { taskReject: true }],
    ["invalid task JSON", { taskJsonFails: true }],
    ["non-array task payload", { tasks: { tasks: [] } }],
  ];

  for (const [label, overrides] of failureCases) {
    await step(label + " shows a retryable error, not an empty plan", async () => {
      const state = Object.assign(
        { calls: [], taskCalls: 0, resourceCalls: 0, projectCalls: 0 },
        overrides
      );
      const { ctx, sandbox } = boot(state);
      await open(sandbox, "p");

      for (const id of VIEW_IDS) {
        const error = errorIn(ctx.doc, id);
        assert(error, "error state in " + id);
        assert(error.textContent.indexOf("Could not load this project") >= 0, id + ": " + error.textContent);
        assert(error.textContent.indexOf("Retry") >= 0, id + " offers Retry");
      }

      const table = ctx.doc.getElementById("gantt-table-body").textContent;
      assert(table.indexOf("No tasks in this project") < 0, "no empty claim in Gantt");
      assert(ctx.doc.getElementById("list-container").textContent.indexOf("No tasks found") < 0, "no empty list");
      assert(ctx.doc.getElementById("timeline-container").textContent.indexOf("No tasks in this project") < 0, "no empty timeline");
      assert(ctx.doc.getElementById("board-tasks-not-started").textContent.indexOf("No tasks") < 0, "no empty board");
      assert.strictEqual(ctx.doc.getElementById("project-name").textContent, "Plan p", "staged header name");
      assert.strictEqual(ctx.doc.getElementById("add-task-btn").disabled, true, "Add task disabled");
      assert.strictEqual(ctx.doc.getElementById("project-export-btn").disabled, true, "Export disabled");
      assert.strictEqual(sandbox.projectIsLoaded(), false, "not loaded");
      assert.strictEqual(sandbox.currentProjectData, null, "project not committed");
      assert.strictEqual(sandbox.currentTasksLoaded, false, "tasks not committed");

      const button = errorIn(ctx.doc, "gantt-table-body").querySelector("button");
      assert(button, "retry button");
      assert(button.getAttribute("onclick").indexOf("retryProjectTasks('p')") >= 0,
        button.getAttribute("onclick"));

      // Resource failures stay separate from the required task read.
      await flush();
      assert.strictEqual(errorIn(ctx.doc, "resource-container"), null,
        "resource view is not a task error");
      assert(ctx.doc.getElementById("resource-container").textContent.indexOf("No resources") >= 0,
        ctx.doc.getElementById("resource-container").textContent);
    });
  }

  await step("Retry reloads the same selection and restores every view", async () => {
    const state = {
      calls: [], taskCalls: 0, resourceCalls: 0, projectCalls: 0,
      taskStatus: 503, tasks: [],
    };
    const { ctx, sandbox } = boot(state);
    await open(sandbox, "p");
    assert(errorIn(ctx.doc, "gantt-table-body"), "failure first");

    state.taskStatus = 200;
    state.tasks = tasksFor("p");
    const retry = sandbox.retryProjectTasks("p");
    assert(retry && typeof retry.then === "function", "retry starts a reload");
    await retry;
    await flush();

    assert.strictEqual(state.taskCalls, 2, "retried the task read once");
    assert.strictEqual(sandbox.projectIsLoaded(), true, "loaded after retry");
    assert.strictEqual(sandbox.currentTasks.length, 2, "both tasks");
    for (const id of VIEW_IDS) {
      assert.strictEqual(errorIn(ctx.doc, id), null, "error cleared in " + id);
    }
    assert(ctx.doc.getElementById("gantt-table-body").textContent.indexOf("p Design") >= 0, "Gantt rows");
    assert(ctx.doc.getElementById("list-container").textContent.indexOf("p Design") >= 0, "List rows");
    assert(ctx.doc.getElementById("timeline-container").textContent.indexOf("p Design") >= 0, "Timeline rows");
    assert(ctx.doc.getElementById("board-tasks-in-progress").textContent.indexOf("p Design") >= 0, "Board rows");
    assert.strictEqual(ctx.doc.getElementById("add-task-btn").disabled, false, "Add task restored");
    assert.strictEqual(ctx.doc.getElementById("project-export-btn").disabled, false, "Export restored");
    assert.strictEqual(ctx.doc.getElementById("project-name").textContent, "Plan p");
    assert.strictEqual(ctx.doc.getElementById("project-progress").querySelector(".progress-value").textContent,
      "50%", "progress reflects both rows");
  });

  await step("a late response for A never paints over the selected B", async () => {
    let releaseA;
    const state = { calls: [], taskCalls: 0, resourceCalls: 0, projectCalls: 0 };
    state.onTasks = function (projectId) {
      if (projectId === "a") {
        return new Promise((resolve) => {
          releaseA = () => resolve(response(200, tasksFor("a")));
        });
      }
      return Promise.resolve(response(200, tasksFor("b")));
    };
    const { ctx, sandbox } = boot(state);

    sandbox.selectProject("a");
    await flush();
    await flush();
    sandbox.selectProject("b");
    await flush();
    await flush();

    assert.strictEqual(sandbox.currentProjectId, "b", "B stays selected");
    assert.strictEqual(sandbox.currentProjectData && sandbox.currentProjectData.id, "b");
    assert(ctx.doc.getElementById("gantt-table-body").textContent.indexOf("b Design") >= 0, "B rows painted");

    releaseA();
    await flush();
    await flush();

    assert.strictEqual(sandbox.currentProjectId, "b", "B still selected");
    assert(ctx.doc.getElementById("gantt-table-body").textContent.indexOf("a Design") < 0, "no A paint");
    assert(ctx.doc.getElementById("gantt-table-body").textContent.indexOf("b Design") >= 0, "B rows kept");
    assert.strictEqual(sandbox.currentTasks.length, 2);
    assert.strictEqual(sandbox.currentTasks[0].id, "b-t1");
  });
}

run().then(() => {
  console.log("\n" + passed + " passed, " + failed + " failed");
  if (failures.length) console.error("\nFailures:\n- " + failures.join("\n- "));
  process.exit(failed ? 1 : 0);
}).catch((error) => {
  console.error(error && (error.stack || error.message || String(error)));
  process.exit(1);
});
