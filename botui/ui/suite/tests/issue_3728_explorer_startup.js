#!/usr/bin/env node
"use strict";

/*
 * #3728 — Explorer must schedule its classic modules as one ordered,
 * concurrent wave and must list the default Root location only once.
 *
 * Run: node botui/ui/suite/tests/issue_3728_explorer_startup.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const DRIVE = "botui/ui/suite/drive";
let passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}
function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

const loaderSource = read(DRIVE + "/drive-module-loader.js");
const base = "https://suite.test/suite/drive/drive.html";

function loaderSandbox() {
  const scripts = [];
  const elements = new Map();
  const content = {
    innerHTML: "",
    removeAttribute() {},
    querySelector(selector) {
      if (!elements.has(selector)) elements.set(selector, { addEventListener() {} });
      return elements.get(selector);
    },
  };
  const document = {
    baseURI: base,
    body: { appendChild(script) { scripts.push(script); } },
    createElement() { return { remove() {} }; },
    getElementById(id) { return id === "drive-content" ? content : null; },
    querySelector(selector) {
      return selector === 'meta[name="gb-version"]' ? { content: "7.7.7" } : null;
    },
  };
  const sandbox = {
    window: {
      location: { reload() {} },
      gbT(key, fallback) { return fallback || key; },
    },
    document,
    URL,
  };
  vm.createContext(sandbox);
  return { sandbox, scripts, content };
}

function flushLoader() {
  return new Promise(resolve => setImmediate(resolve));
}

async function checkModuleWaves() {
  const run = loaderSandbox();
  vm.runInContext(loaderSource, run.sandbox);
  const core = run.scripts.slice();
  const names = core.map(script => script.src);
  check(names.some(src => src.includes("06_render.js")), "the renderer starts in the core wave");
  check(names.every(src => !/08_preview|09_ai|14_quick_open|99_init/.test(src)),
    "preview, AI, Quick Open and initialization stay out of the core wave");
  check(core.every(script => script.async === false), "classic scripts execute in insertion order");
  check(core.every(script => !new URL(script.src).searchParams.has("_")), "no timestamp cache keys");
  const listAsset = new URL(names.find(src => src.includes("05_files.js")));
  check(listAsset.searchParams.get("v") === "2", "the existing version parameter is preserved");
  check(listAsset.searchParams.get("rev") === "7.7.7", "the existing query still carries the build revision");
  check(new URL(names[0]).searchParams.get("v") === "7.7.7", "the core uses a stable revision");

  vm.runInContext(loaderSource, run.sandbox);
  check(run.scripts.length === core.length, "reentry while loading does not duplicate core scripts");

  core.forEach(script => script.onload());
  await flushLoader();
  const init = run.scripts.at(-1);
  check(init.src.includes("99_init.js"), "initialization starts after every essential dependency");
  init.onload();
  await flushLoader();
  check(run.sandbox.window.__GB_DRIVE_MODULES_LOADED__, "successful initialization sets the loaded guard");

  const optional = run.sandbox.window.loadDriveFeature("preview");
  const preview = run.scripts.slice(core.length + 1);
  check(preview.length === 3 && preview.every(script => script.async === false),
    "requesting preview starts its own ordered wave");
  vm.runInContext(loaderSource, run.sandbox);
  check(run.scripts.length === core.length + 1 + preview.length,
    "reopening with preview pending does not repeat initialization");
  preview.forEach(script => script.onload());
  await optional;

  const failure = loaderSandbox();
  vm.runInContext(loaderSource, failure.sandbox);
  failure.scripts[0].onerror();
  check(failure.content.querySelector("button").textContent === "Retry",
    "an essential failure exposes Retry while the remaining scripts are pending");
  check(failure.content.innerHTML.includes('role="status"'), "failure has a live status");
  failure.scripts.slice(1).forEach(script => script.onload());
  await flushLoader();
  check(!failure.scripts.some(script => script.src.includes("99_init.js")),
    "a partial core wave cannot start initialization");
}

/* ── Root navigation: probe rows are reused, so /list is called once ─── */
async function rootNavigation(page, bucket, status = 200) {
  const calls = [];
  const rendered = [];
  const content = {
    attributes: new Map(),
    innerHTML: "",
    setAttribute(key, value) { this.attributes.set(key, value); },
    removeAttribute(key) { this.attributes.delete(key); },
    querySelector() { return {}; },
  };
  const sandbox = {
    window: {
      __INITIAL_BOT_NAME__: "acme",
      location: { pathname: "/acme/drive", search: "" },
      productConfig: {},
      GBSessionCompat: {
        headers: function (extra) { return Object.assign({}, extra || {}); },
      },
    },
    document: {
      getElementById: function (id) {
        return id === "drive-content" || id === "file-grid" ? content : null;
      },
      querySelectorAll: function () { return []; },
      addEventListener: function () {},
    },
    sessionStorage: { getItem: function () { return null; }, setItem: function () {} },
    localStorage: { getItem: function () { return null; } },
    URL,
    URLSearchParams,
    Headers,
    Date,
    console,
    fetch: async function (url) {
      calls.push(url);
      return {
        ok: status === 200,
        status,
        statusText: "OK",
        json: async function () { return page; },
      };
    },
    renderFiles: function (files) {
      rendered.push(files);
      content.innerHTML = "rows";
    },
    updateBreadcrumb: function () {},
    humanizeError: function (message) { return String(message || ""); },
    showNotification: function () {},
    gbT: function (key, fallback) { return fallback || key; },
  };
  sandbox.window.gbT = sandbox.gbT;
  vm.createContext(sandbox);
  [
    "01_state.js",
    "02_api.js",
    "03_utils.js",
    "04_discover.js",
    "05a_listing_guard.js",
    "05_files.js",
    "05_files_tabs.js",
  ].forEach(function (name) {
    const rel = DRIVE + "/modules/" + name;
    vm.runInContext(read(rel), sandbox, { filename: rel });
  });

  vm.runInContext('currentTab = TAB_BRANCHDRIVE', sandbox);
  if (bucket) vm.runInContext('userInfo.bucket = ' + JSON.stringify(bucket), sandbox);
  await sandbox.loadBranchDriveTab();
  return { calls, rendered, content, refresh: () => sandbox.loadFiles() };
}

