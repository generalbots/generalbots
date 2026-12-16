#!/usr/bin/env node
"use strict";

/*
 * #3866 — the Docs startup path printed the request it called and the status
 * it got ("Docs failed to load: /api/docs/list -> 401") into the file status
 * line. The copy named an internal endpoint, exposed a transport code and
 * offered no way back, while the document stayed editable.
 *
 * Startup now keeps a category (auth / unavailable / notFound) and the file
 * area renders localized guidance next to a recovery action: a sign-in link
 * for 401/403, a retry for offline/503. The save status keeps describing
 * saving only, and the article is never replaced by a blank document.
 *
 * Runs the shipped docs/modules/00b_load_state.js and 00_boot.js in a Node vm
 * over tests/lib/mini_dom.js, with synthetic HTTP for 401, 403, 503, a network
 * failure, a late response and a successful retry.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3866_docs_startup_recovery_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const MODULES = path.join(SUITE, "docs/modules");
const SIGN_IN_BASE = "http://localhost:5000";
let passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function equal(actual, expected, label) {
  assert.strictEqual(actual, expected, label);
}

/* The catalog is the source of the copy: any hardcoded literal would show up
 * as English text instead of the key marker. */
function docsT(key) {
  return "T:" + key;
}

function flush() {
  return new Promise((resolve) => setImmediate(resolve));
}

async function settled() {
  for (let index = 0; index < 16; index += 1) await flush();
}

function reply(status, body) {
  return {
    ok: status >= 200 && status < 300,
    status,
    json: () => Promise.resolve(body),
    text: () => Promise.resolve(body)
  };
}

function MemoryStorage() {
  this.data = {};
}
MemoryStorage.prototype.getItem = function (key) {
  return Object.prototype.hasOwnProperty.call(this.data, key) ? this.data[key] : null;
};
MemoryStorage.prototype.setItem = function (key, value) { this.data[key] = String(value); };
MemoryStorage.prototype.removeItem = function (key) { delete this.data[key]; };

function startApp(config) {
  const cfg = config || {};
  const document = createDocument();
  const content = document.createElement("div");
  content.id = "docs-content";
  const article = document.createElement("article");
  article.setAttribute("contenteditable", "true");
  article.innerHTML = "<p>QA</p>";
  content.appendChild(article);
  document.body.appendChild(content);

  const files = document.createElement("div");
  files.id = "sidebar-files";
  document.body.appendChild(files);

  const title = document.createElement("input");
  title.id = "docTitle";
  document.body.appendChild(title);

  const saveStatus = document.createElement("span");
  saveStatus.id = "saveStatus";
  document.body.appendChild(saveStatus);

  const calls = [];
  const handlers = (cfg.requests || []).slice();
  const statuses = [];
  const logs = { log: [], warn: [], error: [] };

  function fetchImpl(url) {
    calls.push(url);
    const handler = handlers.shift();
    if (!handler) throw new Error("unexpected request: " + url);
    return Promise.resolve(handler(url));
  }

  const sandbox = {
    window: null,
    document,
    URLSearchParams,
    encodeURIComponent,
    Promise,
    Object,
    Array,
    String,
    Number,
    RegExp,
    Math,
    JSON,
    Map,
    Error,
    setTimeout: () => 0,
    clearTimeout() {},
    localStorage: new MemoryStorage(),
    sessionStorage: new MemoryStorage(),
    docsT,
    setSaveStatus(text, isError) { statuses.push({ text: text, isError: !!isError }); },
    ensureDocArticle() {
      const fresh = document.createElement("article");
      fresh.setAttribute("contenteditable", "true");
      document.getElementById("docs-content").appendChild(fresh);
      return fresh;
    },
    docsEnsureArticleDocId() { return "new-doc"; },
    fetch: fetchImpl,
    console: {
      log: (...args) => logs.log.push(args.join(" ")),
      warn: (...args) => logs.warn.push(args.join(" ")),
      error: (...args) => logs.error.push(args.join(" "))
    }
  };
  sandbox.window = sandbox;
  sandbox.window.location = {
    href: cfg.href || "http://localhost:3000/docs",
    origin: "http://localhost:3000",
    search: cfg.search || ""
  };
  sandbox.GB_LOGIN_URL = cfg.loginUrl === undefined ? SIGN_IN_BASE : cfg.loginUrl;
  sandbox.__gbAppParams__ = cfg.params || {};

  vm.createContext(sandbox);
  for (const name of ["00b_load_state.js", "00_boot.js"]) {
    const file = path.join(MODULES, name);
    vm.runInContext(fs.readFileSync(file, "utf8"), sandbox, { filename: file });
  }

  return { document, article, files, title, saveStatus, calls, handlers, statuses, logs, sandbox };
}

