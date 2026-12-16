#!/usr/bin/env node
"use strict";

/*
 * #4157 — the mobile Docs Files drawer stayed entirely blank: no list, no
 * loading announcement, no empty message and no retry action.
 *
 * Root cause: Docs and Sheets both render a Files panel with the same
 * `#sidebar-files` id. Docs looked its panel up with document.getElementById,
 * so whenever a Sheet window was already mounted the loader painted that
 * sibling panel and the visible Docs drawer stayed empty. Every lookup now
 * starts at the Docs app, and the panel always ends in a list, an empty
 * message or a recovery action.
 *
 * Runs the shipped 00b_load_state.js / 00c_sidebar_row.js / 00_boot.js in a
 * Node vm over tests/lib/mini_dom.js, with a foreign Sheet-style panel first
 * in the document. No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_4157_docs_mobile_files_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const REPO = path.resolve(SUITE, "..", "..", "..");
const MODULES = path.join(SUITE, "docs/modules");
const BOOT = path.join(MODULES, "00_boot.js");
const LOAD_STATE = path.join(MODULES, "00b_load_state.js");
const ROWS = path.join(MODULES, "00c_sidebar_row.js");
const EVENTS = path.join(MODULES, "06_events.js");
const READONLY = path.join(MODULES, "15_readonly.js");
const NAV_PANE = path.join(MODULES, "20_nav_pane.js");
const HTML = path.join(SUITE, "docs/docs.html");
const MOBILE_CSS = path.join(SUITE, "docs/docs-mobile.css");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const KEYS = [
  "docs-loading",
  "docs-load-failed",
  "docs-retry",
  "docs-auth-required",
  "docs-sign-in",
  "docs-no-documents-yet"
];

let passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function equal(actual, expected, label) {
  assert.strictEqual(actual, expected, label);
}

function read(file) {
  return fs.readFileSync(file, "utf8");
}

function reply(status, body) {
  return {
    ok: status >= 200 && status < 300,
    status,
    json: () => Promise.resolve(body),
    text: () => Promise.resolve(body),
    headers: { get: () => null }
  };
}

function flush() {
  return new Promise((resolve) => setImmediate(resolve));
}

async function settled() {
  for (let index = 0; index < 24; index += 1) await flush();
}

function MemoryStorage() {
  this.data = {};
}
MemoryStorage.prototype.getItem = function (key) {
  return Object.prototype.hasOwnProperty.call(this.data, key) ? this.data[key] : null;
};
MemoryStorage.prototype.setItem = function (key, value) { this.data[key] = String(value); };
MemoryStorage.prototype.removeItem = function (key) { delete this.data[key]; };

function docsT(key) { return "T:" + key; }

/* The fixture mirrors the desktop document: a Sheet-style Files panel is in
 * the page first, then the Docs app with its own panel of the same id. */
