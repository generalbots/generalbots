#!/usr/bin/env node
"use strict";

/*
 * #4128 — the Docs collaboration retry surface outlived its editor.
 *
 * The status node was appended to document.body, so closing Docs left a red
 * "Collaboration unavailable / Retry" over Files. The shipped modules are run
 * in a Node vm over the tiny DOM:
 *   - js/collab-socket.js          (render helpers)
 *   - js/collab.js                 (status node, retry, teardown)
 *   - docs/modules/05_collab.js    (Docs host + gb-window-close wiring)
 *
 * Proves: the notice is visible inside the Docs window; closing the editor
 * removes it and leaves Files unobstructed; a late retry cannot recreate it;
 * reopening Docs can show a new notice while that editor is open.
 *
 * No browser, server, database or cargo.
 * Run: node botui/ui/suite/tests/issue_4128_docs_collab_retry_lifetime_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const SOCKET = fs.readFileSync(path.join(SUITE, "js/collab-socket.js"), "utf8");
const COLLAB = fs.readFileSync(path.join(SUITE, "js/collab.js"), "utf8");
const DOCS_COLLAB = fs.readFileSync(path.join(SUITE, "docs/modules/05_collab.js"), "utf8");

let checks = 0;
function check(condition, label) {
  assert(condition, label);
  checks += 1;
}

const DESKTOP = `
  <div id="desktop-content">
    <div id="window-files" class="window-element-glass">
      <div id="window-body-files" class="window-body-glass">
        <div class="gb-window-content"><div class="drive-app" data-gb-app="drive">Files</div></div>
      </div>
    </div>
    <div id="window-docs" class="window-element-glass">
      <div id="window-body-docs" class="window-body-glass">
        <div class="gb-window-content">
          <div class="gb-app docs-app" data-gb-app="docs">
            <div class="collaborators" id="collaborators"></div>
            <div id="typing-indicator"></div>
            <article contenteditable="true" data-doc-id="doc-42"></article>
          </div>
        </div>
      </div>
    </div>
  </div>`;

function docsWindow(id) {
  return `
    <div id="window-${id}" class="window-element-glass">
      <div id="window-body-${id}" class="window-body-glass">
        <div class="gb-window-content">
          <div class="gb-app docs-app" data-gb-app="docs">
            <div class="collaborators" id="collaborators"></div>
            <div id="typing-indicator"></div>
            <article contenteditable="true" data-doc-id="doc-42"></article>
          </div>
        </div>
      </div>
    </div>`;
}

function storage() {
  const values = Object.create(null);
  return {
    getItem: (key) => (key in values ? values[key] : null),
    setItem: (key, value) => { values[key] = String(value); },
    removeItem: (key) => { delete values[key]; }
  };
}

function boot() {
  const document = createDocument();
  document.body.innerHTML = DESKTOP;

  const sockets = [];
  let timerId = 0;
  const timers = new Map();
  function setTimeoutStub(fn, ms) {
    const id = ++timerId;
    timers.set(id, { fn: fn, ms: ms });
    return id;
  }
  function clearTimeoutStub(id) { timers.delete(id); }
  function runTimers() {
    const pending = Array.from(timers.values());
    timers.clear();
    pending.forEach((timer) => timer.fn());
    return pending.length;
  }

  function FakeWebSocket(url) {
    this.url = String(url);
    this.readyState = 0;
    this.listeners = Object.create(null);
    sockets.push(this);
  }
  FakeWebSocket.prototype.addEventListener = function (type, fn) {
    (this.listeners[type] || (this.listeners[type] = [])).push(fn);
  };
  FakeWebSocket.prototype.send = function () {};
  FakeWebSocket.prototype.close = function () {
    if (this.readyState === 3) return;
    this.readyState = 3;
    const event = { code: this.closeCode || 1000, reason: this.closeReason || "" };
    (this.listeners.close || []).forEach((fn) => fn.call(this, event));
  };

  const sandbox = {
    document: document,
    console: console,
    Map: Map,
    Set: Set,
    Math: Math,
    JSON: JSON,
    Date: Date,
    Promise: Promise,
    setTimeout: setTimeoutStub,
    clearTimeout: clearTimeoutStub,
    setInterval: setTimeoutStub,
    clearInterval: clearTimeoutStub,
    localStorage: storage(),
    sessionStorage: storage(),
    WebSocket: FakeWebSocket,
    MutationObserver: function () { this.observe = function () {}; },
    navigator: { onLine: true },
    location: { protocol: "http:", host: "localhost:3000" },
    fetch: function () {
      return Promise.resolve({ ok: true, json: function () { return Promise.resolve({}); } });
    },
    gbLogError: function () {}
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;

  vm.runInNewContext(SOCKET, sandbox, { filename: "collab-socket.js" });
  vm.runInNewContext(COLLAB, sandbox, { filename: "collab.js" });
  vm.runInNewContext(DOCS_COLLAB, sandbox, { filename: "05_collab.js" });
  sandbox.initCollab();

  return { document, sandbox, sockets, runTimers };
}

function closeWindow(context, id) {
  const host = context.document.getElementById("window-" + id);
  if (host) host.remove();
  context.document.dispatchEvent({ type: "gb-window-close", detail: { id: id } });
}

function statusOf(document) {
  return document.getElementById("gb-collab-status");
}

const context = boot();
const document = context.document;
const gb = context.sandbox.window.GBCollab;

/* --- 1. connected Docs editor ----------------------------------------- */
check(!!gb, "GBCollab is installed");
check(gb.docId === "doc-42", "Docs connected to the rendered article id");
check(context.sockets.length === 1, "one collaboration socket was opened");

