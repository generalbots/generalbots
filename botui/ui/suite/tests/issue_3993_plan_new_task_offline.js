#!/usr/bin/env node
"use strict";

/*
 * #3993 — New Task must behave as an unsaved draft.
 *
 * Regression for the toolbar and the column add controls: opening the editor
 * must not add a placeholder card, must not write the local plan and must not
 * issue a create or collaboration request. Only one confirmed Save creates the
 * item, with the entered values. Cancel, close, backdrop dismissal and Escape
 * leave the board untouched and return focus to the invoking control. A
 * rejected create keeps the editor recoverable.
 *
 *   node botui/ui/suite/tests/issue_3993_plan_new_task_offline.js
 */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const nextTurn = () => new Promise((resolve) => setImmediate(resolve));
async function flush(turns = 8) {
  for (let i = 0; i < turns; i++) await nextTurn();
}

const cacheKey = "gb-plan-data:default:anonymous";
const serverId = "12345678-1234-1234-1234-123456789012";

function fixture() {
  const tasks = [];
  for (let i = 0; i < 7; i++) {
    tasks.push({
      id: "t_fixture_" + i,
      title: "Fixture task " + i,
      status: i < 2 ? "done" : "todo",
      priority: "medium",
      start: Date.UTC(2026, 11, 1),
      end: Date.UTC(2026, 11, 8),
      progress: 0,
      assignee: "",
      tags: []
    });
  }
  return { id: serverId, title: "Alpha", tasks, members: [], createdAt: 1 };
}

function mount(options) {
  const settings = options || {};
  const plan = fixture();
  const storage = new Map([[cacheKey, JSON.stringify(plan)]]);
  const calls = [];
  const sends = [];
  const writes = [];
  const document = createDocument();
  for (const [id, tag] of [
    ["plan-content", "div"], ["plan-modal-container", "div"], ["newTaskBtn", "button"],
    ["planTitle", "input"], ["saveStatus", "p"], ["importBtn", "button"]
  ]) {
    const node = document.createElement(tag);
    node.id = id;
    document.body.appendChild(node);
  }
  const events = new Map();
  const sandbox = {
    document,
    localStorage: {
      getItem(key) { return storage.has(key) ? storage.get(key) : null; },
      setItem(key, value) { writes.push({ key, value }); storage.set(key, value); }
    },
    sessionStorage: { getItem: () => null },
    addEventListener(name, run) {
      if (!events.has(name)) events.set(name, []);
      events.get(name).push(run);
    },
    gbFormatDate: () => "date",
    GBCollab: {
      connect() {},
      isConnected() { return true; },
      send(message) { sends.push(message); }
    },
    fetch(url, init) {
      const body = init && init.body ? JSON.parse(init.body) : null;
      calls.push({ url: String(url), body });
      if (settings.rejectTask && String(url) === "/api/plan/task") {
        return Promise.resolve({ ok: false, status: 500 });
      }
      return Promise.resolve({ ok: true, status: 200, json: async () => ({ ok: true }) });
    }
  };
  if (settings.gbT) sandbox.gbT = settings.gbT;
  sandbox.window = sandbox;
  const context = vm.createContext(sandbox);
  for (const name of ["01_state_helpers", "02_render", "03_editor_actions", "04_boot", "05a_new_task_draft"]) {
    const filename = path.join(__dirname, "../plan/modules", name + ".js");
    vm.runInContext(fs.readFileSync(filename, "utf8"), context, { filename });
  }
  const boot = events.get("DOMContentLoaded") || [];
  for (const run of boot) run();
  return {
    app: sandbox.__gbPlan,
    document,
    content: document.getElementById("plan-content"),
    toolbar: document.getElementById("newTaskBtn"),
    storage,
    calls,
    sends,
    writes,
    settings,
    taskCalls() { return calls.filter((call) => call.url === "/api/plan/task"); },
    renderedCards() { return document.querySelectorAll("#plan-content .plan-card"); }
  };
}

function storedTaskCount(view) {
  return JSON.parse(view.storage.get(cacheKey)).tasks.length;
}

