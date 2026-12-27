#!/usr/bin/env node
"use strict";
/* #4782 — malformed employee rows must fall back to manual employee entry. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const source = fs.readFileSync(path.join(__dirname, "../timeclock/timeclock.js"), "utf8");
const start = source.indexOf("    function useManualSelect(");
const end = source.indexOf("\n    function loadEmployees()", start);
assert.ok(start >= 0 && end > start, "employee option loader remains present");
let payload = [{}, { id: "" }, null];
function selectNode() {
  return {
    options: [{ value: "", textContent: "Choose" }], value: "", hidden: false, disabled: false,
    remove(index) { this.options.splice(index, 1); }, appendChild(option) { this.options.push(option); },
    removeAttribute() {}, setAttribute() {},
  };
}
const select = selectNode();
const manual = { hidden: true, disabled: true, focus() {}, setAttribute() {} };
const context = {
  document: {
    getElementById(id) { return id === "employees" ? select : manual; },
    createElement() { return { value: "", textContent: "" }; },
  },
  fetch: async () => ({ ok: true, json: async () => payload }),
  t: (_key, fallback) => fallback,
  setStatus() {},
};
vm.runInNewContext(source.slice(start, end) + "\nthis.fillEmployees = fillEmployeeSelect;", context);

(async () => {
  const loaded = await context.fillEmployees("employees", "manual", "status", false);
  assert.strictEqual(loaded, false, "rows without ids are not selectable employees");
  assert.strictEqual(select.hidden, true);
  assert.strictEqual(select.disabled, true);
  assert.strictEqual(manual.hidden, false);
  assert.strictEqual(manual.disabled, false);

  payload = [{ id: "employee-1", name: "Ada" }];
  const secondSelect = selectNode();
  context.document.getElementById = id => id === "employees" ? secondSelect : manual;
  assert.strictEqual(await context.fillEmployees("employees", "manual", "status", false), true);
  assert.strictEqual(secondSelect.options.length, 2, "valid employees remain selectable");
  console.log("issue 4782 invalid employee rows: PASS");
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
