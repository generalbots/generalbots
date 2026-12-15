"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const modulePath = path.join(__dirname, "../hr/modules/04_recruitment.js");
let now;
let zone = "UTC";
const requests = [];
class FixtureDate extends Date {
  constructor(...args) { super(...(args.length ? args : [now])); }
}
function control() {
  return {
    value: "",
    disabled: false,
    listeners: new Map(),
    addEventListener(type, listener) { this.listeners.set(type, listener); },
    focus() {},
    removeAttribute(key) { delete this[key]; },
  };
}
const name = control(), start = control(), end = control();
const save = control(), cancel = control(), status = { textContent: "" };
const fields = { name, start_date: start, end_date: end };
const elements = Object.assign([name, start, end, save, cancel], { namedItem: key => fields[key] });
const form = {
  ...control(),
  hidden: true,
  elements,
  querySelector(selector) {
    return { '[role="status"]': status, '[type="submit"]': save, "[data-cycle-cancel]": cancel }[selector];
  },
  reset() { [name, start, end].forEach(field => { field.value = ""; }); },
};
const trigger = { closest: () => ({ querySelector: () => form }), setAttribute() {}, focus() {} };
const open = () => app.startReview({ currentTarget: trigger });
const close = () => cancel.listeners.get("click")();
const submit = () => form.listeners.get("submit")({ preventDefault() {} });
const app = {
  async fetchApi(url, options) { requests.push([url, JSON.parse(options.body)]); },
  async loadPerformance() {},
  loadStats() {},
  showFeedback() {},
};
const context = {
  window: { __gbHr: app, localStorage: { getItem: () => zone } },
  Date: FixtureDate,
  gbT(key, fallback, params = {}) {
    return fallback.replace(/\{(\w+)\}/g, (_, name) => params[name]);
  },
};
vm.runInNewContext(fs.readFileSync(modulePath, "utf8"), context);

async function main() {
  for (let month = 0; month < 12; month++) {
    now = Date.UTC(2026, month, 15, 12);
    open();
    assert.equal(name.value, "Q" + (Math.floor(month / 3) + 1) + " 2026 review");
    close();
  }
  assert.equal(requests.length, 0);

  now = Date.UTC(2027, 0, 1, 0, 30);
  zone = "America/Sao_Paulo";
  open();
  assert.equal(name.value, "Q4 2026 review");
  assert.equal(start.value, "2026-10-01");
  assert.equal(end.value, "2026-12-31");
  close();
  zone = "Europe/Paris";
  open();
  assert.equal(name.value, "Q1 2027 review");
  end.value = "2026-12-31";
  await submit();
  assert.equal(requests.length, 0);
  assert.equal(form.hidden, false);
  name.value = "  Annual manager review  ";
  start.value = "2028-02-29";
  end.value = "2028-02-29";
  await submit();
  assert.deepEqual(requests, [["/review-cycles", {
    name: "Annual manager review", start_date: "2028-02-29", end_date: "2028-02-29",
  }]]);
}

main().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
