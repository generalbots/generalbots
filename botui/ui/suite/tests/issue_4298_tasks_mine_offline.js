"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const events = {};
const owner = { value: "", id: "task-filter-owner" };
const attrs = {};
const list = {
  dataset: {}, isConnected: true,
  setAttribute(k, v) { attrs[k] = v; },
  getAttribute(k) { return attrs[k]; }
};
const pills = ["all", "assigned-to-me"].map((filter, i) => {
  const pill = {
    dataset: { filter }, active: !i,
    getAttribute: () => "/api/ui/tasks?" + (i ? "assigned_to=me" : "filter=all"),
    addEventListener(k, fn) { this[k] = fn; },
    classList: { add() { pill.active = true; }, remove() { pill.active = false; } }
  };
  return pill;
});
const root = {
  querySelectorAll: () => pills,
  querySelector(selector) {
    return pills.find(p => (!selector.includes(".active") || p.active) &&
      (!selector.includes("data-filter") || selector.includes('"' + p.dataset.filter + '"')));
  }
};
const document = {
  readyState: "loading",
  body: { addEventListener() {} },
  addEventListener(k, fn) { events[k] = fn; },
  getElementById(id) {
    return { "task-filter-owner": owner, "window-tasks": root, "task-list": list }[id];
  }
};
const window = {
  setInterval(fn) { this.poll = fn; },
  setTimeout() {}
};
const requests = [];
const sandbox = vm.createContext({
  window, document, URL, fetch(url) { requests.push(url); return new Promise(() => {}); }
});
for (const file of ["tasks-filter-state.js", "tasks-scoped-filters.js"]) {
  vm.runInContext(fs.readFileSync(path.join(__dirname, "../tasks", file), "utf8"), sandbox);
}
events.DOMContentLoaded();
pills[1].click();
assert.equal(owner.value, "me");
assert.equal(requests.at(-1), "/api/ui/tasks?assigned_to=me");
window.poll();
assert.equal(requests.at(-1), "/api/ui/tasks?assigned_to=me");
pills[0].click();
assert.equal(owner.value, "");
assert.equal(requests.at(-1), "/api/ui/tasks?filter=all");
pills[1].click();
owner.value = "";
events.change({ target: owner });
assert.equal(pills[0].active, true);
assert.equal(requests.at(-1), "/api/ui/tasks?filter=all");