function fileState(app) {
  return app.files.querySelector("[data-docs-file-state]");
}

function message(app) {
  return app.files.querySelector(".docs-file-state-message");
}

function action(app) {
  return app.files.querySelector(".docs-file-recovery-action");
}

function userFacing(app) {
  return [
    app.files.textContent,
    app.statuses.map((entry) => entry.text).join(" | "),
    app.logs.log.join(" | "),
    app.logs.warn.join(" | "),
    app.logs.error.join(" | ")
  ].join(" | ");
}

/* The endpoint and the code never reach the user's copy or a log line. */
function assertNoInternals(app, label) {
  const copy = userFacing(app);
  check(!/\/api\//.test(copy), label + ": no request path in copy or log");
  check(!/\b(401|403|404|500|503)\b/.test(copy), label + ": no HTTP status in copy or log");
}

function assertRecoveryShape(app, kind, label) {
  const state = fileState(app);
  check(!!state, label + ": the file area renders a recovery state");
  if (!state) return;
  equal(state.getAttribute("data-docs-file-state"), kind, label + ": recovery category is " + kind);
  equal(state.getAttribute("role"), "status", label + ": recovery is a status region");
  equal(state.getAttribute("aria-live"), "polite", label + ": recovery is a polite live region");
  const button = action(app);
  check(!!button, label + ": recovery offers an action");
  if (!button) return;
  equal(button.style.minHeight, "36px", label + ": the action keeps a touch-sized target");
}

function assertArticleIntact(app, label) {
  equal(app.article.innerHTML, "<p>QA</p>", label + ": the edited article is not overwritten");
  equal(app.article.getAttribute("contenteditable"), "true", label + ": the article stays editable");
  check(app.article.isConnected, label + ": the article stays in the document");
}

function assertNoNewDocument(app, label) {
  check(
    !app.calls.some((url) => url.indexOf("/api/docs/new") === 0),
    label + ": a failed startup creates no blank document"
  );
}

async function authCase(status) {
  const app = startApp({
    href: "http://localhost:3000/docs?app=docs",
    search: "",
    params: { id: "doc-9" },
    requests: [() => reply(status)]
  });
  await settled();

  const label = String(status);
  equal(app.calls.length, 1, label + ": only the document list is requested");
  assertRecoveryShape(app, "auth", label);
  equal(message(app).textContent, "T:docs-auth-required", label + ": the guidance uses the catalog");
  const link = action(app);
  equal(link.tagName, "A", label + ": the session expiry offers a link");
  equal(link.textContent, "T:docs-sign-in", label + ": the link is labelled from the catalog");
  const href = link.getAttribute("href");
  check(href.indexOf(SIGN_IN_BASE + "?redirect=") === 0, label + ": the link targets the login page");
  equal(
    decodeURIComponent(href.split("?redirect=")[1]),
    "http://localhost:3000/docs?app=docs&id=doc-9",
    label + ": the link returns to the intended document"
  );
  assertArticleIntact(app, label);
  assertNoNewDocument(app, label);
  equal(app.statuses.length, 0, label + ": the save status does not report a load failure");
  assertNoInternals(app, label);

  /* A transient toast must not remove the way back. */
  app.sandbox.setSaveStatus("Saved", false);
  assertRecoveryShape(app, "auth", label + " after a toast");
}

async function retryCase(kind, first) {
  const app = startApp({ requests: [first] });
  await settled();

  assertRecoveryShape(app, "unavailable", kind);
  equal(message(app).textContent, "T:docs-load-failed", kind + ": the guidance uses the catalog");
  const button = action(app);
  equal(button.tagName, "BUTTON", kind + ": a connectivity failure offers a retry button");
  equal(button.getAttribute("type"), "button", kind + ": the retry is a real button");
  equal(button.textContent, "T:docs-retry", kind + ": the retry is labelled from the catalog");
  assertNoNewDocument(app, kind);
  equal(app.statuses.length, 0, kind + ": the save status does not report a load failure");
  assertNoInternals(app, kind);

  /* One activation of the control sends exactly one retry. */
  app.handlers.push(() => reply(503));
  button.click();
  await settled();
  equal(app.calls.length, 2, kind + ": the retry sends one request");
  assertRecoveryShape(app, "unavailable", kind + " after a failed retry");
  assertNoNewDocument(app, kind + " after a failed retry");
  assertNoInternals(app, kind + " after a failed retry");
  return app;
}

async function lateResponseCase() {
  const app = startApp({ requests: [() => Promise.reject(new Error("offline"))] });
  await settled();
  const button = action(app);
  equal(button.tagName, "BUTTON", "late response: the retry button is the recovery action");

  let releaseFirstRetry;
  app.handlers.push(() => new Promise((resolve) => { releaseFirstRetry = resolve; }));
  app.handlers.push(() => reply(200, [{ id: "doc-1", title: "A" }]));
  app.handlers.push(() => reply(200, '<button data-doc-id="doc-1">A</button>'));

  button.click();
  button.click();
  await settled();

  equal(app.calls.length, 4, "two activations send two list requests and one fragment request");
  check(!fileState(app), "the newest activation clears the recovery state");
  check(!!app.document.querySelector("[data-doc-id]"), "the newest activation renders the file list");

  /* The older retry answers late: it must not replace the editor or create a
   * document of its own. */
  releaseFirstRetry(reply(200, []));
  await settled();
  equal(app.calls.length, 4, "a late list response triggers no further request");
  assertNoNewDocument(app, "late response");
  check(!fileState(app), "a late response does not restore the recovery state");
  assertNoInternals(app, "late response");
}

async function loadingCase() {
  const app = startApp({ requests: [() => new Promise(() => {})] });
  const state = fileState(app);
  check(!!state, "loading: the file area announces progress");
  equal(state.getAttribute("data-docs-file-state"), "loading", "loading: the announcement is a load state");
  equal(state.getAttribute("role"), "status", "loading: it is a status region");
  equal(state.getAttribute("aria-live"), "polite", "loading: the announcement is polite");
  equal(message(app).textContent, "T:docs-loading", "loading: the announcement uses the catalog");
  equal(action(app), null, "loading: no recovery action before the request settles");
  assertNoInternals(app, "loading");
}

async function successCase() {
  const app = startApp({
    requests: [
      () => reply(200, [{ id: "doc-1", title: "A" }]),
      () => reply(200, '<button data-doc-id="doc-1">A</button>')
    ]
  });
  await settled();
  check(!fileState(app), "success: no recovery state remains");
  check(!!app.document.querySelector("[data-doc-id]"), "success: the file list is rendered");
  assertNoNewDocument(app, "success");
  equal(app.statuses.length, 0, "success: the save status stays untouched");
}

async function emptyListCase() {
  const app = startApp({
    requests: [
      () => reply(200, []),
      () => reply(200, { id: "doc-2", title: "Untitled", content: "" }),
      () => reply(200, "")
    ]
  });
  await settled();
  check(app.calls.indexOf("/api/docs/new") !== -1, "empty list: the document is created after a success");
  check(!fileState(app), "empty list: no recovery state remains");
}

async function main() {
  await loadingCase();
  await authCase(401);
  await authCase(403);
  await retryCase("offline", () => Promise.reject(new Error("offline")));
  await retryCase("503", () => reply(503));
  await lateResponseCase();
  await successCase();
  await emptyListCase();
  console.log("\n" + passed + " checks passed — #3866 docs startup recovery");
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
