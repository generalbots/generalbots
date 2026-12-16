"use strict";

/*
 * #3730 — Explorer must fetch one bounded page of immediate children and
 * render that page, not request or paint every descendant of the folder.
 *
 * The shipped listing guard, loadFiles and renderer run in a Node vm. The API
 * is stubbed so the test can see the exact query string and the first page it
 * returns; no server, browser, database or cargo is used.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const DRIVE = path.join(__dirname, "..", "ui", "suite", "drive", "modules");
const GUARD = path.join(DRIVE, "05a_listing_guard.js");
const FILES = path.join(DRIVE, "05_files.js");
const RENDER = path.join(DRIVE, "06_render.js");

let passed = 0;
let failed = 0;

function check(condition, label, extra) {
  if (condition) {
    passed++;
  } else {
    failed++;
    console.error("FAIL " + label + (extra === undefined ? "" : "\n  " + extra));
  }
}

function assertEqual(actual, expected, label) {
  const a = JSON.stringify(actual);
  const e = JSON.stringify(expected);
  check(a === e, label, "expected: " + e + "\n  actual:   " + a);
}

function makeElement(tag) {
  return {
    tagName: String(tag).toUpperCase(),
    className: "",
    textContent: "",
    type: "",
    children: [],
    attributes: {},
    setAttribute(name, value) {
      this.attributes[name] = String(value);
    },
    appendChild(child) {
      this.children.push(child);
      return child;
    },
    addEventListener() {},
    remove() {},
  };
}

function makeContent() {
  const list = {
    innerHTML: "",
    appended: "",
    insertAdjacentHTML(position, html) {
      this.appended += html;
      this.innerHTML += html;
    },
  };
  const content = {
    innerHTML: "",
    children: [],
    querySelector(selector) {
      if (selector === ".file-list" || selector === ".file-grid") return list;
      return null;
    },
    appendChild(child) {
      this.children.push(child);
      return child;
    },
  };
  return { content, list };
}

const firstPage = [
  { name: "Archive", path: "Reports/Archive", is_dir: true, size: 0 },
  { name: "Q1.pdf", path: "Reports/Q1.pdf", is_dir: false, size: 42 },
];
const secondPage = [
  { name: "Deep.pdf", path: "Reports/Archive/Deep.pdf", is_dir: false, size: 7 },
];

const { content, list } = makeContent();
const requests = [];
let response = { items: firstPage, next_cursor: "cursor-2" };

const sandbox = {
  console,
  URLSearchParams,
  document: {
    getElementById(id) {
      return id === "drive-content" || id === "file-grid" ? content : null;
    },
    createElement: makeElement,
    querySelector() {
      return null;
    },
  },
  sessionStorage: { getItem() { return null; }, setItem() {} },
  localStorage: { getItem() { return null; }, setItem() {} },
  currentTab: "myfiles",
  currentPath: "Reports",
  currentBucket: "bot.gbai",
  currentBackend: "otterio",
  currentLocalRoot: "home",
  currentScope: "bot",
  viewMode: "list",
  selectedFiles: new Set(),
  driveListingGeneration: 0,
  driveListingScopeKey: "",
  _starredPaths: {},
  __INITIAL_BOT_NAME__: "default",
  apiRequest: async function (url) {
    requests.push(url);
    return response;
  },
  discoverBuckets: async function () {},
  getEffectiveBucket: function () { return sandbox.currentBucket; },
  updateBreadcrumb: function () {},
  parseLocalBucket: function () { return null; },
  localBucket: function (root) { return "local:" + root; },
  humanizeError: function (message) { return message; },
  escapeHtml: function (value) { return String(value); },
  escapeJs: function (value) { return String(value); },
  formatFileSize: function (size) { return String(size) + " B"; },
  formatDate: function (value) { return String(value); },
  getFileIcon: function () { return ""; },
  getFolderIcon: function () { return ""; },
  getFileTypeClass: function () { return ""; },
  gbT: function (key, fallback) { return fallback; },
  bindFileEvents: function () {},
  updateSelectionBar: function () {},
  renderDrivePageActions: function () {},
  showNotification: function () {},
};
sandbox.window = sandbox;

vm.createContext(sandbox);
for (const file of [GUARD, FILES, RENDER]) {
  vm.runInContext(fs.readFileSync(file, "utf8"), sandbox, { filename: file });
}
// The shipped renderer binds DOM events; the vm pane is a string sink.
sandbox.bindFileEvents = function () {};
sandbox.updateSelectionBar = function () {};

(async function run() {
  await sandbox.loadFiles("Reports", "bot.gbai");

  check(requests.length === 1, "first fold issues one listing request", "requests=" + requests.length);
  const url = requests[0] || "";
  check(url.indexOf("/list?") === 0, "request targets the listing route", url);
  const params = new URL("http://drive.test" + url).searchParams;
  assertEqual(params.get("path"), "Reports", "request asks for the open folder only");
  assertEqual(params.get("bucket"), "bot.gbai", "request keeps the bucket");
  assertEqual(params.get("scope"), "bot", "request keeps the scope");
  assertEqual(params.get("limit"), "200", "request asks for one bounded page");
  check(params.get("continuation") === null, "first page has no continuation cursor");
  check(params.get("recursive") === null, "request does not ask for descendants");
  check(url.indexOf("Archive/Deep") === -1, "request does not name a descendant path");

  check(content.innerHTML.indexOf("Q1.pdf") !== -1, "first page renders its file row");
  check(content.innerHTML.indexOf("Archive") !== -1, "first page renders its folder row");
  check(content.innerHTML.indexOf("Deep.pdf") === -1, "descendant from page two is not painted");
  assertEqual(sandbox.drivePageState.nextCursor, "cursor-2", "page cursor is kept for Load more");
  assertEqual(sandbox.drivePageState.items.map((item) => item.name), ["Archive", "Q1.pdf"], "only page one is stored");

  response = { items: secondPage, next_cursor: null };
  await sandbox.loadMoreFiles();
  check(requests.length === 2, "Load more issues exactly one next-page request", "requests=" + requests.length);
  const next = new URL("http://drive.test" + (requests[1] || "")).searchParams;
  assertEqual(next.get("limit"), "200", "next page keeps the page size");
  assertEqual(next.get("continuation"), "cursor-2", "next page carries the continuation cursor");
  assertEqual(next.get("path"), "Reports", "next page stays on the same folder");
  check(list.appended.indexOf("Deep.pdf") !== -1, "next page appends its row");
  check(content.innerHTML.indexOf("Q1.pdf") !== -1, "first page rows survive the append");
  assertEqual(sandbox.drivePageState.items.length, 3, "both pages are kept in order");
  check(sandbox.drivePageState.nextCursor === null, "last page clears the cursor");

  console.log(`issue_3730_drive_first_page: ${passed} passed, ${failed} failed`);
  process.exit(failed === 0 ? 0 : 1);
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
