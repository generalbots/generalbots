#!/usr/bin/env node
"use strict";

/*
 * #3760 — closing Drive and opening it again in the same desktop left the
 * replacement window showing "Loading files" forever. The scripts stay loaded
 * once per desktop, so the second window body must run its own discovery and
 * listing instead of inheriting the removed body's path or request.
 *
 * Boots the shipped state, discovery, listing-guard, listing, tabs, render,
 * event and init modules in a Node vm over the mini DOM. The first mount's
 * /list stays pending while the window is closed; the remount resolves its
 * own /list and must paint rows, clear the loading placeholder, and ignore the
 * stale first response. A third mount rejects /list and must leave an
 * in-place Retry instead of the loading placeholder.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3760_drive_remount_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const MODULES = path.join(SUITE, "drive", "modules");
const MY_FILES_PATH = "acme.gbai/users.gbdrive/ana";
const MODULE_ORDER = [
  "01_state.js",
  "02_api.js",
  "03_utils.js",
  "04_discover.js",
  "05a_listing_guard.js",
  "05_files.js",
  "05_files_lists.js",
  "05_files_tabs.js",
  "06_render.js",
  "07_events.js",
  "07b_events_menus.js",
  "13_move.js",
];
let passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function readModule(name) {
  return fs.readFileSync(path.join(MODULES, name), "utf8");
}

function flush() {
  return new Promise(function (resolve) { setImmediate(resolve); });
}

function row(name) {
  return {
    name: name,
    path: MY_FILES_PATH + "/" + name,
    is_dir: false,
    size: 12,
    bucket: "acme.gborg",
  };
}

function makeRoot(document) {
  const root = document.createElement("div");
  root.id = "drive-app";
  root.className = "gb-app drive-container";
  root.setAttribute("data-gb-app", "explorer");
  const content = document.createElement("div");
  content.id = "drive-content";
  content.innerHTML =
    '<div class="loading-state" role="status" aria-live="polite" aria-busy="true">' +
    '<p>Loading files...</p></div>';
  root.appendChild(content);
  document.body.appendChild(root);
  return { root: root, content: content };
}

async function main() {
  const document = createDocument();
  document.readyState = "loading";

  const listRequests = [];
  let failNextList = false;

  const sessionValues = { "drive-tab": "myfiles" };
  const sandbox = {
    console: console,
    document: document,
    URL: URL,
    URLSearchParams: URLSearchParams,
    Promise: Promise,
    Set: Set,
    Map: Map,
    Date: Date,
    Math: Math,
    JSON: JSON,
    RegExp: RegExp,
    Object: Object,
    Array: Array,
    String: String,
    Number: Number,
    setTimeout: setTimeout,
    clearTimeout: clearTimeout,
    sessionStorage: {
      getItem: function (key) {
        return Object.prototype.hasOwnProperty.call(sessionValues, key) ? sessionValues[key] : null;
      },
      setItem: function (key, value) { sessionValues[key] = String(value); },
      removeItem: function (key) { delete sessionValues[key]; },
    },
    localStorage: {
      getItem: function () { return null; },
      setItem: function () {},
      removeItem: function () {},
    },
    MutationObserver: function MutationObserver() {
      this.observe = function () {};
      this.disconnect = function () {};
    },
    requestAnimationFrame: function (fn) { fn(); },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  sandbox.addEventListener = function (type, listener) { document.addEventListener(type, listener); };
  sandbox.removeEventListener = function (type, listener) { document.removeEventListener(type, listener); };
  document.defaultView = sandbox;
  sandbox.__INITIAL_BOT_NAME__ = "acme";
  sandbox.__gbAppParams__ = {};
  sandbox.gbT = function (key, fallback) { return fallback === undefined ? key : fallback; };
  sandbox.gbFormatDate = function (value) { return String(value); };
  sandbox.gbFormatDateTime = function (value) { return String(value); };
  sandbox.fetch = function (url) {
    const target = String(url || "");
    if (target.indexOf("/api/auth/me") === 0) {
      return Promise.resolve({
        ok: true,
        status: 200,
        json: async function () {
          return { username: "ana", bucket: "acme.gborg", roles: [] };
        },
      });
    }
    return Promise.resolve({
      ok: true,
      status: 200,
      json: async function () { return {}; },
    });
  };

  vm.createContext(sandbox);
  MODULE_ORDER.forEach(function (name) {
    vm.runInContext(readModule(name), sandbox, { filename: name });
  });

  /*
   * The shipped DriveModule exports actions from modules outside this test's
   * slice (share, versions, chat). Fill only the missing identifiers so
   * 99_init.js can build its public object; the mounted listing calls stay on
   * the real modules loaded above.
   */
  const initSource = readModule("99_init.js");
  const exported = Array.from(initSource.matchAll(/^\s{4}([A-Za-z_$][\w$]*):/gm), function (match) {
    return match[1];
  });
  exported.forEach(function (name) {
    if (typeof sandbox[name] === "undefined") sandbox[name] = function () {};
  });
  vm.runInContext(initSource, sandbox, { filename: "99_init.js" });

  sandbox.__testApi = function (endpoint) {
    if (endpoint.indexOf("/list?") === 0) {
      if (failNextList) {
        failNextList = false;
        return Promise.reject(new Error("HTTP 503: Drive unavailable"));
      }
      const record = { endpoint: endpoint };
      record.promise = new Promise(function (resolve, reject) {
        record.resolve = resolve;
        record.reject = reject;
      });
      listRequests.push(record);
      return record.promise;
    }
    if (endpoint.indexOf("/quota") === 0) {
      return Promise.resolve({ used_bytes: 10, total_bytes: 20, percentage_used: 50, available_bytes: 10 });
    }
    if (endpoint.indexOf("/favorite") === 0) return Promise.resolve([]);
    return Promise.resolve([]);
  };
  vm.runInContext("apiRequest = __testApi;", sandbox, { filename: "#3760 api" });

  const Drive = vm.runInContext("DriveModule", sandbox);

  /* ── First mount: the list stays pending while the window is closed ── */
  const first = makeRoot(document);
  const firstMount = Drive.checkDriveMount();
  await flush();
  await flush();
  check(listRequests.length === 1, "the first mount issues one /list request");
  check(listRequests[0].endpoint.indexOf("path=" + encodeURIComponent(MY_FILES_PATH)) !== -1,
    "the first mount lists the My Files path");
  check(first.content.innerHTML.indexOf("loading-state") !== -1,
    "the first mount starts on the loading placeholder");

  Drive.unmountDriveApp();
  first.root.remove();
  check(vm.runInContext("driveMountRoot", sandbox) === null,
    "closing the window releases the mounted root");

  /* ── Remount: a fresh generation and a fresh /list, rows replace loading ── */
  const second = makeRoot(document);
  const secondMount = Drive.checkDriveMount();
  await flush();
  await flush();
  check(listRequests.length === 2, "reopening Drive issues a fresh /list request");
  check(listRequests[1].endpoint.indexOf("path=" + encodeURIComponent(MY_FILES_PATH)) !== -1,
    "the remount resolves discovery before building the My Files path");
  check(second.content.innerHTML.indexOf("loading-state") !== -1,
    "the remount shows its own loading placeholder while the list is pending");

  listRequests[1].resolve({
    items: [row("fresh.txt")],
    next_cursor: null,
  });
  await secondMount;
  await flush();
  await flush();
  check(second.content.textContent.indexOf("fresh.txt") !== -1,
    "the remount paints rows in the replacement window");
  check(second.content.innerHTML.indexOf("loading-state") === -1,
    "success clears the loading placeholder on the remount");
  check(second.content.innerHTML.indexOf("stale.txt") === -1,
    "the remount pane starts without stale rows");

  listRequests[0].resolve({
    items: [row("stale.txt")],
    next_cursor: null,
  });
  await firstMount;
  await flush();
  await flush();
  check(second.content.textContent.indexOf("stale.txt") === -1,
    "the closed window's late /list response cannot paint the new pane");
  check(second.content.textContent.indexOf("fresh.txt") !== -1,
    "the fresh rows survive the stale response");

  /* ── Failure on another remount: loading clears and Retry stays reachable ── */
  Drive.unmountDriveApp();
  second.root.remove();

  const third = makeRoot(document);
  failNextList = true;
  await Drive.checkDriveMount();
  await flush();
  await flush();
  check(third.content.innerHTML.indexOf("loading-state") === -1,
    "a failed remount clears the loading placeholder");
  check(third.content.innerHTML.indexOf('role="alert"') !== -1,
    "a failed remount announces the failure");
  check(third.content.innerHTML.indexOf("Retry") !== -1,
    "a failed remount shows an in-place Retry");
  check(third.content.innerHTML.indexOf("DriveModule.loadFiles()") !== -1,
    "Retry reloads the list instead of the desktop");

  console.log("issue_3760_drive_remount_offline: " + passed + " checks passed");
}

main().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