async function check() {
  const html = fs.readFileSync(path.join(__dirname, "../plan/plan.html"), "utf8");
  const draftModule = html.indexOf("plan/modules/05a_new_task_draft.js");
  const bootModule = html.indexOf("plan/modules/04_boot.js");
  assert.ok(draftModule > bootModule, "plan.html loads the new task draft module after boot");

  const view = mount();
  await flush();
  assert.equal(view.app.Store.data.tasks.length, 7, "fixture plan loads seven tasks");
  assert.equal(view.renderedCards().length, 7, "seven cards are rendered");
  assert.equal(view.writes.length, 0, "boot keeps the stored plan untouched");

  // Toolbar → draft. Nothing is created before Save.
  view.toolbar.click();
  assert.ok(view.document.getElementById("f-title"), "toolbar opens the draft editor");
  assert.equal(view.document.getElementById("f-title").value, "", "the draft title starts empty");
  for (const id of ["plan-newtask-close", "plan-newtask-cancel", "plan-newtask-create"]) {
    assert.match(view.document.getElementById(id).getAttribute("style") || "", /min-(width|height):\s*44px/,
      id + " keeps a 44 px touch target");
  }
  assert.equal(view.app.Store.data.tasks.length, 7, "opening the draft adds no placeholder card");
  assert.equal(view.renderedCards().length, 7, "the board still shows seven cards");
  assert.equal(storedTaskCount(view), 7, "the stored plan is unchanged");
  assert.equal(view.taskCalls().length, 0, "opening the draft issues no create request");
  assert.equal(view.sends.length, 0, "opening the draft issues no collaboration request");
  assert.equal(view.writes.length, 0, "opening the draft does not save");

  // Cancel leaves the board and the cache untouched and returns focus.
  view.document.getElementById("plan-newtask-cancel").click();
  assert.equal(view.document.getElementById("f-title"), null, "Cancel closes the editor");
  assert.equal(view.app.Store.data.tasks.length, 7, "Cancel leaves the board unchanged");
  assert.equal(storedTaskCount(view), 7, "Cancel leaves the stored plan unchanged");
  assert.equal(view.taskCalls().length, 0, "Cancel issues no create request");
  assert.equal(view.sends.length, 0, "Cancel issues no collaboration request");
  assert.equal(view.writes.length, 0, "Cancel does not write the cache");
  assert.equal(view.document.activeElement, view.toolbar, "Cancel returns focus to the toolbar");

  // Close (×), backdrop and Escape dismiss the same draft.
  for (const dismiss of ["plan-newtask-close", "plan-newtask-backdrop"]) {
    view.toolbar.click();
    view.document.getElementById(dismiss).click();
    assert.equal(view.document.getElementById("f-title"), null, dismiss + " closes the editor");
    assert.equal(view.app.Store.data.tasks.length, 7, dismiss + " leaves the board unchanged");
    assert.equal(view.taskCalls().length, 0, dismiss + " issues no create request");
  }
  view.toolbar.click();
  view.document.dispatchEvent({ type: "keydown", key: "Escape", preventDefault() {}, stopPropagation() {} });
  assert.equal(view.document.getElementById("f-title"), null, "Escape closes the editor");
  assert.equal(view.app.Store.data.tasks.length, 7, "Escape leaves the board unchanged");
  assert.equal(view.writes.length, 0, "dismissals do not write the cache");

  // Column add controls use the same draft path.
  const add = view.content.querySelectorAll(".plan-kanban-add")[1];
  assert.ok(add, "the board exposes column add controls");
  add.click();
  assert.equal(view.app.Store.data.tasks.length, 7, "a column add control adds no placeholder card");
  assert.equal(view.taskCalls().length, 0, "a column add control issues no create request");
  assert.equal(view.app.makeTaskDraft("inprogress").status, "inprogress",
    "the draft keeps the column status");
  view.document.getElementById("plan-newtask-cancel").click();
  assert.equal(view.app.Store.data.tasks.length, 7, "cancelling a column draft leaves the board unchanged");

  // A rapid double click keeps a single draft instead of stacking two.
  view.toolbar.click();
  view.toolbar.click();
  assert.equal(view.document.querySelectorAll("#f-title").length, 1, "one draft editor at a time");
  assert.equal(view.app.Store.data.tasks.length, 7, "double activation adds no card");
  view.document.getElementById("plan-newtask-cancel").click();

  // Save once with the entered values.
  view.toolbar.click();
  view.document.getElementById("f-title").value = "Release checklist";
  view.document.getElementById("f-status").value = "review";
  view.document.getElementById("f-assignee").value = "Ana";
  view.document.getElementById("plan-newtask-create").click();
  await flush();
  assert.equal(view.taskCalls().length, 1, "Save issues exactly one create request");
  const payload = view.taskCalls()[0].body;
  assert.equal(payload.plan_id, serverId, "the create carries the server plan id");
  assert.equal(payload.title, "Release checklist", "the create carries the final title");
  assert.equal(payload.status, "review", "the create carries the final status");
  assert.equal(payload.assignee, "Ana", "the create carries the final assignee");
  assert.equal(view.app.Store.data.tasks.length, 8, "Save adds exactly one task");
  const created = view.app.Store.data.tasks[7];
  assert.equal(created.title, "Release checklist", "the added task keeps the entered title");
  assert.equal(storedTaskCount(view), 8, "Save persists the added task");
  assert.equal(view.document.getElementById("f-title"), null, "Save closes the editor");
  const card = view.document.querySelector('#plan-content .plan-card[data-id="' + created.id + '"]');
  assert.ok(card, "the added task is rendered");
  assert.equal(card.getAttribute("tabindex"), "-1", "the added card is focusable");
  assert.equal(view.document.activeElement, card, "Save moves focus to the added task");

  // A rejected create is recoverable and never leaves a card behind.
  view.settings.rejectTask = true;
  const beforeReject = view.app.Store.data.tasks.length;
  view.toolbar.click();
  view.document.getElementById("f-title").value = "Keep my draft";
  view.document.getElementById("plan-newtask-create").click();
  await flush();
  assert.equal(view.app.Store.data.tasks.length, beforeReject, "a rejected create adds no card");
  assert.ok(view.document.getElementById("f-title"), "a rejected create keeps the editor open");
  assert.equal(view.document.getElementById("f-title").value, "Keep my draft", "the entered title survives");
  const error = view.document.getElementById("plan-newtask-error");
  assert.ok(error && !error.hasAttribute("hidden"), "a rejected create shows an inline error");
  assert.match(error.textContent, /Could not create the task/, "the error is localized");
  assert.equal(view.document.getElementById("plan-newtask-create").disabled, false,
    "the create button is enabled again for a retry");

  view.settings.rejectTask = false;
  const rejectedCalls = view.taskCalls().length;
  view.document.getElementById("plan-newtask-create").click();
  await flush();
  assert.equal(view.taskCalls().length, rejectedCalls + 1, "the retry issues one create request");
  assert.equal(view.app.Store.data.tasks.length, beforeReject + 1, "the retry adds the task once");
  assert.equal(view.app.Store.data.tasks[view.app.Store.data.tasks.length - 1].title, "Keep my draft",
    "the retry keeps the entered values");

  // Rapid double activation of Save still creates one task.
  const beforeDouble = view.app.Store.data.tasks.length;
  view.toolbar.click();
  view.document.getElementById("f-title").value = "Only once";
  const createButton = view.document.getElementById("plan-newtask-create");
  createButton.click();
  createButton.click();
  await flush();
  assert.equal(view.app.Store.data.tasks.length, beforeDouble + 1, "double Save adds one task");
  assert.equal(view.taskCalls().filter((call) => call.body.title === "Only once").length, 1,
    "double Save issues one create request");

  // A blank title is refused locally.
  const beforeBlank = view.app.Store.data.tasks.length;
  const blankCalls = view.taskCalls().length;
  view.toolbar.click();
  view.document.getElementById("plan-newtask-create").click();
  await flush();
  assert.equal(view.taskCalls().length, blankCalls, "a blank title issues no create request");
  assert.equal(view.app.Store.data.tasks.length, beforeBlank, "a blank title adds no task");
  assert.match(view.document.getElementById("plan-newtask-error").textContent, /Give the task a title/,
    "a blank title explains what is missing");
  view.document.getElementById("plan-newtask-cancel").click();

  // The editor copy comes from the shared helper, not from literals, so the
  // catalogs (including long pt-BR labels) drive the modal.
  const ptBR = {
    gbT(key, fallback) {
      if (key === "tasks-new-task") return "Nova tarefa";
      if (key === "tasks-new-task-create") return "Criar tarefa";
      if (key === "tasks-new-task-title-required") return "Dê um título à tarefa.";
      return fallback;
    }
  };
  const localized = mount(ptBR);
  await flush();
  localized.toolbar.click();
  assert.equal(localized.document.getElementById("plan-newtask-heading").textContent, "Nova tarefa",
    "the dialog title comes from the translation helper");
  assert.equal(localized.document.getElementById("plan-newtask-create").textContent, "Criar tarefa",
    "the create label comes from the translation helper");
  localized.document.getElementById("plan-newtask-create").click();
  await flush();
  assert.equal(localized.document.getElementById("plan-newtask-error").textContent, "Dê um título à tarefa.",
    "the validation message comes from the translation helper");
  assert.equal(localized.taskCalls().length, 0, "the localized blank title issues no create request");
  localized.document.getElementById("plan-newtask-cancel").click();

  console.log("issue 3993: new task draft regression passed");
}

check().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
