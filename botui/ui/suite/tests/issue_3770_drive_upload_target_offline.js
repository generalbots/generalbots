#!/usr/bin/env node
"use strict";

/*
 * #3770 — an upload must keep the folder it started in.
 *
 * Boots the shipped Drive state, utility, discovery, listing guard and upload
 * modules in a Node vm. The transport, file reader and progress panel are
 * stubbed so the test controls when a folder switch happens:
 *   1. start a two-file upload in folder A and hold the first read,
 *   2. switch to folder B while the wave is still running,
 *   3. let it finish and assert both /write calls still target A,
 *   4. fail one upload in A, switch to B before pressing Retry, and assert the
 *      Retry /write also targets A,
 *   5. repeat the switch-during-upload case for a folder upload.
 * A switch away from the bound folder must announce the fixed destination.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3770_drive_upload_target_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const MODULES = path.join(SUITE, "drive", "modules");
const BUCKET = "acme.gborg";
const FOLDER_A = "acme.gbai/users.gbdrive/ana";
const FOLDER_B = "acme.gbai/shared.gbdrive";
const MODULE_ORDER = [
  "01_state.js",
  "03_utils.js",
  "04_discover.js",
  "05a_listing_guard.js",
  "05_files.js",
  "05d_upload_files.js",
  "05_upload.js",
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

async function settle(times) {
  for (let index = 0; index < (times || 3); index += 1) await flush();
}

function makeElement(tag) {
  const element = {
    tagName: String(tag).toUpperCase(),
    id: "",
    rel: "",
    href: "",
    innerHTML: "",
    textContent: "",
    type: "",
    className: "",
    style: {},
    children: [],
    parentNode: null,
    attributes: {},
    listeners: {},
    classList: {
      add: function () {},
      remove: function () {},
      contains: function () { return false; },
      toggle: function () {},
    },
    setAttribute: function (name, value) {
      this.attributes[String(name).toLowerCase()] = String(value);
      if (String(name).toLowerCase() === "id") this.id = String(value);
    },
    getAttribute: function (name) {
      const key = String(name).toLowerCase();
      return Object.prototype.hasOwnProperty.call(this.attributes, key)
        ? this.attributes[key] : null;
    },
    removeAttribute: function (name) {
      delete this.attributes[String(name).toLowerCase()];
    },
    appendChild: function (child) {
      if (child.parentNode) child.remove();
      child.parentNode = this;
      this.children.push(child);
      return child;
    },
    remove: function () {
      if (!this.parentNode) return;
      const index = this.parentNode.children.indexOf(this);
      if (index !== -1) this.parentNode.children.splice(index, 1);
      this.parentNode = null;
    },
    addEventListener: function (type, listener) {
      (this.listeners[type] || (this.listeners[type] = [])).push(listener);
    },
    click: function () {
      (this.listeners.click || []).forEach((listener) => listener({
        type: "click",
        target: this,
        preventDefault: function () {},
        stopPropagation: function () {},
      }));
    },
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; },
  };
  return element;
}

function makeDocument() {
  const document = {
    head: makeElement("head"),
    body: makeElement("body"),
    createElement: makeElement,
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; },
  };
  document.documentElement = document;

  function find(node, id) {
    for (const child of node.children) {
      if (child.id === id) return child;
      const match = find(child, id);
      if (match) return match;
    }
    return null;
  }

  document.getElementById = function (id) {
    return find(document.body, id) || find(document.head, id);
  };
  return document;
}

function fakeFile(name) {
  return { name: name, size: 4, type: "text/plain" };
}

async function main() {
  const document = makeDocument();
  const content = makeElement("div");
  content.id = "drive-content";
  document.body.appendChild(content);

  const writes = [];
  const notifications = [];
  const consoleErrors = [];
  const lists = [];
  const pendingReads = new Map();
  const deferredNames = new Set();
  let writeFailures = 0;

  const sessionValues = { "drive-scope": "user" };
  const sandbox = {
    console: {
      log: console.log,
      warn: console.warn,
      error: function () {
        consoleErrors.push(Array.prototype.join.call(arguments, " "));
      },
    },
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
    Promise: Promise,
    Set: Set,
    Map: Map,
    RegExp: RegExp,
    setTimeout: function () { return 0; },
    clearTimeout: function () {},
    sessionStorage: {
      getItem: function (key) { return sessionValues[key] || null; },
      setItem: function (key, value) { sessionValues[key] = String(value); },
      removeItem: function (key) { delete sessionValues[key]; },
    },
  };
  sandbox.window = sandbox;
  document.defaultView = sandbox;
  sandbox.gbT = function (key, fallback, params) {
    let text = fallback === undefined ? key : fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), String(params[name]));
    });
    return text;
  };
  sandbox.showNotification = function (message, type) {
    notifications.push({ message: String(message), type: type });
  };
  sandbox.apiRequest = function (endpoint, options) {
    if (String(endpoint).indexOf("/list?") === 0) {
      lists.push(String(endpoint));
      return Promise.resolve({ items: [], next_cursor: null });
    }
    if (String(endpoint).indexOf("/write") === 0) {
      const body = JSON.parse(options.body);
      writes.push(body);
      if (writeFailures > 0) {
        writeFailures -= 1;
        return Promise.reject(new Error("HTTP 500: write failed"));
      }
      return Promise.resolve({ ok: true });
    }
    return Promise.resolve({});
  };
  sandbox.readFileAsBase64 = function (file) {
    if (deferredNames.has(file.name)) {
      return new Promise(function (resolve) {
        pendingReads.set(file.name, resolve);
      });
    }
    return Promise.resolve("YQ==");
  };
  sandbox.gbcPrepareUploadFile = function (file) { return Promise.resolve(file); };
  sandbox.gbcQueueRemember = function () { return Promise.resolve(true); };
  sandbox.gbcQueueForget = function () { return Promise.resolve(); };
  sandbox.discoverBuckets = async function () {};
  sandbox.takeDriveProbeListing = function () { return null; };
  sandbox.updateBreadcrumb = function () {};
  sandbox.renderFiles = function () {};

  vm.createContext(sandbox);
  MODULE_ORDER.forEach(function (name) {
    vm.runInContext(readModule(name), sandbox, { filename: name });
  });

  /* The shipped modules declare their own versions; replace only the seams
     this contract test owns after every module has loaded. */
  sandbox.readFileAsBase64 = function (file) {
    if (deferredNames.has(file.name)) {
      return new Promise(function (resolve) {
        pendingReads.set(file.name, resolve);
      });
    }
    return Promise.resolve("YQ==");
  };
  sandbox.showNotification = function (message, type) {
    notifications.push({ message: String(message), type: type });
  };
  sandbox.discoverBuckets = async function () {};
  sandbox.takeDriveProbeListing = function () { return null; };

  vm.runInContext([
    'currentBucket = ' + JSON.stringify(BUCKET) + ';',
    'currentGborgBucket = ' + JSON.stringify(BUCKET) + ';',
    'currentGborgBranch = "acme";',
    'currentPath = ' + JSON.stringify(FOLDER_A) + ';',
    'currentScope = "user";',
    'currentBackend = "otterio";',
    'currentTab = TAB_MYFILES;',
    'userInfo = { username: "ana", bucket: ' + JSON.stringify(BUCKET) + ', is_anonymous: false };',
  ].join("\n"), sandbox, { filename: "#3770 setup" });

  function switchTo(folder) {
    return vm.runInContext("loadFiles(" + JSON.stringify(folder) + ", " + JSON.stringify(BUCKET) + ")",
      sandbox, { filename: "#3770 switch" });
  }

  function resolveRead(name) {
    const resolve = pendingReads.get(name);
    pendingReads.delete(name);
    check(typeof resolve === "function", "the upload is waiting on " + name);
    resolve("YQ==");
  }

  function switchNotice() {
    return notifications.filter(function (entry) {
      return entry.message.indexOf("Upload continues to") !== -1;
    });
  }

  /* ── 1. A two-file wave keeps folder A when the view moves to B ── */
  deferredNames.add("first.txt");
  const wave = vm.runInContext("uploadFiles", sandbox)(
    [fakeFile("first.txt"), fakeFile("second.txt")]
  );
  await settle();
  check(writes.length === 0, "the first file is still being read");
  await switchTo(FOLDER_B);
  await settle();
  check(switchNotice().length === 1, "switching folders announces the bound upload");
  check(switchNotice()[0].message.indexOf(FOLDER_A) !== -1,
    "the switch message names the folder chosen at upload start");

  resolveRead("first.txt");
  await wave;
  await settle();
  check(writes.length === 2, "both files were written after the switch");
  check(writes[0].path === FOLDER_A + "/first.txt", "the held file stayed in folder A");
  check(writes[1].path === FOLDER_A + "/second.txt",
    "the file started after the switch still landed in folder A");
  check(writes.every(function (body) { return body.bucket === BUCKET; }),
    "both writes kept the original bucket");
  check(lists.every(function (endpoint) { return endpoint.indexOf("/write") === -1; }),
    "the listing refresh never became an upload");

  /* ── 2. Switch before Retry; Retry repeats folder A ── */
  await switchTo(FOLDER_A);
  writeFailures = 1;
  await vm.runInContext("uploadFiles", sandbox)([fakeFile("retry.txt")]);
  await settle();
  check(consoleErrors.some(function (line) { return line.indexOf("retry.txt") !== -1; }),
    "the first attempt failed as the test intended");
  const retryPanel = document.getElementById("gb-upload-progress");
  check(!!retryPanel, "a failed upload keeps its progress panel");
  const retryButton = retryPanel.children.filter(function (child) {
    return child.className === "gb-upload-retry";
  })[0];
  check(!!retryButton, "the failed upload offers Retry");

  await switchTo(FOLDER_B);
  await settle();
  check(switchNotice().length === 2,
    "switching before Retry still announces the bound destination");
  check(switchNotice()[1].message.indexOf(FOLDER_A) !== -1,
    "the pre-Retry message names folder A, not the visible folder B");

  retryButton.click();
  await settle(5);
  const retried = writes[writes.length - 1];
  check(retried.path === FOLDER_A + "/retry.txt",
    "Retry writes to folder A even while folder B is on screen");
  check(retried.bucket === BUCKET, "Retry keeps the original bucket");

  /* ── 3. A folder upload also keeps the folder it started in ── */
  await switchTo(FOLDER_A);
  deferredNames.add("folder-a.txt");
  const planWave = vm.runInContext("uploadPlan", sandbox)({
    dirs: [],
    files: [{ file: fakeFile("folder-a.txt"), relPath: "folder-a.txt" }],
  });
  await settle();
  await switchTo(FOLDER_B);
  await settle();
  check(switchNotice().length === 3,
    "a folder upload also announces the bound destination on switch");
  resolveRead("folder-a.txt");
  await planWave;
  await settle();
  const folderWrite = writes[writes.length - 1];
  check(folderWrite.path === FOLDER_A + "/folder-a.txt",
    "the folder upload writes to folder A after the switch");
  check(folderWrite.bucket === BUCKET, "the folder upload keeps the original bucket");

  console.log("issue_3770_drive_upload_target_offline: " + passed + " checks passed");
}

main().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