(async function () {
  await checkModuleWaves();
  const folder = { name: "Reports", path: "acme.gbai/acme.gbdrive/Reports", is_dir: true };
  const first = await rootNavigation([folder]);
  const listCalls = first.calls.filter(function (url) {
    return url.indexOf("/api/files/list") === 0;
  });
  check(listCalls.length === 1,
    "the default Root navigation issues one /list request, got " + listCalls.length);
  check(first.rendered.length === 1, "the Root folder row is rendered once");
  check(first.rendered[0].length === 1 && first.rendered[0][0].name === "Reports",
    "the probe rows reach the first render");
  check(first.content.innerHTML === "rows", "the first render paints the content pane");

  const target = new URL(listCalls[0], base);
  check(target.searchParams.get("bucket") === "acme.gborg", "the list targets the org bucket");
  check(target.searchParams.get("path") === "acme.gbai/acme.gbdrive", "the list targets the Root page");
  check(target.searchParams.get("scope") === "bot", "the list keeps the bot scope");

  const empty = await rootNavigation([]);
  const emptyListCalls = empty.calls.filter(function (url) {
    return url.indexOf("/api/files/list") === 0;
  });
  check(emptyListCalls.length === 1, "an empty Root still issues one /list request");
  check(empty.rendered.length === 1 && empty.rendered[0].length === 0,
    "an empty folder renders the empty state, not a request failure");

  check(!empty.content.attributes.has("aria-busy"), "a successful empty page clears busy");

  await first.refresh();
  check(first.calls.filter(url => url.startsWith("/api/files/list?")).length === 2,
    "Refresh reads a new first page instead of replaying the discovery page");

  const known = await rootNavigation({ items: [folder], next_cursor: "next" }, "acme.gborg");
  check(known.calls.length === 1, "a known org bucket lists Root directly");
  check(known.rendered.length === 1 && known.rendered[0][0].name === "Reports",
    "a known org bucket paints the Root folder");

  const failure = await rootNavigation({ message: "Drive unavailable" }, "acme.gborg", 503);
  check(failure.rendered.length === 0 && failure.content.innerHTML.includes('role="alert"'),
    "a failed listing reports an error instead of rendering empty");
  check(!failure.content.attributes.has("aria-busy"), "an error clears busy");

  const probeFailure = await rootNavigation({ message: "Drive unavailable" }, null, 503);
  check(probeFailure.calls.length === 1 && probeFailure.content.innerHTML.includes('role="alert"'),
    "a failed organization probe surfaces an error without guessing a legacy bucket");
  check(!probeFailure.content.attributes.has("aria-busy"), "a probe error clears busy");

  console.log("issue_3728_explorer_startup: " + passed + " checks passed");
})().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exitCode = 1;
});
