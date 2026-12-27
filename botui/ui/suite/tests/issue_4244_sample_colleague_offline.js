#!/usr/bin/env node
"use strict";

/*
 * #4244 — isolated training colleague sign-in/workspace offline regression.
 * Runs sample-colleague.js in a tiny DOM/VM with stubbed same-origin fetches.
 *
 * Run: node botui/ui/suite/tests/issue_4244_sample_colleague_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const script = fs.readFileSync(path.join(ROOT, "botui/ui/suite/settings/sample-colleague.js"), "utf8");

function makeElement(id, value) {
  return {
    id, value: value || "", textContent: "", innerHTML: "", className: "", hidden: false,
    attrs: {},
    classList: { _set: {}, add(c) { this._set[c] = true; }, remove(c) { this._set[c] = false; }, toggle(c, force) { this._set[c] = force == null ? !this._set[c] : !!force; }, contains(c) { return !!this._set[c]; } },
    setAttribute(k, v) { this.attrs[k] = String(v); },
    getAttribute(k) { return Object.prototype.hasOwnProperty.call(this.attrs, k) ? this.attrs[k] : null; },
    addEventListener() {}, scrollIntoView() {},
  };
}
const ids = {
  "sign-in-card": makeElement("sign-in-card"),
  "workspace-card": makeElement("workspace-card"),
  "workspace-title": makeElement("workspace-title"),
  "workspace-role": makeElement("workspace-role"),
  "workspace-summary": makeElement("workspace-summary"),
  "workspace-status": makeElement("workspace-status"),
  "workspace-error": makeElement("workspace-error"),
  "sign-in-error": makeElement("sign-in-error"),
  "sign-in-status": makeElement("sign-in-status"),
  "run-id": makeElement("run-id", "run-1"),
  "sign-in-email": makeElement("sign-in-email", "review@run-1.sample.invalid"),
  "sign-in-password": makeElement("sign-in-password", "Gb!oneTimeSecret9aA"),
  "sign-in-btn": makeElement("sign-in-btn"),
  "sign-out-btn": makeElement("sign-out-btn"),
  "workspace-drive": makeElement("workspace-drive"),
  "workspace-records": makeElement("workspace-records"),
};
const docListeners = {};
const document = {
  readyState: "complete",
  getElementById(id) { return ids[id] || null; },
  querySelector() { return null; },
  addEventListener(type, fn) { (docListeners[type] = docListeners[type] || []).push(fn); },
  createElement() { return { click() {}, setAttribute() {} }; },
  body: { appendChild() {}, removeChild() {} },
};
const session = {};
const local = {};
const calls = [];
const events = [];
const window = {
  location: { search: "?run=run-1" },
  navigator: {},
  sessionStorage: {
    getItem(k) { return Object.prototype.hasOwnProperty.call(session, k) ? session[k] : null; },
    setItem(k, v) { session[k] = String(v); }, removeItem(k) { delete session[k]; },
  },
  localStorage: {
    getItem(k) { return Object.prototype.hasOwnProperty.call(local, k) ? local[k] : null; },
    setItem(k, v) { local[k] = String(v); }, removeItem(k) { delete local[k]; },
  },
  EventSource: function EventSource(url) {
    this.url = url; this.close = () => {};
    this.addEventListener = (name, fn) => { this.listeners = this.listeners || {}; this.listeners[name] = fn; };
    events.push(this);
  },
  atob: (s) => Buffer.from(s, "base64").toString("binary"),
  prompt() { return "Needs a correction"; },
  Blob: function Blob() {},
  URL: { createObjectURL() { return "blob:x"; }, revokeObjectURL() {} },
};
window.document = document;
window.window = window;
const state = {
  records: [
    { id: "r1", app_id: "approvals", key: "pending-decision", record_type: "approvals.request", version: 1, payload: { title: "Class review", status: "pending", due_at: "2026-09-16T16:00:00", history: [] } },
    { id: "r2", app_id: "sheet", key: "tracker", record_type: "sheet.workbook", version: 1, payload: { title: "Daily review", totals: { checked: 12, planned: 16, pending: 4 } } },
  ],
};
function response(status, payload) {
  return { ok: status >= 200 && status < 300, status, async text() { return JSON.stringify(payload); } };
}
window.fetch = async (url, init) => {
  const method = (init && init.method) || "GET";
  const headers = (init && init.headers) || {};
  const body = init && init.body ? JSON.parse(init.body) : null;
  calls.push({ url, method, headers, body });
  if (url === "/api/settings/sample/sign-in" && method === "POST") {
    assert.strictEqual(body.email, "review@run-1.sample.invalid");
    assert.strictEqual(body.password, "Gb!oneTimeSecret9aA");
    return response(200, { ok: true, token: "gbs_test_token", run_id: "run-1", role: "review", display_name: "Raul Pina", email: body.email });
  }
  if (url === "/api/settings/sample/runs/run-1/status" && method === "GET") {
    assert.strictEqual(headers.Authorization, "Bearer gbs_test_token");
    return response(200, {
      ok: true, role: "review",
      run: { id: "run-1", template: "education", company: "Colégio Farol", case_id: "EDU-126", locale_label: "Português (Brasil)", status: "active", revision: 1 },
    });
  }
  if (url === "/api/settings/sample/runs/run-1/drive" && method === "GET") {
    return response(200, {
      ok: true, enabled: true, folders: ["Equipe", "Casos atuais"],
      files: [{ id: "f1", path: "Casos atuais/EDU-126 Conferência do dia.xlsx", filename: "EDU-126 Conferência do dia.xlsx", version: 1, size: 5118 }],
    });
  }
  if (url === "/api/settings/sample/runs/run-1/records" && method === "GET") {
    return response(200, { ok: true, role: "review", records: state.records });
  }
  if (/\/records\/pending-decision\/transition$/.test(url) && method === "POST") {
    return response(200, { ok: true, duplicate: false, record: { key: "pending-decision", payload: { status: "approved" } } });
  }
  if (url === "/api/settings/sample/runs/run-1/drive/update" && method === "POST") {
    assert.strictEqual(body.cell, "E8");
    assert.strictEqual(body.value, 13);
    return response(200, { ok: true, duplicate: false });
  }
  throw new Error(`unexpected fetch ${method} ${url}`);
};
const sandbox = {
  window, document, console, JSON, String, Number, Object, Array, Boolean, RegExp, Date,
  Error, Promise, Map, Set, isFinite, encodeURIComponent, decodeURIComponent, parseFloat,
  parseInt, setTimeout, clearTimeout, URLSearchParams, Uint8Array,
  Buffer,
};
vm.createContext(sandbox);
vm.runInContext(script, sandbox, { filename: "sample-colleague.js" });

function clickWith(target) {
  (docListeners.click || []).forEach((fn) => fn({ target }));
}
const targetWith = (selector, attrs) => ({
  closest(needle) {
    if (needle !== selector) return null;
    return { getAttribute(name) { return attrs && attrs[name]; } };
  },
});

(async () => {
  assert.strictEqual(ids["sign-in-password"].value, "Gb!oneTimeSecret9aA");
  clickWith(targetWith("#sign-in-btn"));
  assert.strictEqual(ids["sign-in-password"].value, "", "password field cleared immediately");
  await new Promise((resolve) => setTimeout(resolve, 20));
  assert.strictEqual(session["gb-sample-colleague-token"], "gbs_test_token");
  assert.strictEqual(local["gb-sample-colleague-token"], undefined, "token not in localStorage");
  assert.ok(!JSON.stringify(session).includes("oneTimeSecret"), "password never stored in sessionStorage");
  assert.ok(!JSON.stringify(local).includes("oneTimeSecret"), "password never stored in localStorage");
  assert.strictEqual(ids["workspace-card"].classList.contains("hidden"), false);
  assert.strictEqual(ids["workspace-title"].textContent, "Colégio Farol");
  assert.strictEqual(ids["workspace-role"].textContent, "review");
  assert.ok(ids["workspace-records"].innerHTML.includes("data-transition=\"approve\""));
  assert.ok(ids["workspace-records"].innerHTML.includes("data-transition=\"return\""));
  assert.ok(ids["workspace-drive"].innerHTML.includes("data-cell-update"));
  assert.ok(events.length >= 1 && events[events.length - 1].url.includes("access_token=gbs_test_token"));

  clickWith(targetWith("[data-transition]", { "data-key": "pending-decision", "data-transition": "approve" }));
  await new Promise((resolve) => setTimeout(resolve, 10));
  const transitionCall = calls.find((c) => /\/records\/pending-decision\/transition$/.test(c.url));
  assert.ok(transitionCall, "review action posts transition");
  assert.strictEqual(transitionCall.headers.Authorization, "Bearer gbs_test_token");
  assert.strictEqual(transitionCall.body.action, "approve");

  const cellInput = { value: "E8" };
  const valueInput = { value: "13" };
  const oldQuery = document.querySelector;
  document.querySelector = (selector) => selector.includes("data-cell-file") ? cellInput : (selector.includes("data-cell-value") ? valueInput : null);
  clickWith(targetWith("[data-cell-update]", { "data-cell-update": "Casos atuais/EDU-126 Conferência do dia.xlsx" }));
  await new Promise((resolve) => setTimeout(resolve, 10));
  document.querySelector = oldQuery;
  const updateCall = calls.find((c) => c.url.endsWith("/drive/update"));
  assert.ok(updateCall, "workbook cell update posts to sample drive update");
  assert.strictEqual(updateCall.headers.Authorization, "Bearer gbs_test_token");

  clickWith(targetWith("#sign-out-btn"));
  assert.strictEqual(session["gb-sample-colleague-token"], undefined);
  assert.strictEqual(ids["sign-in-card"].classList.contains("hidden"), false);

  ids["sign-in-email"].value = "";
  ids["sign-in-password"].value = "x";
  clickWith(targetWith("#sign-in-btn"));
  assert.ok(ids["sign-in-error"].textContent.includes("Enter the training email and password."),
    "sign-in validation error is shown on the visible sign-in card");
  assert.strictEqual(ids["sign-in-error"].classList.contains("hidden"), false);
  assert.strictEqual(ids["workspace-error"].textContent, "", "hidden workspace error is not used for sign-in errors");

  console.log("issue 4244 colleague sign-in, role-bound review action, workbook update, error visibility and sign-out: PASS");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
