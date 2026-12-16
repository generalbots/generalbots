#!/usr/bin/env node
"use strict";

/*
 * #3835 — Project status: “Summarize the blockers” handed Chat an app record
 * with no type/id, so GBEntityChat.open rejected it without focusing Chat.
 *
 * This loads the shipped entity-chat and project-status-panel modules against
 * the narrow mini_dom and asserts:
 *   1. a click resolves the milestone and stages a scoped draft in Chat
 *      (project id, milestone id and task revision) without sending it;
 *   2. a project with no milestone shows an explicit inline error and does not
 *      touch Chat;
 *   3. switching to another project (even with an identically named milestone)
 *      invalidates the rendered selection instead of retargeting the draft.
 *
 * Run: node botui/ui/suite/tests/issue_3835_blockers_chat_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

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

function step(label, fn) {
  try {
    fn();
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
  };
}

function buildDocument() {
  const doc = createDocument();
  const main = doc.createElement("main");
  main.className = "project-main";
  doc.body.appendChild(main);
  const views = doc.createElement("div");
  views.className = "project-views";
  main.appendChild(views);

  const chatWindow = doc.createElement("div");
  chatWindow.id = "window-body-chat";
  const input = doc.createElement("input");
  input.id = "messageInput";
  chatWindow.appendChild(input);
  doc.body.appendChild(chatWindow);
  return { doc, input };
}

function makeSandbox(doc) {
  const focusCalls = [];
  const sandbox = {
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
    encodeURIComponent,
    decodeURIComponent,
    setTimeout,
    clearTimeout,
    setInterval: () => 0,
    clearInterval: () => {},
    document: doc,
    localStorage: memoryStorage(),
    sessionStorage: memoryStorage(),
    Event: function Event(type, init) {
      this.type = String(type);
      this.bubbles = !!(init && init.bubbles);
      this.defaultPrevented = false;
      this.preventDefault = function () { this.defaultPrevented = true; };
      this.stopPropagation = function () {};
    },
    CustomEvent: function CustomEvent(type, init) {
      this.type = String(type);
      this.detail = init && init.detail;
      this.defaultPrevented = false;
      this.preventDefault = function () { this.defaultPrevented = true; };
      this.stopPropagation = function () {};
    },
    WindowManager: {
      openWindows: [{ id: "chat" }],
      focus(id) { focusCalls.push(id); return true; },
      toggleMinimize(id) { focusCalls.push("restore:" + id); return true; },
      openDeepLink(id) { focusCalls.push("open:" + id); return true; },
    },
    __focusCalls: focusCalls,
    __fetches: [],
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  sandbox.addEventListener = () => {};
  sandbox.removeEventListener = () => {};
  sandbox.dispatchEvent = () => true;
  sandbox.fetch = (url) => {
    sandbox.__fetches.push(String(url));
    return Promise.reject(new Error("offline test: no network expected"));
  };
  sandbox.projectIsLoaded = () => Boolean(sandbox.currentProjectId &&
    sandbox.currentProjectData && sandbox.currentTasksLoaded &&
    String(sandbox.currentProjectData.id) === String(sandbox.currentProjectId));
  vm.createContext(sandbox);
  return sandbox;
}

function loadModules(sandbox) {
  [
    "botui/ui/suite/js/entity-chat.js",
    "botui/ui/suite/project/project-status-panel.js",
  ].forEach((file) => {
    vm.runInContext(read(file), sandbox, { filename: path.basename(file) });
  });
}

function openProject(sandbox, project, tasks) {
  sandbox.currentProjectId = project.id;
  sandbox.currentProjectData = project;
  sandbox.currentTasks = tasks;
  sandbox.currentTasksLoaded = true;
}

function milestone(id, name, extra) {
  return Object.assign({
    id,
    name,
    is_milestone: true,
    status: "in_progress",
    percent_complete: 25,
    end_date: "2026-12-31",
    dependencies: [],
  }, extra || {});
}

const blockedTasks = [
  milestone("m1", "Launch"),
  {
    id: "t-build",
    name: "Build",
    status: "in_progress",
    percent_complete: 40,
    end_date: "2026-12-20",
    dependencies: [{ predecessor_id: "t-design" }],
  },
  {
    id: "t-design",
    name: "Design",
    status: "in_progress",
    percent_complete: 20,
    end_date: "2026-12-18",
    dependencies: [],
  },
];

/* ── A loaded milestone stages a scoped, unsent Chat draft ─────────────── */

