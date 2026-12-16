#!/usr/bin/env node
"use strict";

/*
 * #3956 — Empty Trash targeted the previous list after a failed Refresh.
 *
 * Boots the shipped recycle modules in the real MiniNode DOM with controlled
 * fetch responses. No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3956_recycle_refresh_failure_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
let passed = 0;

function check(cond, label) {
  assert.ok(cond, label);
  passed += 1;
}

function flush(rounds) {
  let chain = Promise.resolve();
  for (let i = 0; i < (rounds || 15); i += 1) chain = chain.then(() => Promise.resolve());
  return chain;
}

function response(status, body, jsonFails) {
  return {
    ok: status >= 200 && status < 300,
    status: status,
    json: () => (jsonFails ? Promise.reject(new Error("not json")) : Promise.resolve(body)),
  };
}

function boot() {
  const document = createDocument();
  ["recycleList", "recycleEmpty", "recycleRefresh", "recycleStatus"].forEach((id) => {
    const node = document.createElement("div");
    node.id = id;
    document.body.appendChild(node);
  });
  const requests = [];
  let responder = () => Promise.resolve(response(200, [{ id: "1", path: "/docs/Plan.pdf" }]));
  const confirmCalls = [];
  const toasts = [];
  const sandbox = {
    console: console,
    document: document,
    Promise: Promise,
    JSON: JSON,
    Date: Date,
    Object: Object,
    Array: Array,
    String: String,
    Number: Number,
    RegExp: RegExp,
    setTimeout: setTimeout,
    clearTimeout: clearTimeout,
    setInterval: () => 1,
    clearInterval: () => {},
    fetch: (url, options) => {
      requests.push({ url: url, options: options || {} });
      return responder(url, options);
    },
  };
  sandbox.window = sandbox;
  sandbox.window.addEventListener = () => {};
  sandbox.window.removeEventListener = () => {};
  sandbox.window.gbT = (key, fallback, params) => {
    let text = fallback === undefined ? key : String(fallback);
    Object.keys(params || {}).forEach((name) => {
      text = text.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), String(params[name]));
    });
    return text;
  };
  sandbox.window.GBModal = {
    confirm: (message, title, onOk) => {
      confirmCalls.push(message);
      if (onOk) onOk();
    },
  };
  sandbox.window.GBToasts = { show: (title, message, kind) => toasts.push({ title, message, kind }) };

  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(path.join(SUITE, "recycle", "modules", "01_helpers.js"), "utf8"), sandbox, { filename: "01_helpers.js" });
  vm.runInContext(fs.readFileSync(path.join(SUITE, "recycle", "recycle.js"), "utf8"), sandbox, { filename: "recycle.js" });
  return {
    sandbox, document, requests, confirmCalls, toasts,
    setResponder: (fn) => { responder = fn; },
  };
}

async function main() {
  const ctx = boot();
  await flush();
  const list = ctx.document.getElementById("recycleList");
  const emptyButton = ctx.document.getElementById("recycleEmpty");
  const status = ctx.document.getElementById("recycleStatus");
  check(list.textContent.indexOf("Plan.pdf") !== -1, "the initial list renders Plan.pdf");
  check(emptyButton.disabled === false, "Empty Trash is available for the loaded list");

  ctx.setResponder(() => Promise.resolve(response(503, { error: "unavailable" })));
  await ctx.sandbox.GBRecycle.load();
  await flush();
  check(list.textContent.indexOf("Could not load trash.") !== -1, "a failed refresh shows Could not load trash.");
  check(emptyButton.disabled === true, "Empty Trash is disabled after a failed refresh");
  check(status.hidden === false && status.textContent.indexOf("Could not load trash.") !== -1,
    "the failure status explains what happened");
  const retry = status.querySelector("button");
  check(!!retry && retry.textContent === "Retry", "the failure offers a safe Retry path");

  ctx.confirmCalls.length = 0;
  ctx.sandbox.GBRecycle.empty();
  await flush();
  check(ctx.confirmCalls.length === 0, "Empty Trash does not ask to delete the stale item");
  check(ctx.toasts.some((toast) => /nothing to delete/i.test(toast.message)),
    "Empty Trash reports that there is nothing to delete");

  ctx.setResponder(() => Promise.resolve(response(200, { not: "an array" })));
  await ctx.sandbox.GBRecycle.load();
  await flush();
  check(emptyButton.disabled === true && ctx.sandbox.GBRecycle.empty && ctx.confirmCalls.length === 0,
    "a malformed payload also leaves no actionable stale collection");

  ctx.setResponder(() => Promise.resolve(response(200, [{ id: "1", path: "/docs/Plan.pdf" }])));
  retry.click();
  await flush();
  check(list.textContent.indexOf("Plan.pdf") !== -1, "Retry restores the list from the server");
  check(emptyButton.disabled === false, "Empty Trash is available again after recovery");

  console.log("issue_3956_recycle_refresh_failure: " + passed + " checks passed");
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
