#!/usr/bin/env node
"use strict";

/*
 * #3766 — a slow search replaced the file list after switching to My Files.
 *
 * Boots the shipped drive state, listing/search guard, utility, search/listing,
 * tab, render and event modules in a Node vm over the mini DOM. apiRequest is
 * replaced by deferred promises so the test controls response order:
 *   1. open Root and start a search (request stays pending),
 *   2. switch to My Files and let its listing paint,
 *   3. resolve the older Root search,
 *   4. assert the active tab, breadcrumb and visible rows are still My Files.
 * The same guard is also checked for an older query, an older failure and an
 * older empty result so stale responses cannot paint or notify.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3766_drive_search_race_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const MODULES = path.join(SUITE, "drive", "modules");
const ROOT_PATH = "acme.gbai";
const MY_FILES_PATH = "acme.gbai/users.gbdrive/ana";
const MODULE_ORDER = [
  "01_state.js",
  "05a_listing_guard.js",
  "03_utils.js",
  "05_files.js",
  "05_files_tabs.js",
  "06_render.js",
  "07_events.js",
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

function row(name, basePath) {
  return {
    name: name,
    path: basePath + "/" + name,
    is_dir: false,
    size: 12,
    bucket: "acme.gborg",
  };
}

function lastRequest(pending) {
  return pending[pending.length - 1];
}

async function main() {
  const loader = fs.readFileSync(path.join(SUITE, "drive", "drive-module-loader.js"), "utf8");
  check(loader.indexOf("05a_listing_guard.js") !== -1,
    "a fresh start loads the search/listing guard module");
  check(loader.indexOf("05a_listing_guard.js") < loader.indexOf("05_files.js"),
    "the search/listing guard loads before the search code");

  const document = createDocument();
  const content = document.createElement("div");
  content.id = "drive-content";
  document.body.appendChild(content);

  const breadcrumb = document.createElement("div");
  breadcrumb.className = "breadcrumb";
  document.body.appendChild(breadcrumb);

  const selectionBar = document.createElement("div");
  selectionBar.id = "selection-bar";
  document.body.appendChild(selectionBar);
  const selectedCount = document.createElement("span");
  selectedCount.id = "selected-count";
  selectionBar.appendChild(selectedCount);

  const topTabs = document.createElement("div");
  topTabs.className = "drive-top-tabs";
  [["root", "Root"], ["myfiles", "My Files"]].forEach(function (entry) {
    const tab = document.createElement("button");
    tab.className = "top-tab";
    tab.setAttribute("data-tab", entry[0]);
    tab.textContent = entry[1];
    topTabs.appendChild(tab);
  });
  document.body.appendChild(topTabs);

  const pending = [];
  const notifications = [];
  const sessionValues = { "drive-tab": "myfiles" };
  const sandbox = {
    console: console,
    document: document,
    URL: URL,
    URLSearchParams: URLSearchParams,
    JSON: JSON,
    Object: Object,
    Array: Array,
    String: String,
    Number: Number,
    Math: Math,
    Date: Date,
    CSS: { escape: function (value) { return value; } },
    Promise: Promise,
    Set: Set,
    Map: Map,
    RegExp: RegExp,
    setTimeout: setTimeout,
    clearTimeout: clearTimeout,
    sessionStorage: {
      getItem: function (key) {
        return Object.prototype.hasOwnProperty.call(sessionValues, key) ? sessionValues[key] : null;
      },
      setItem: function (key, value) { sessionValues[key] = String(value); },
      removeItem: function (key) { delete sessionValues[key]; },
    },
    localStorage: { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} },
  };
  sandbox.window = sandbox;
  document.defaultView = sandbox;
  sandbox.gbT = function (key, fallback) { return fallback === undefined ? key : fallback; };
  sandbox.gbFormatDate = function (value) { return String(value); };
  sandbox.isDesktopLocal = function () { return false; };
  sandbox.discoverBuckets = async function () {};
  sandbox.takeDriveProbeListing = function () { return null; };
  sandbox.apiRequest = function (endpoint) {
    const record = { endpoint: endpoint };
    record.promise = new Promise(function (resolve, reject) {
      record.resolve = resolve;
      record.reject = reject;
    });
    pending.push(record);
    return record.promise;
  };

  vm.createContext(sandbox);
  MODULE_ORDER.forEach(function (name) {
    vm.runInContext(readModule(name), sandbox, { filename: name });
  });

  /* Keep notifications observable without starting the 4s dismiss timer. */
  sandbox.showNotification = function (message, type) {
    notifications.push({ message: message, type: type });
  };

  vm.runInContext([
    'currentBucket = "acme.gborg";',
    'currentGborgBucket = "acme.gborg";',
    'currentGborgBranch = "acme";',
    'userInfo = { username: "ana", is_anonymous: false };',
    'currentTab = TAB_ROOT;',
    'currentPath = ' + JSON.stringify(ROOT_PATH) + ';',
    'currentScope = "bot";',
    'bindTopTabs();',
  ].join("\n"), sandbox, { filename: "#3766 setup" });

  /* ── 1. Root search held while the person switches to My Files ── */
  const rootSearch = sandbox.searchFiles("root-marker", true);
  await flush();
  const rootSearchRequest = lastRequest(pending);
  check(pending.length === 1, "the Root search issues one /search request");
  check(rootSearchRequest.endpoint.indexOf("/search?") === 0,
    "the first request is the search endpoint");
  check(rootSearchRequest.endpoint.indexOf("query=root-marker") !== -1,
    "the search request carries the Root query");
  check(content.textContent.indexOf("Searching") !== -1,
    "the pending search status stays visible in the active listing");

  vm.runInContext("switchTab(TAB_MYFILES);", sandbox, { filename: "#3766 switch to My Files" });
  await flush();
  check(vm.runInContext("currentTab", sandbox) === "myfiles",
    "the tab switch activates My Files");
  check(vm.runInContext("driveSearchState", sandbox) === null,
    "the tab switch clears the pending search state");
  check(pending.length === 2, "My Files issues its own listing request");
  const myFilesRequest = lastRequest(pending);
  check(myFilesRequest.endpoint.indexOf("/list?") === 0,
    "the tab switch requests a listing, not a search");
  check(myFilesRequest.endpoint.indexOf("path=" + encodeURIComponent(MY_FILES_PATH)) !== -1,
    "the listing belongs to the My Files path");

  myFilesRequest.resolve([row("myfile.txt", MY_FILES_PATH)]);
  await flush();
  await flush();
  check(content.textContent.indexOf("myfile.txt") !== -1,
    "My Files rows paint before the old search resolves");
  check(breadcrumb.textContent.indexOf("ana") !== -1,
    "the breadcrumb belongs to My Files");

  rootSearchRequest.resolve([row("root-marker.txt", ROOT_PATH)]);
  await rootSearch;
  await flush();
  await flush();

  check(content.textContent.indexOf("root-marker.txt") === -1,
    "a late Root search result cannot paint Root rows under My Files");
  check(content.textContent.indexOf("myfile.txt") !== -1,
    "the My Files rows survive the stale search result");
  check(vm.runInContext("currentTab", sandbox) === "myfiles",
    "the active tab stays My Files after the late search");
  check(vm.runInContext("currentPath", sandbox) === MY_FILES_PATH,
    "the current folder stays My Files after the late search");
  check(breadcrumb.textContent.indexOf("ana") !== -1,
    "the breadcrumb stays on My Files after the late search");
  check(notifications.length === 0,
    "the stale search does not announce a result");

  /* ── 2. Query B resolves first; late query A cannot replace it ── */
  const olderSearch = sandbox.searchFiles("older-query", true);
  await flush();
  const olderRequest = lastRequest(pending);
  const newerSearch = sandbox.searchFiles("newer-query", true);
  await flush();
  const newerRequest = lastRequest(pending);
  check(olderRequest !== newerRequest, "the two searches are separate requests");

  newerRequest.resolve([row("newer-result.txt", MY_FILES_PATH)]);
  await flush();
  await flush();
  check(content.textContent.indexOf("newer-result.txt") !== -1,
    "the newest query paints its result first");

  olderRequest.resolve([row("older-result.txt", MY_FILES_PATH)]);
  await olderSearch;
  await flush();
  await flush();
  check(content.textContent.indexOf("newer-result.txt") !== -1,
    "the newest query result survives the older query");
  check(content.textContent.indexOf("older-result.txt") === -1,
    "the older query result never paints");
  check(notifications.length === 1,
    "only the newest query announces a result");

  /* ── 3. A stale failure after navigation cannot show an error ── */
  const restoreLoad = sandbox.loadFiles(MY_FILES_PATH, "acme.gborg");
  await flush();
  lastRequest(pending).resolve([row("myfile.txt", MY_FILES_PATH)]);
  await restoreLoad;
  await flush();
  await flush();
  check(content.textContent.indexOf("myfile.txt") !== -1,
    "the list is restored before the stale failure case");

  const failedSearch = sandbox.searchFiles("stale-failure", true);
  await flush();
  const failedRequest = lastRequest(pending);
  const newerLoad = sandbox.loadFiles(MY_FILES_PATH, "acme.gborg");
  await flush();
  lastRequest(pending).resolve([row("fresh-after-failure.txt", MY_FILES_PATH)]);
  await newerLoad;
  await flush();
  await flush();
  failedRequest.reject(new Error("HTTP 503: Drive unavailable"));
  await failedSearch;
  await flush();
  await flush();
  check(content.textContent.indexOf("fresh-after-failure.txt") !== -1,
    "a stale search failure leaves the newer listing in place");
  check(content.textContent.indexOf("Search unavailable") === -1 &&
    content.textContent.indexOf("Drive unavailable") === -1,
    "a stale search failure does not paint an error over the listing");
  check(notifications.length === 1,
    "a stale search failure does not announce an error");

  /* ── 4. A stale empty result cannot replace the newer listing ── */
  const emptySearch = sandbox.searchFiles("stale-empty", true);
  await flush();
  const emptyRequest = lastRequest(pending);
  const emptyLoad = sandbox.loadFiles(MY_FILES_PATH, "acme.gborg");
  await flush();
  lastRequest(pending).resolve([row("fresh-after-empty.txt", MY_FILES_PATH)]);
  await emptyLoad;
  await flush();
  await flush();
  emptyRequest.resolve([]);
  await emptySearch;
  await flush();
  await flush();
  check(content.textContent.indexOf("fresh-after-empty.txt") !== -1,
    "a stale empty search leaves the newer listing in place");
  check(content.textContent.indexOf("No matches for") === -1,
    "a stale empty search does not paint an empty state");
  check(notifications.length === 1,
    "a stale empty search does not announce a result");

  /* A selected parent folder must not remain actionable inside its child. */
  const parentPath = MY_FILES_PATH;
  const childPath = parentPath + "/qa-folder";
  const parentLoad = sandbox.loadFiles(parentPath, "acme.gborg");
  await flush();
  lastRequest(pending).resolve([{ ...row("qa-folder", parentPath), is_dir: true }]);
  await parentLoad;
  sandbox.toggleSelection(childPath);
  check(selectedCount.textContent === "1", "parent folder is selected");

  const childLoad = sandbox.loadFiles(childPath, "acme.gborg");
  await flush();
  check(selectedCount.textContent === "0", "navigation clears the parent selection count");
  check(selectionBar.style.display === "none", "navigation hides parent actions");
  lastRequest(pending).resolve([]);
  await childLoad;
  check(vm.runInContext("selectedFiles.size", sandbox) === 0,
    "the child listing has no stale selected path");

  console.log("issue_3766_drive_search_race_offline: " + passed + " checks passed");
}

main().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