function blockedMilestoneHandoff() {
  const { doc, input } = buildDocument();
  const sandbox = makeSandbox(doc);
  loadModules(sandbox);
  openProject(sandbox, { id: "p1", name: "Beta", status: "active" }, blockedTasks);
  sandbox.ProjectStatusPanel.render();

  const button = doc.querySelector("[data-blockers-chat]");
  step("blocked milestone: the status panel offers the Chat action", () => {
    assert(button, "missing [data-blockers-chat]");
    assert(button.textContent.indexOf("Summarize the blockers") >= 0, button.textContent);
    assert(button.textContent.indexOf("Launch") >= 0, "milestone name missing: " + button.textContent);
  });

  const originalHandoff = sandbox.GBEntityChat.handoff;
  let handoffArgs = null;
  sandbox.GBEntityChat.handoff = function (source, context, question, options) {
    handoffArgs = { source, context, question, options };
    return originalHandoff.call(this, source, context, question, options);
  };

  button.click();

  step("blocked milestone: clicking hands a project/milestone draft to Chat", () => {
    assert(input.value.indexOf("Beta") >= 0, "project name missing: " + input.value);
    assert(input.value.indexOf("Launch") >= 0, "milestone name missing: " + input.value);
    assert(input.value.indexOf("Summarize the blockers") >= 0, "question missing: " + input.value);
    assert.strictEqual(doc.activeElement, input, "Chat composer should take focus");
    assert(sandbox.__focusCalls.indexOf("chat") >= 0, sandbox.__focusCalls.join(","));
  });

  step("blocked milestone: the handoff is read-only (no send, no status write)", () => {
    assert.strictEqual(sandbox.__fetches.length, 0, sandbox.__fetches.join(","));
    assert.strictEqual(sandbox.currentProjectData.status, "active");
    assert.strictEqual(sandbox.currentTasks, blockedTasks, "task snapshot must stay untouched");
    const feedback = doc.querySelector("#project-status-panel .project-status-feedback");
    assert(feedback && feedback.textContent.indexOf("Nothing is sent") >= 0, feedback && feedback.textContent);
  });

  step("blocked milestone: the staged source carries the selected ids", () => {
    assert(handoffArgs, "handoff was not called");
    assert.strictEqual(handoffArgs.source, "project");
    assert(handoffArgs.options && handoffArgs.options.scope, "missing scope");
    assert.strictEqual(handoffArgs.options.scope.projectId, "p1");
    assert.strictEqual(handoffArgs.options.scope.milestoneId, "m1");
    assert(handoffArgs.options.scope.revision.length > 0, "missing task revision");
    assert.strictEqual(handoffArgs.options.checkAccess(), true);
  });
}

/* ── No milestone: explicit error, Chat untouched ─────────────────────── */

function noMilestoneError() {
  const { doc, input } = buildDocument();
  const sandbox = makeSandbox(doc);
  loadModules(sandbox);
  openProject(sandbox, { id: "p1", name: "Beta", status: "active" }, [
    {
      id: "t-only",
      name: "Only task",
      status: "in_progress",
      percent_complete: 10,
      end_date: "2026-12-20",
      dependencies: [],
    },
  ]);
  sandbox.ProjectStatusPanel.render();

  doc.querySelector("[data-blockers-chat]").click();

  step("no milestone: the click explains why Chat cannot start", () => {
    const feedback = doc.querySelector("#project-status-panel .project-status-feedback");
    assert(feedback, "missing inline feedback");
    assert(feedback.textContent.indexOf("Select a milestone") >= 0, feedback.textContent);
    assert.strictEqual(feedback.getAttribute("data-tone"), "error");
    assert.strictEqual(input.value, "", "no draft may be staged without a milestone");
    assert.strictEqual(doc.activeElement, null, "Chat must not take focus");
    assert.strictEqual(sandbox.__fetches.length, 0);
  });
}

/* ── Switching project invalidates the rendered milestone ─────────────── */

function changedProjectSelection() {
  const { doc, input } = buildDocument();
  const sandbox = makeSandbox(doc);
  loadModules(sandbox);
  openProject(sandbox, { id: "p1", name: "Beta", status: "active" }, blockedTasks);
  sandbox.ProjectStatusPanel.render();

  // Same id and display name, different project: the old selection is stale.
  openProject(sandbox, { id: "p2", name: "Beta", status: "active" }, [
    milestone("m1", "Launch"),
    blockedTasks[1],
    blockedTasks[2],
  ]);

  doc.querySelector("[data-blockers-chat]").click();

  step("changed project: a stale milestone is rejected explicitly", () => {
    const feedback = doc.querySelector("#project-status-panel .project-status-feedback");
    assert(feedback, "missing inline feedback");
    assert(feedback.textContent.indexOf("Select the milestone again") >= 0, feedback.textContent);
    assert.strictEqual(input.value, "", "stale selection must not seed a draft");
    assert.strictEqual(sandbox.__fetches.length, 0);
  });
}

/* ── Runner ───────────────────────────────────────────────────────────── */

blockedMilestoneHandoff();
noMilestoneError();
changedProjectSelection();

console.log("\n" + passed + " passed, " + failed + " failed");
if (failures.length) {
  console.error("\nFailures:\n- " + failures.join("\n- "));
  process.exit(1);
}
