#!/usr/bin/env node
"use strict";

/*
 * #3729 — Explorer showed Root rows under My Files when a slow Root listing
 * response arrived after the My Files listing had already painted.
 *
 * Boots the shipped drive state, listing-guard, utility, listing and render
 * modules in a Node vm over the mini DOM. apiRequest is replaced by deferred
 * promises so the test controls response order:
 *   1. open Root (request stays pending),
 *   2. open My Files (resolves first and paints the person's rows),
 *   3. resolve the old Root request,
 *   4. assert the Root rows were dropped and the folder is still My Files.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3729_drive_root_my_files_race.js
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

function row(name, dir) {
  return {
    name: name,
    path: (dir ? ROOT_PATH : MY_FILES_PATH) + "/" + name,
    is_dir: false,
    size: 12,
    bucket: "acme.gborg",
  };
}

async function main() {
  const loader = fs.readFileSync(path.join(SUITE, "drive", "drive-module-loader.js"), "utf8");
  check(loader.indexOf("05a_listing_guard.js") !== -1,
    "a fresh start loads the listing guard module");
  check(loader.indexOf("05a_listing_guard.js") < loader.indexOf("05_files.js"),
    "the listing guard loads before the listing code");

  const document = createDocument();
  const content = document.createElement("div");
  content.id = "drive-content";
  document.body.appendChild(content);

  const pending = [];
  const sandbox = {
    console: console,
    document: document,
    URLSearchParams: URLSearchParams,
    JSON: JSON,
    Object: Object,
    Array: Array,
    String: String,
    Number: Number,
    Math: Math,
    Date: Date,
    Promise: Promise,
    Set: Set,
    Map: Map,
    RegExp: RegExp,
    setTimeout: setTimeout,
    clearTimeout: clearTimeout,
    sessionStorage: { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} },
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
    const query = endpoint.indexOf("?") === -1 ? "" : endpoint.slice(endpoint.indexOf("?") + 1);
    const params = new URLSearchParams(query);
    const record = {
      endpoint: endpoint,
      bucket: params.get("bucket") || "",
      path: params.get("path") || "",
      scope: params.get("scope") || "",
    };
    record.promise = new Promise(function (resolve) { record.resolve = resolve; });
    pending.push(record);
    return record.promise;
  };

  vm.createContext(sandbox);
  ["01_state.js", "05a_listing_guard.js", "03_utils.js", "05_files.js", "05_files_tabs.js", "06_render.js"]
    .forEach(function (name) {
      vm.runInContext(readModule(name), sandbox, { filename: name });
    });

  vm.runInContext([
    'currentBucket = "acme.gborg";',
    'currentGborgBucket = "acme.gborg";',
    'currentGborgBranch = "acme";',
    'userInfo = { username: "ana", is_anonymous: false };',
    'currentTab = TAB_MYFILES;',
  ].join("\n"), sandbox, { filename: "#3729 setup" });

  vm.runInContext('currentTab = TAB_ROOT;', sandbox, { filename: "#3729 open Root" });
  const rootLoad = sandbox.loadRootTab();
  await flush();
  check(pending.length === 1, "Root issued a listing request");
  check(pending[0].path === ROOT_PATH, "the first request is the Root listing");

  vm.runInContext('currentTab = TAB_MYFILES;', sandbox, { filename: "#3729 open My Files" });
  const myFilesLoad = sandbox.loadMyFilesTab();
  await flush();
  check(pending.length === 2, "My Files issued the second listing request");
  check(pending[1].path === MY_FILES_PATH, "the second request is the My Files listing");

  pending[1].resolve([row("myfile.txt", false)]);
  await flush();
  check(content.textContent.indexOf("myfile.txt") !== -1, "My Files rows painted first");
  check(content.textContent.indexOf("root-only.txt") === -1, "My Files pane starts without Root rows");

  pending[0].resolve([row("root-only.txt", true)]);
  await flush();
  await flush();

  check(content.textContent.indexOf("root-only.txt") === -1,
    "a slow Root response does not paint Root rows under My Files");
  check(content.textContent.indexOf("myfile.txt") !== -1,
    "the My Files rows survive the stale Root response");
  check(vm.runInContext("currentPath", sandbox) === MY_FILES_PATH,
    "the current folder stays My Files");
  check(vm.runInContext("currentTab", sandbox) === "myfiles",
    "the current tab stays My Files");

  await Promise.all([rootLoad, myFilesLoad]);
  console.log("issue_3729_drive_root_my_files_race: " + passed + " checks passed");
}

main().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