/* --- 2. terminal failure shows the retry inside the editor ------------- */
gb._scheduleReconnect({ code: 1008, reason: "policy" });
const shown = statusOf(document);
const docsBody = document.getElementById("window-body-docs");
check(!!shown, "a terminal failure renders the retry surface");
check(shown.parentNode === docsBody, "the retry surface lives inside the Docs window body");
check(shown.parentNode !== document.body, "the retry surface is not a page-level overlay");
check(shown.style.position === "absolute", "a window-hosted notice uses absolute placement");
check(shown.querySelector(".gb-collab-status-text").textContent === "Collaboration unavailable",
  "the notice names the collaboration failure");
const retry = shown.querySelector(".gb-collab-retry");
check(!!retry && retry.textContent === "Retry", "the notice offers a working retry control");
check(document.getElementById("window-files").querySelector("#gb-collab-status") === null,
  "Files carries no collaboration notice while Docs is open");

/* --- 3. closing the editor retires its surface ------------------------ */
closeWindow(context, "docs");
check(gb.disposed === true, "closing Docs disposes the collaboration instance");
check(gb.isConnected() === false, "closing Docs drops the collaboration connection");
check(statusOf(document) === null, "closing Docs removes the retry surface");
const files = document.getElementById("window-files");
const filesBody = document.getElementById("window-body-files");
check(!!files && !!filesBody, "Files stays mounted after Docs closes");
check(filesBody.children.filter((child) => child.nodeType === 1).length === 1,
  "Files body keeps only its own content");
check(filesBody.querySelector(".gb-collab-status") === null,
  "the bottom-right retry no longer obstructs Files");
check(filesBody.querySelector(".gb-collab-retry") === null, "no orphaned Retry button remains over Files");

/* --- 4. a late retry/close cannot revive the notice ------------------- */
const socketsAfterClose = context.sockets.length;
gb._scheduleReconnect({ code: 1006, reason: "policy denied" });
gb._showUnavailable();
context.runTimers();
check(statusOf(document) === null, "late retry callbacks never recreate the notice");
check(context.sockets.length === socketsAfterClose, "late retry callbacks never reopen a socket");

/* --- 5. reopening Docs scopes a fresh notice to the new editor --------- */
const desktop = document.getElementById("desktop-content");
const wrapper = document.createElement("div");
wrapper.innerHTML = docsWindow("docs");
desktop.appendChild(wrapper.querySelector("#window-docs"));
context.sandbox.window.docsSyncCollab();
check(gb.disposed === false, "reopening Docs revives the collaboration instance");
check(context.sockets.length === socketsAfterClose + 1, "reopening Docs opens a fresh socket");
const fresh = context.sockets[socketsAfterClose];
(fresh.listeners.open || []).forEach((fn) => fn.call(fresh));
const stale = context.sockets[0];
(stale.listeners.close || []).forEach((fn) => fn.call(stale, { code: 1008, reason: "policy" }));
check(statusOf(document) === null, "a late close from the retired socket cannot recreate the notice");
check(gb.isConnected() === true && context.sockets.length === socketsAfterClose + 1,
  "a late close from the retired socket cannot disturb the reopened editor");
gb._scheduleReconnect({ code: 1008, reason: "policy" });
const again = statusOf(document);
check(!!again, "reopened Docs can show its own retry surface again");
check(again.parentNode === document.getElementById("window-body-docs"),
  "the new surface belongs to the new Docs window body");

/* --- 6. closing again retires only its own notice --------------------- */
closeWindow(context, "docs");
check(statusOf(document) === null, "closing the reopened Docs removes the new surface");
check(document.getElementById("window-files").querySelector(".gb-collab-status") === null,
  "Files remains unobstructed after the second close");
check(gb.disposed === true, "the second close also retires the collaboration instance");

console.log("PASS issue_4128_docs_collab_retry_lifetime_offline (" + checks + " checks)");
