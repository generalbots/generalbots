#!/usr/bin/env node
"use strict";

/* #4773 — a late account preference response cannot replace a newer local
   choice, and malformed responses are announced as load failures. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const listeners = Object.create(null);
const status = { attrs: {}, dataset: {}, textContent: "", setAttribute(k, v) { this.attrs[k] = String(v); } };
const select = { id: "date-format-select", value: "MM/DD/YYYY" };
let resolveGet;
let putBody;
const storage = new Map();
const document = {
  readyState: "loading",
  addEventListener(name, fn) { listeners["document:" + name] = fn; },
  querySelectorAll(selector) { return selector === ".settings-pref-status" ? [status] : []; },
  getElementById(id) { return id === select.id ? select : null; },
  documentElement: { lang: "en" },
  body: { setAttribute() {} },
};
const window = {
  addEventListener(name, fn) { listeners["window:" + name] = fn; },
  gbT(_key, fallback) { return fallback; },
};
const context = {
  window,
  document,
  localStorage: { getItem(k) { return storage.get(k) || null; }, setItem(k, v) { storage.set(k, v); } },
  fetch(_url, options) {
    if (options && options.method === "PUT") {
      putBody = JSON.parse(options.body);
      return Promise.resolve({ ok: true, json: async () => ({ success: true, preferences: putBody }) });
    }
    return new Promise(resolve => { resolveGet = resolve; });
  },
  Promise,
  Object,
  console,
};

vm.runInNewContext(
  fs.readFileSync(path.join(__dirname, "../settings-user-preferences.js"), "utf8"),
  context
);

(async () => {
  listeners["document:DOMContentLoaded"]();
  select.value = "YYYY-MM-DD";
  listeners["document:change"]({ target: select });
  await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual(putBody, { date_format: "YYYY-MM-DD" }, "the changed preference is saved");
  resolveGet({ ok: true, json: async () => ({ preferences: { date_format: "DD/MM/YYYY" } }) });
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(select.value, "YYYY-MM-DD", "a late load cannot overwrite a newer choice");

  const source = fs.readFileSync(path.join(__dirname, "../settings-user-preferences.js"), "utf8");
  // A separate isolated module instance receives malformed data.
  const badStatus = { attrs: {}, dataset: {}, textContent: "", setAttribute(k, v) { this.attrs[k] = String(v); } };
  const badListeners = {};
  const badContext = {
    window: { addEventListener(name, fn) { badListeners[name] = fn; }, gbT(_key, fallback) { return fallback; } },
    document: {
      readyState: "complete",
      addEventListener(name, fn) { badListeners["document:" + name] = fn; },
      querySelectorAll() { return [badStatus]; },
      getElementById() { return null; },
      documentElement: { lang: "en" }, body: { setAttribute() {} },
    },
    localStorage: { getItem() { return null; }, setItem() {} },
    fetch: async () => ({ ok: true, json: async () => ({ preferences: [] }) }),
    Promise, Object, console,
  };
  vm.runInNewContext(source, badContext);
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(badStatus.attrs.role, "alert", "malformed preferences are announced as an error");
  assert.match(badStatus.textContent, /could not be loaded/i);
  console.log("issue 4773 Settings preferences offline: PASS");
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
