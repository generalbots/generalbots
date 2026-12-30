#!/usr/bin/env node
"use strict";
/*
 * #4684 D06 — offline contract for the Docs history UI.
 *
 * 1. Undo/redo/restore call POST /api/docs/history with the document id,
 *    action, target version (restore) and the loaded server revision.
 * 2. A restored snapshot updates the editor as a local change and never lies
 *    about the server revision (data-server-version stays on the saved base).
 * 3. A 409 revision conflict is shown honestly and does not silently fall back
 *    to local undo; 204/403 keep the existing local fallback.
 * Run: node botui/ui/suite/tests/issue_4684_docs_history_offline.js
 */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const ROOT = path.resolve(__dirname, "../../../..");
const HISTORY_SRC = fs.readFileSync(
  path.join(ROOT, "botui/ui/suite/docs/modules/11_history_server.js"),
  "utf8"
);

function tick() { return new Promise((resolve) => setImmediate(resolve)); }
async function settle() { for (let i = 0; i < 10; i += 1) await tick(); }

function harness(responses) {
  const queue = responses.slice();
  const article = {
    dataset: { docId: "doc-1", serverVersion: "7" },
    innerHTML: "<p>current</p>",
    handlers: {},
    events: [],
    addEventListener(type, fn) { this.handlers[type] = fn; },
    dispatchEvent(event) { this.events.push(event.type); },
  };
  const status = {
    textContent: "",
    attrs: {},
    setAttribute(name, value) { this.attrs[name] = String(value); },
    getAttribute(name) {
      return Object.prototype.hasOwnProperty.call(this.attrs, name) ? this.attrs[name] : null;
    },
    removeAttribute(name) { delete this.attrs[name]; },
  };
  const view = { getAttribute(name) { return name === "data-id" ? "doc-1" : null; } };
  const document = {
    readyState: "complete",
    body: {},
    getElementById(id) {
      if (id === "doc-view") return view;
      if (id === "saveStatus") return status;
      return null;
    },
    querySelector(selector) { return selector.indexOf("article") >= 0 ? article : null; },
    querySelectorAll() { return []; },
    addEventListener() {},
  };
  const calls = [];
  const local = [];
  const observers = [];
  class MutationObserver {
    constructor(callback) { this.callback = callback; observers.push(this); }
    observe() {}
  }
  const sandbox = {
    console, Promise, document, MutationObserver, Event: class Event {
      constructor(type, init) { this.type = type; this.bubbles = !!(init && init.bubbles); }
    },
    docsWriteRequest(url, options) {
      calls.push({ url, options });
      const spec = queue.length > 1 ? queue.shift() : queue[0] || { status: 500, body: {} };
      return Promise.resolve({
        status: spec.status,
        ok: spec.status >= 200 && spec.status < 300,
        json: () => Promise.resolve(spec.body === undefined ? null : spec.body),
      });
    },
    fetch() { throw new Error("history must use docsWriteRequest, not raw fetch"); },
    gbFormat(action) { local.push(action); },
    docsSanitizeHtml(value) { return String(value); },
    docsT(key, fallback) { return fallback || key; },
    setSaveStatus(text, isError) {
      status.textContent = text;
      status.isError = !!isError;
      status.removeAttribute("data-conflict");
    },
    setSaveConflictStatus(text) {
      status.textContent = text;
      status.setAttribute("data-conflict", "1");
    },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(HISTORY_SRC, sandbox, { filename: "11_history_server.js" });
  observers[0].callback();
  return { sandbox, article, status, calls, local, view };
}

function parseBody(call) { return JSON.parse(call.options.body); }

async function testUndoRedoRestorePostRoutesAndRestoredState() {
  const h = harness([
    { status: 200, body: { id: "doc-1", title: "Report", content: "<p>old</p>", version: 5 } },
    { status: 200, body: { id: "doc-1", title: "Report", content: "<p>new</p>", version: 8 } },
    { status: 200, body: { id: "doc-1", title: "Report", content: "<p>v2</p>", version: 2 } },
  ]);

  let prevented = false;
  h.article.handlers.keydown({
    ctrlKey: true, metaKey: false, shiftKey: false, key: "z",
    preventDefault() { prevented = true; },
  });
  await settle();
  assert.equal(prevented, true, "Ctrl+Z is handled by Docs history");
  assert.equal(h.calls.length, 1);
  assert.equal(h.calls[0].url, "/api/docs/history");
  assert.equal(h.calls[0].options.method, "POST", "history action must be POST");
  assert.equal(h.calls[0].options.headers["Content-Type"], "application/json");
  assert.deepEqual(parseBody(h.calls[0]), {
    id: "doc-1", action: "undo", expected_version: 7,
  });
  assert.equal(h.article.innerHTML, "<p>old</p>", "restored body is applied");
  assert.ok(h.article.events.includes("input"), "restored body is marked as a local edit");
  assert.equal(h.article.dataset.historyState, "restored");
  assert.equal(h.article.dataset.historyAction, "undo");
  assert.equal(h.article.dataset.serverVersion, "7",
    "restored snapshot version must not overwrite the saved server base");
  assert.equal(h.local.length, 0, "server restore does not also run local undo");
  assert.equal(h.status.textContent, "restored", "restored state is shown honestly");
  assert.equal(h.status.getAttribute("data-history-state"), "undo");
  assert.equal(h.status.getAttribute("data-conflict"), null);

  h.article.handlers.keydown({
    ctrlKey: true, metaKey: false, shiftKey: false, key: "y",
    preventDefault() {},
  });
  await settle();
  assert.equal(h.calls.length, 2);
  assert.deepEqual(parseBody(h.calls[1]), {
    id: "doc-1", action: "redo", expected_version: 7,
  });
  assert.equal(h.article.innerHTML, "<p>new</p>");

  h.sandbox.GBDocsServerHistory.restore(2);
  await settle();
  assert.equal(h.calls.length, 3);
  assert.equal(h.calls[2].options.method, "POST");
  assert.deepEqual(parseBody(h.calls[2]), {
    id: "doc-1", action: "restore", expected_version: 7, version: 2,
  });
  assert.equal(h.article.innerHTML, "<p>v2</p>");
  assert.equal(h.article.dataset.serverVersion, "7");
  assert.equal(h.local.length, 0);
}

async function testConflictIsHonestAndDoesNotFallBackLocally() {
  const h = harness([{
    status: 409,
    body: {
      code: "doc_save_version_conflict",
      error: "The document changed since this history snapshot was recorded",
      expected_version: 7,
      current_version: 8,
    },
  }]);
  h.article.innerHTML = "<p>mine</p>";
  h.article.handlers.keydown({
    ctrlKey: true, metaKey: false, shiftKey: false, key: "z",
    preventDefault() {},
  });
  await settle();
  assert.equal(h.calls.length, 1);
  assert.equal(h.calls[0].options.method, "POST");
  assert.equal(h.article.innerHTML, "<p>mine</p>", "conflict leaves the editor body intact");
  assert.equal(h.local.length, 0, "a conflict is not silently hidden behind local undo");
  assert.equal(h.status.getAttribute("data-conflict"), "1");
  assert.equal(h.status.getAttribute("data-history-state"), "conflict");
  assert.ok(/Conflict/.test(h.status.textContent), "conflict is shown honestly: " + h.status.textContent);
  assert.ok(!/saved/i.test(h.status.textContent), "conflict never says saved");
}

async function testEmptyHistoryAndAuthFailureKeepLocalFallback() {
  const empty = harness([{ status: 204, body: null }]);
  empty.article.handlers.keydown({
    ctrlKey: true, metaKey: false, shiftKey: false, key: "z",
    preventDefault() {},
  });
  await settle();
  assert.deepEqual(empty.local, ["undo"], "204 nothing-to-walk keeps local undo");
  assert.equal(empty.article.innerHTML, "<p>current</p>");

  const denied = harness([{ status: 403, body: { code: "csrf_validation_failed" } }]);
  denied.article.handlers.keydown({
    ctrlKey: true, metaKey: false, shiftKey: false, key: "z",
    preventDefault() {},
  });
  await settle();
  assert.deepEqual(denied.local, ["undo"], "403 keeps the existing local fallback");
  assert.notEqual(denied.status.getAttribute("data-conflict"), "1");

  const restoreMissing = harness([{ status: 204, body: null }]);
  restoreMissing.sandbox.GBDocsServerHistory.restore(3);
  await settle();
  assert.equal(restoreMissing.calls[0].options.method, "POST");
  assert.deepEqual(parseBody(restoreMissing.calls[0]), {
    id: "doc-1", action: "restore", expected_version: 7, version: 3,
  });
  assert.deepEqual(restoreMissing.local, [], "restore never invokes local undo/redo");
}

function testStaticRouteContract() {
  assert.ok(HISTORY_SRC.includes('docsWriteRequest("/api/docs/history"'),
    "history uses the session/CSRF-aware helper on the Docs endpoint");
  assert.ok(/method:\s*"POST"/.test(HISTORY_SRC), "history requests are POST");
  assert.ok(!/method:\s*"GET"/.test(HISTORY_SRC), "history UI never probes with GET");
  assert.ok(HISTORY_SRC.includes("expected_version"), "history sends the loaded revision");
  assert.ok(HISTORY_SRC.includes("err.status === 409"), "409 conflicts are handled explicitly");
  assert.ok(HISTORY_SRC.includes("localHistory(action)"), "non-conflict failures keep local fallback");
}

(async function main() {
  testStaticRouteContract();
  await testUndoRedoRestorePostRoutesAndRestoredState();
  await testConflictIsHonestAndDoesNotFallBackLocally();
  await testEmptyHistoryAndAuthFailureKeepLocalFallback();
  console.log("issue 4684 docs history offline: PASS");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
