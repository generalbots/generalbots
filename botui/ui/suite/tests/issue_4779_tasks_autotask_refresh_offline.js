"use strict";

// Exercise the full script both on standalone startup and in an already loaded shell.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const source = fs.readFileSync("botui/ui/suite/tasks/tasks-autotask-api.js", "utf8");

async function check(readyState) {
  const events = new EventTarget();
  const list = { isConnected: true, innerHTML: "", querySelectorAll: () => [] };
  const requests = [];
  const timers = new Map();
  const window = {
    setTimeout(callback, delay) { timers.set(callback, delay); return callback; },
    clearTimeout(callback) { timers.delete(callback); },
  };
  const context = vm.createContext({
    window, setTimeout: window.setTimeout,
    document: {
      readyState,
      addEventListener: events.addEventListener.bind(events),
      getElementById: id => id === "autotask-items-list" ? list : null,
      createElement: () => ({ set textContent(value) { this.innerHTML = value; } }),
    },
    fetch: () => new Promise(resolve => requests.push(resolve)),
  });
  vm.runInContext(source, context);
  if (readyState === "loading") {
    assert.equal(requests.length, 0);
    context.document.readyState = "interactive";
    events.dispatchEvent(new Event("DOMContentLoaded"));
  }
  assert.equal(requests.length, 1);
  const initialTimeout = [...timers.keys()][0];
  function refresh() {
    events.dispatchEvent(new Event("taskCreated"));
    const pending = [...timers].filter(([, delay]) => delay === 1500);
    assert.equal(pending.length, 1, "one delayed refresh after creation");
    const [run] = pending[0];
    timers.delete(run);
    run();
  }
  refresh();
  assert.equal(requests.length, 2);
  requests[1]({ ok: true, json: async () => [{ id: "new", title: "New run" }] });
  await new Promise(setImmediate);
  assert.match(list.innerHTML, /New run/);
  if (readyState === "complete") initialTimeout();
  assert.match(list.innerHTML, /New run/, "older timeout must not hide new rows");
  requests[0]({ ok: true, json: async () => [] });
  await new Promise(setImmediate);
  assert.match(list.innerHTML, /New run/);

  vm.runInContext(source, context);
  refresh();
  assert.equal(requests.length, 4, "reopening loads once and keeps one refresh listener");
  requests[3]({ ok: true, json: async () => [] });
  await new Promise(setImmediate);
  requests[2]({ ok: false, status: 403 });
  await new Promise(setImmediate);
  assert.match(list.innerHTML, /No AutoTask items yet/, "stale failure ignored");
  assert.equal(timers.size, 0);
}

(async () => {
  for (const state of ["complete", "interactive", "loading"]) await check(state);
  console.log("issue 4779 AutoTask refresh: PASS");
})().catch(error => { console.error(error); process.exitCode = 1; });