function startApp(config) {
  const cfg = config || {};
  const document = createDocument();

  const foreign = document.createElement("div");
  foreign.className = "sidebar-content";
  foreign.id = "sidebar-files";
  foreign.setAttribute("data-sidebar-content", "files");
  document.body.appendChild(foreign);

  const app = document.createElement("div");
  app.className = "docs-app";
  app.id = "docs-app";
  document.body.appendChild(app);

  const tabs = document.createElement("div");
  tabs.className = "sidebar-tabs";
  app.appendChild(tabs);
  const filesTab = document.createElement("button");
  filesTab.className = "sidebar-tab";
  filesTab.setAttribute("data-sidebar-tab", "files");
  tabs.appendChild(filesTab);
  const panelsTab = document.createElement("button");
  panelsTab.className = "sidebar-tab";
  panelsTab.setAttribute("data-sidebar-tab", "panels");
  tabs.appendChild(panelsTab);

  const files = document.createElement("div");
  files.className = "sidebar-content docs-files-body";
  files.id = "sidebar-files";
  files.setAttribute("data-sidebar-content", "files");
  app.appendChild(files);

  const panels = document.createElement("div");
  panels.className = "sidebar-content";
  panels.id = "sidebar-panels";
  panels.setAttribute("data-sidebar-content", "panels");
  app.appendChild(panels);

  const content = document.createElement("div");
  content.id = "docs-content";
  const article = document.createElement("article");
  article.className = "docs-doc-view";
  article.setAttribute("contenteditable", "true");
  article.innerHTML = "<p>QA</p>";
  content.appendChild(article);
  app.appendChild(content);

  const title = document.createElement("input");
  title.id = "docTitle";
  app.appendChild(title);

  const saveStatus = document.createElement("span");
  saveStatus.id = "saveStatus";
  app.appendChild(saveStatus);

  const calls = [];
  const handlers = (cfg.requests || []).slice();
  const statuses = [];
  const logs = { warn: [] };

  function fetchImpl(url, init) {
    calls.push({ url: url, init: init || {} });
    const handler = handlers.shift();
    if (!handler) throw new Error("unexpected request: " + url);
    return Promise.resolve(handler(url, init || {}));
  }

  const sandbox = {
    window: null,
    document,
    URL: { createObjectURL: () => "blob:test", revokeObjectURL: () => {} },
    URLSearchParams,
    encodeURIComponent,
    decodeURIComponent,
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
    Date,
    setTimeout: () => 0,
    clearTimeout() {},
    localStorage: new MemoryStorage(),
    sessionStorage: new MemoryStorage(),
    TITLE_BG: "var(--id-paper)",
    TITLE_COLOR: "var(--id-ink)",
    SIDEBAR_TAB_KEY: "docs_sidebar_tab",
    docsT,
    setSaveStatus(text, isError) { statuses.push({ text: text, isError: !!isError }); },
    ensureDocArticle() {
      const fresh = document.createElement("article");
      fresh.className = "docs-doc-view";
      fresh.setAttribute("contenteditable", "true");
      content.appendChild(fresh);
      return fresh;
    },
    docsEnsureArticleDocId() { return "new-doc"; },
    fetch: fetchImpl,
    console: {
      log: () => {},
      warn: (...args) => logs.warn.push(args.join(" ")),
      error: () => {}
    }
  };
  sandbox.window = sandbox;
  sandbox.window.location = {
    href: "http://localhost:3000/docs?app=docs",
    origin: "http://localhost:3000",
    search: ""
  };
  sandbox.GB_LOGIN_URL = "http://localhost:5000";
  sandbox.__gbAppParams__ = {};

  vm.createContext(sandbox);
  const modules = cfg.noRows
    ? ["00b_load_state.js", "00_boot.js"]
    : ["00b_load_state.js", "00c_sidebar_row.js", "00_boot.js"];
  for (const name of modules) {
    const file = path.join(MODULES, name);
    vm.runInContext(read(file), sandbox, { filename: file });
  }
  if (cfg.events) {
    vm.runInContext(read(EVENTS), sandbox, { filename: EVENTS });
  }

  return { document, foreign, app, files, panels, tabs, article, title, saveStatus, calls, handlers, statuses, logs, sandbox };
}

function state(app) {
  return app.files.querySelector("[data-docs-file-state]");
}

function action(app) {
  return app.files.querySelector(".docs-file-recovery-action");
}

function rows(app) {
  return app.files.querySelectorAll("[data-doc-id]");
}

function noBlank(app, label) {
  check(
    String(app.files.textContent).trim().length > 0 ||
      app.files.querySelectorAll("button, a, [data-docs-file-state]").length > 0,
    label + ": the Docs file panel is never blank"
  );
}

function click(node) {
  node.dispatchEvent({
    type: "click",
    target: node,
    preventDefault() {},
    stopPropagation() {}
  });
}

/* The Files/Panes tabs and the saved-tab restore stay inside the Docs window;
 * the sibling Sheet panel is never switched. */
function tabScopeCase() {
  const app = startApp({ events: true, requests: [() => new Promise(() => {})] });
  const filesTab = app.tabs.children[0];
  const panelsTab = app.tabs.children[1];
  click(filesTab);
  equal(app.files.style.display, "flex", "tab scope: the Docs Files panel is shown");
  equal(app.panels.style.display, "none", "tab scope: the Docs Panels panel is hidden");
  check(!app.foreign.style.display, "tab scope: the sibling panel is not switched");

  app.sandbox.sessionStorage.setItem("docs_sidebar_tab", "panels");
  app.sandbox.initSidebar();
  equal(app.files.style.display, "none", "tab restore: the Docs Files panel is hidden");
  equal(app.panels.style.display, "flex", "tab restore: the Docs Panels panel is shown");
  check(!app.foreign.style.display, "tab restore: the sibling panel is not switched");
  noBlank(app, "tab restore");
}

