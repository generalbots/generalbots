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

function loaderSandbox(options) {
  const scripts = [];
  const content = {
    innerHTML: "",
    querySelector: function () {
      return { addEventListener: function () {} };
    },
  };
  const document = {
    baseURI: base,
    body: { appendChild: function (script) { scripts.push(script); } },
    createElement: function () { return {}; },
    getElementById: function (id) {
      return id === "drive-content" ? content : null;
    },
    querySelector: function (selector) {
      return selector === 'meta[name="gb-version"]' ? { content: "7.7.7" } : null;
    },
  };
  const sandbox = {
    window: {
      location: { reload: function () { sandbox.reloaded = true; } },
      gbT: function (key, fallback) { return fallback || key; },
    },
    document,
    URL,
    console,
    Date,
  };
  Object.assign(sandbox, options || {});
  sandbox.window = Object.assign(sandbox.window, (options && options.window) || {});
  vm.createContext(sandbox);
  return { sandbox, scripts, content };
}

/* ── Loader: one ordered wave, build version instead of Date.now ─────── */
{
  const run = loaderSandbox();
  vm.runInContext(loaderSource, run.sandbox, { filename: "drive-module-loader.js" });

  const declared = Array.from(loaderSource.matchAll(/'(\/suite\/[^']+)'/g), (m) => m[1]);
  check(declared.length === 37, "the loader declares 37 classic scripts");
  check(run.scripts.length === declared.length,
    "all modules are appended before the first onload resolves");
  check(run.scripts[0].src.indexOf("/suite/drive/modules/01_state.js") >= 0,
    "01_state.js is still first");
  check(run.scripts[run.scripts.length - 1].src.indexOf("/suite/drive/modules/99_init.js") >= 0,
    "99_init.js is still last");
  check(run.sandbox.window.__GB_DRIVE_MODULES_LOADING__ === true,
    "the mount guard stays active while the wave is pending");

  const before = run.scripts.length;
  vm.runInContext(loaderSource, run.sandbox, { filename: "drive-module-loader.js" });
  check(run.scripts.length === before, "re-entering the loader during the wave does not duplicate scripts");

  run.scripts.forEach(function (script) {
    check(script.async === false, "script keeps async=false so execution order matches insertion order");
    check(script.src.indexOf("_=") === -1, "no per-module Date.now cache buster: " + script.src);
    check(script.src.indexOf("v=") !== -1, "script carries a stable build version: " + script.src);
  });

  const listingModule = run.scripts.filter(function (script) {
    return script.src.indexOf("05_files.js") >= 0;
  })[0];
  check(/[?&]v=2(?:&|$)/.test(listingModule.src),
    "an existing ?v=2 is preserved instead of overwritten");

  const names = run.scripts.map(function (script) { return script.src; });
  check(names.findIndex(function (s) { return s.indexOf("04_discover.js") >= 0; }) <
    names.findIndex(function (s) { return s.indexOf("05_files.js") >= 0; }),
    "discovery still executes before the first listing");
  check(names.findIndex(function (s) { return s.indexOf("06_render.js") >= 0; }) <
    names.findIndex(function (s) { return s.indexOf("07_events.js") >= 0; }),
    "render is available before event binding");

  run.scripts.forEach(function (script) { script.onload(); });
  check(run.sandbox.window.__GB_DRIVE_MODULES_LOADING__ === false,
    "the loading flag clears after the wave settles");
  check(run.sandbox.window.__GB_DRIVE_MODULES_LOADED__ === true,
    "the loaded flag is set after the wave settles");
  const settled = run.scripts.length;
  vm.runInContext(loaderSource, run.sandbox, { filename: "drive-module-loader.js" });
  check(run.scripts.length === settled, "reopening after load does not remount the modules");
}

/* ── Loader failure: visible retry, no silent empty pane ─────────────── */
{
  const run = loaderSandbox();
  vm.runInContext(loaderSource, run.sandbox, { filename: "drive-module-loader.js" });
  run.scripts[0].onerror();
  for (let i = 1; i < run.scripts.length; i += 1) run.scripts[i].onload();
  check(run.content.innerHTML.indexOf("Retry") >= 0,
    "a failed essential script shows a visible retry instead of a blank pane");
  check(run.content.innerHTML.indexOf('role="alert"') >= 0,
    "the load failure is announced as an alert");
}

/* ── Root navigation: probe rows are reused, so /list is called once ─── */
async function rootNavigation(page) {
  const calls = [];
  const rendered = [];
  const content = { innerHTML: "" };
  const sandbox = {
    window: {
      __INITIAL_BOT_NAME__: "acme",
      location: { pathname: "/acme/drive", search: "" },
      productConfig: {},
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
    Date,
    console,
    fetch: async function (url) {
      calls.push(url);
      return {
        ok: true,
        status: 200,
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

  await sandbox.loadBranchDriveTab();
  return { calls, rendered, content };
}

(async function () {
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

  console.log("issue_3728_explorer_startup: " + passed + " checks passed");
})().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exitCode = 1;
});
