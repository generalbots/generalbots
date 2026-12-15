"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

function node() {
  return {
    listeners: {}, attrs: {}, classList: { toggle() {} }, isConnected: true,
    addEventListener(type, handler) { this.listeners[type] = handler; },
    setAttribute(name, value) { this.attrs[name] = value; },
    focus() {},
  };
}

const form = node();
const modal = node();
const open = node();
const close = node();
const submit = node();
const status = node();
const pageStatus = node();
const employee = { name: "employee_id", value: "Employee A" };
const date = { name: "date", value: "2026-08-10" };
const reason = { name: "reason", value: "First request" };
form.elements = [employee, date, { name: "hours", value: "1" }, reason];
form.reportValidity = () => true;
form.querySelector = selector => selector === 'button[type="submit"]' ? submit : selector === "#tc-ot-status" ? status : null;
form.reset = () => { employee.value = ""; reason.value = ""; };
modal.querySelector = () => null;
const nodes = {
  "tc-ot-open": open, "tc-ot-cancel": close, "tc-ot-form": form,
  "tc-ot-modal": modal, "tc-ot-status": status, "tc-status": pageStatus,
};
const requests = [];
const context = {
  window: {
    gbT(key, fallback, parameters = {}) {
      return fallback.replace(/\{(\w+)\}/g, (_, name) => parameters[name]);
    },
  },
  document: { body: node(), addEventListener() {}, getElementById(id) { return nodes[id]; } },
  setInterval() {},
  fetch(url, options) {
    return new Promise((resolve, reject) => requests.push({ url, body: JSON.parse(options.body), resolve, reject }));
  },
};
vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../timeclock/timeclock.js"), "utf8"), context);

const submitForm = () => form.listeners.submit({ currentTarget: form, preventDefault() {} });
const settle = () => new Promise(resolve => setImmediate(resolve));

async function main() {
  open.listeners.click();
  submitForm();
  submitForm();
  assert.equal(requests.length, 1);
  assert.equal(submit.attrs["aria-disabled"], "true");
  close.listeners.click();
  open.listeners.click();
  employee.value = "Employee B";
  reason.value = "Second request";
  form.listeners.input();
  requests[0].resolve({ ok: true, status: 200, json: async () => ({ ok: true }) });
  await settle();
  assert.equal(modal.hidden, false);
  assert.equal(reason.value, "Second request");
  assert.match(pageStatus.textContent, /Employee A.*2026-08-10/);
  assert.equal(submit.attrs["aria-disabled"], "false");
  submitForm();
  assert.equal(requests.length, 2);
  requests[1].reject(new Error("lost reply"));
  await settle();
  assert.equal(reason.value, "Second request");
  assert.match(status.textContent, /could not be confirmed/);
  submitForm();
  assert.equal(requests.length, 2);
  reason.value = "A different request";
  form.listeners.input();
  submitForm();
  requests[2].resolve({ ok: false, status: 422, json: async () => ({ error: "Invalid date" }) });
  await settle();
  assert.equal(reason.value, "A different request");
  assert.match(status.textContent, /Invalid date/);
  assert.equal(submit.attrs["aria-disabled"], "false");
}

main().catch(error => { console.error(error); process.exitCode = 1; });