/* A fragment failure must fall back to the local list, never erase it, and
 * must leave the Sheet-style sibling panel untouched. */
async function fragmentFailureCase() {
  const app = startApp({
    requests: [
      () => reply(200, [{ id: "doc-1", title: "Alpha" }, { id: "doc-2", title: "Beta" }]),
      () => reply(503, "")
    ]
  });
  await settled();

  equal(rows(app).length, 2, "fragment failure: both documents render");
  check(app.files.textContent.indexOf("Alpha") >= 0, "fragment failure: the title is readable");
  equal(app.foreign.children.length, 0, "fragment failure: the Sheet-style panel is untouched");
  equal(app.foreign.textContent, "", "fragment failure: the sibling panel stays empty");
  noBlank(app, "fragment failure");
  equal(app.calls.length, 2, "fragment failure: one list and one fragment request");
}

/* A 200 with an empty body must not paint an empty panel. */
async function emptyFragmentCase() {
  const app = startApp({
    requests: [
      () => reply(200, [{ id: "doc-1", title: "Alpha" }]),
      () => reply(200, "   ")
    ]
  });
  await settled();
  equal(rows(app).length, 1, "empty fragment: the local list renders");
  equal(app.foreign.children.length, 0, "empty fragment: the sibling panel is untouched");
  noBlank(app, "empty fragment");
}

/* The optional row renderer must not be the only thing between a response and
 * a visible list. */
async function noRowsModuleCase() {
  const app = startApp({
    noRows: true,
    requests: [
      () => reply(200, [{ id: "doc-7", title: "Seven" }]),
      () => Promise.reject(new Error("offline"))
    ]
  });
  await settled();
  equal(rows(app).length, 1, "no rows module: the minimal list renders");
  check(app.files.textContent.indexOf("Seven") >= 0, "no rows module: the title is readable");
  noBlank(app, "no rows module");
}

/* A failed list request offers a retry, and the retry paints this window. */
async function failedListCase() {
  const app = startApp({ requests: [() => reply(503, "")] });
  await settled();

  const region = state(app);
  check(!!region, "failed list: the panel renders a state");
  equal(region.getAttribute("data-docs-file-state"), "unavailable", "failed list: state is retryable");
  equal(region.getAttribute("role"), "status", "failed list: the state is a status region");
  equal(region.getAttribute("aria-live"), "polite", "failed list: the state is a polite live region");
  const button = action(app);
  check(!!button, "failed list: a recovery action exists");
  equal(button.textContent, "T:docs-retry", "failed list: the retry is localized");
  equal(app.foreign.children.length, 0, "failed list: the sibling panel is untouched");
  noBlank(app, "failed list");

  app.handlers.push(() => reply(200, [{ id: "doc-3", title: "Gamma" }]));
  app.handlers.push(() => reply(503, ""));
  button.click();
  await settled();

  equal(app.calls.length, 3, "failed list: one activation sends one retry");
  equal(rows(app).length, 1, "failed list: the retry renders this window's list");
  check(app.files.textContent.indexOf("Gamma") >= 0, "failed list: the retried title is readable");
  check(!state(app), "failed list: the retry clears the recovery state");
  equal(app.foreign.children.length, 0, "failed list: the retry still leaves the sibling alone");
}

/* Opening the drawer while the list is still in flight announces progress. */
function loadingCase() {
  const app = startApp({ requests: [() => new Promise(() => {})] });
  const region = state(app);
  check(!!region, "loading: the panel announces progress");
  equal(region.getAttribute("data-docs-file-state"), "loading", "loading: the state is loading");
  equal(region.getAttribute("role"), "status", "loading: the announcement is a status region");
  equal(region.getAttribute("aria-live"), "polite", "loading: the announcement is polite");
  check(region.textContent.indexOf("T:docs-loading") >= 0, "loading: the copy is localized");
  equal(app.foreign.children.length, 0, "loading: the sibling panel is untouched");
}

