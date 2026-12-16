#!/usr/bin/env node
"use strict";

/*
 * #3771 — the task progress slider kept an unsaved value when a task update
 * failed. This test drives the shipped project detail panel and updater:
 *   1. a rejected write restores the confirmed percentage and offers Retry;
 *   2. Retry after the service recovers persists the requested percentage;
 *   3. a rejected network write after a success restores the new confirmed
 *      percentage rather than the originally loaded one.
 *
 * Sources under test:
 *   botui/ui/suite/project/project-state_a.js (task detail markup)
 *   botui/ui/suite/project/project-import.js  (updateTaskProgress)
 *
 * Run: node botui/ui/suite/tests/issue_3771_project_progress_offline.js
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
    fetch: options.fetch,
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  Object.assign(sandbox, options.extra || {});
  vm.createContext(sandbox);
  return sandbox;
}

function load(sandbox, files) {
  for (const file of files) {
    vm.runInContext(read(file), sandbox, { filename: path.basename(file) });
  }
}

function append(doc, tag, attrs, parent) {
  const node = doc.createElement(tag);
  for (const key of Object.keys(attrs || {})) node.setAttribute(key, attrs[key]);
  (parent || doc.body).appendChild(node);
  return node;
}

/* ── DOM the shipped project modules touch ─────────────────────────────── */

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
  append(doc, "div", { id: "details-panel" }, app);
  append(doc, "div", { id: "task-details" }, app);
  return { doc, app };
}

async function progressFailRevertAndSuccess() {
  const ctx = buildProjectDoc();
  const alerts = [];
  const puts = [];
  const tasksGets = [];
  const serverTasks = [{
    id: "pt-1", name: "Design", status: "In Progress",
    start_date: "2026-12-01", end_date: "2026-12-10",
    percent_complete: 20, assigned_to: [], dependencies: [],
  }];
  let progressMode = "ok";

  const sandbox = makeSandbox(ctx.doc, {
    extra: { GBModal: { alert(message) { alerts.push(String(message)); } } },
    fetch(url, options) {
      const target = String(url);
      const method = (options && options.method) || "GET";
      if (target === "/api/projects" && method === "GET") {
        return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve([{ id: "p-3771", name: "Alpha" }]) });
      }
      if (target === "/api/projects/p-3771" && method === "GET") {
        return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve({ id: "p-3771", name: "Alpha", status: "active" }) });
      }
      if (target === "/api/projects/p-3771/tasks" && method === "GET") {
        tasksGets.push(tasksGets.length + 1);
        // A fresh payload proves the UI reflects the durable server value.
        return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(JSON.parse(JSON.stringify(serverTasks))) });
      }
      if (target === "/api/projects/p-3771/resources" && method === "GET") {
        return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve([]) });
      }
      if (target === "/api/tasks/pt-1/progress" && method === "PUT") {
        const body = JSON.parse(options.body);
        puts.push(body);
        if (progressMode === "http503") {
          return Promise.resolve({ ok: false, status: 503, json: () => Promise.resolve({}) });
        }
        if (progressMode === "offline") {
          return Promise.reject(new Error("network interruption"));
        }
        serverTasks[0].percent_complete = body.percent_complete;
        return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve({}) });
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
  ]);
  await flush();
  await flush();

  sandbox.selectProject("p-3771");
  await flush();
  await flush();
  sandbox.showTaskDetail("pt-1");

  const feedback = () => ctx.doc.getElementById("td-progress-feedback");
  const slider = () => ctx.doc.getElementById("td-progress-input");
  const label = () => ctx.doc.getElementById("td-progress-label");
  const value = () => ctx.doc.getElementById("td-progress-val");

  await step("project task: opening the detail shows the confirmed 20%", () => {
    assert(sandbox.currentProjectData, "project loaded");
    assert(slider(), "progress slider is rendered");
    assert.strictEqual(slider().value, "20");
    assert.strictEqual(slider().disabled, false);
    assert.strictEqual(slider().getAttribute("data-task-id"), "pt-1");
    assert.strictEqual(label().textContent, "20%");
    assert.strictEqual(value().textContent, "20%");
  });

  progressMode = "http503";
  slider().value = "70";
  await sandbox.updateTaskProgress("pt-1", "70");
  await flush();

  await step("project task: a 503 restores the confirmed 20% and offers Retry", () => {
    assert.strictEqual(puts.length, 1);
    assert.strictEqual(puts[0].percent_complete, 70);
    assert.strictEqual(slider().value, "20");
    assert.strictEqual(label().textContent, "20%");
    assert.strictEqual(value().textContent, "20%");
    assert.strictEqual(feedback().getAttribute("data-tone"), "error");
    assert(feedback().textContent.indexOf("Could not save progress") >= 0, feedback().textContent);
    assert(feedback().textContent.indexOf("20%") >= 0, feedback().textContent);
    assert(feedback().querySelector("button"), "Retry is offered");
    assert.strictEqual(feedback().querySelector("button").textContent, "Retry");
    assert.strictEqual(slider().disabled, false, "slider stays editable");
    // Nothing was written: neither the server nor the confirmed local state moved.
    assert.strictEqual(serverTasks[0].percent_complete, 20);
    assert.strictEqual(sandbox.currentTasks[0].percent_complete, 20);
    assert.strictEqual(alerts.length, 0, alerts.join(" | "));
  });

  progressMode = "ok";
  feedback().querySelector("button").click();
  for (let i = 0; i < 4; i += 1) await flush();

  await step("project task: Retry persists 70% and reloads the project", () => {
    assert.strictEqual(puts.length, 2);
    assert.strictEqual(puts[1].percent_complete, 70);
    assert.strictEqual(slider().value, "70");
    assert.strictEqual(label().textContent, "70%");
    assert.strictEqual(value().textContent, "70%");
    assert.strictEqual(feedback().getAttribute("data-tone"), "success");
    assert(feedback().textContent.indexOf("Progress saved") >= 0, feedback().textContent);
    assert.strictEqual(feedback().querySelector("button"), null);
    assert.strictEqual(serverTasks[0].percent_complete, 70);
    assert.strictEqual(sandbox.currentTasks[0].percent_complete, 70);
    assert(tasksGets.length >= 2, "success reloads the task list");
  });

  progressMode = "offline";
  slider().value = "80";
  await sandbox.updateTaskProgress("pt-1", "80");
  await flush();

  await step("project task: a network rejection after success restores 70%", () => {
    assert.strictEqual(puts.length, 3);
    assert.strictEqual(puts[2].percent_complete, 80);
    assert.strictEqual(slider().value, "70");
    assert.strictEqual(label().textContent, "70%");
    assert.strictEqual(feedback().getAttribute("data-tone"), "error");
    assert(feedback().textContent.indexOf("network interruption") >= 0, feedback().textContent);
    assert(feedback().querySelector("button"), "Retry is offered again");
    assert.strictEqual(serverTasks[0].percent_complete, 70);
  });
}

/* ── runner ────────────────────────────────────────────────────────────── */

(async function run() {
  try {
    await progressFailRevertAndSuccess();
  } catch (error) {
    record("project progress scenario setup", false, error && (error.stack || error.message || String(error)));
  }
  console.log("\n" + passed + " passed, " + failed + " failed");
  if (failures.length) {
    console.error("\nFailures:\n- " + failures.join("\n- "));
    process.exitCode = 1;
  }
})();