/* An account with no documents ends in an explicit empty message. */
async function emptyAccountCase() {
  const app = startApp({
    requests: [
      () => reply(200, []),
      () => reply(200, { id: "doc-new", title: "Untitled", content: "" }),
      () => reply(200, '<article class="docs-doc-view">x</article>')
    ]
  });
  await settled();

  check(app.files.textContent.indexOf("T:docs-no-documents-yet") >= 0,
    "empty account: the empty message is explicit");
  check(!state(app), "empty account: no recovery state remains");
  equal(app.foreign.children.length, 0, "empty account: the sibling panel is untouched");
  noBlank(app, "empty account");
}

function staticContracts() {
  const html = read(HTML);
  check(
    /id="sidebar-files"[^>]*data-sidebar-content="files"|data-sidebar-content="files"[^>]*id="sidebar-files"/.test(html),
    "docs.html: the Docs panel remains addressable by its data attribute"
  );
  check(/class="sidebar-content docs-files-body"/.test(html),
    "docs.html: the Docs panel carries its own class");

  const css = read(MOBILE_CSS);
  const bounded = (css.match(/\.docs-sidebar \.docs-files-body \{ min-block-size: 0; overflow-y: auto; \}/g) || []).length;
  equal(bounded, 2, "docs-mobile.css: the drawer and container pane bound the list twice");
  equal((css.match(/\.docs-sidebar \.sidebar-content \{ min-block-size: 0; \}/g) || []).length, 2,
    "docs-mobile.css: both compact layouts keep the flex remainder shrinkable");

  const load = read(LOAD_STATE);
  check(load.indexOf("function docsSidebarScope()") >= 0, "load state defines the Docs scope");
  check(load.indexOf("function docsSidebarPanel(which)") >= 0, "load state defines the scoped panel lookup");
  check(load.indexOf("document.getElementById(\"docs-app\")") >= 0, "the scope starts at the Docs app");

  const boot = read(BOOT);
  check(boot.indexOf("docsSidebarPanel(\"files\")") >= 0, "boot uses the scoped panel lookup");
  check(boot.indexOf("renderLocalSidebar(host, items)") >= 0, "boot falls back to the local list");
  check(boot.indexOf("minimalSidebarHtml(items)") >= 0, "boot always renders a list");
  check(boot.indexOf("String(html).trim()") >= 0, "an empty fragment is not painted");
  check(boot.indexOf('var host = document.getElementById("sidebar-files")') < 0,
    "boot no longer addresses a global Sheet panel");

  const events = read(EVENTS);
  check(events.indexOf("docsSidebarScope()") >= 0, "tab events are scoped to the Docs window");
  check(events.indexOf('$$(".sidebar-tab")') < 0, "tab events no longer sweep every window");
  check(events.indexOf('$$(".sidebar-content")') < 0, "panel events no longer sweep every window");

  const readonly = read(READONLY);
  check(readonly.indexOf('docsSidebarPanel("files")') >= 0, "read-only clears the Docs panel");
  const nav = read(NAV_PANE);
  check(nav.indexOf('docsSidebarPanel("panels")') >= 0, "the nav pane opens the Docs panels");
  check(nav.indexOf('docsSidebarPanel("files")') >= 0, "the nav pane hides the Docs files panel");

  for (const locale of LOCALES) {
    const catalog = read(path.join(REPO, "botlib/locales", locale, "ui-apps-runtime.ftl"));
    for (const key of KEYS) {
      check(new RegExp("^" + key + "\\s*=", "m").test(catalog),
        "catalog " + locale + " carries " + key);
    }
  }
}

async function main() {
  staticContracts();
  loadingCase();
  tabScopeCase();
  await fragmentFailureCase();
  await emptyFragmentCase();
  await noRowsModuleCase();
  await failedListCase();
  await emptyAccountCase();
  console.log("\n" + passed + " checks passed — #4157 Docs drawer never blank");
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
