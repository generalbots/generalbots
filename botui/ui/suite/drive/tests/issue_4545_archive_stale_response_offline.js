"use strict";

/* #4545 — an older Archive-tab response must not replace a newer listing. */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.join(__dirname, "..", "..", "..", "..", "..");
const source = fs.readFileSync(
  path.join(ROOT, "botui", "ui", "suite", "drive", "modules", "16_gbarchive.js"),
  "utf8"
);

const content = {
  attributes: {},
  innerHTML: "",
  setAttribute(name, value) { this.attributes[name] = String(value); },
  removeAttribute(name) { delete this.attributes[name]; }
};
const document = {
  getElementById(id) { return id === "drive-content" ? content : null; }
};
const window = {
  gbT(_key, fallback) { return fallback; },
  __INITIAL_BOT_NAME__: "demo"
};
const pending = [];
function apiRequest(url) {
  pending.push({ url });
  return new Promise((resolve, reject) => {
    pending[pending.length - 1].resolve = resolve;
    pending[pending.length - 1].reject = reject;
  });
}
function escapeHtml(value) {
  return String(value == null ? "" : value)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}
function escapeJs(value) {
  return String(value == null ? "" : value).replace(/\\/g, "\\\\").replace(/'/g, "\\'");
}
function showNotification() {}
function formatFileSize(value) { return String(value || 0) + " B"; }
const currentBucket = "demo.gbai";
const currentScope = "user";
const currentGborgBucket = "demo.gborg";
const currentGborgBranch = "demo";

new Function(
  "window", "document", "apiRequest", "escapeHtml", "escapeJs",
  "showNotification", "formatFileSize", "currentBucket", "currentScope",
  "currentGborgBucket", "currentGborgBranch", source
)(
  window, document, apiRequest, escapeHtml, escapeJs, showNotification,
  formatFileSize, currentBucket, currentScope, currentGborgBucket,
  currentGborgBranch
);

const first = window.DriveArchiveBucket.load();
const second = window.DriveArchiveBucket.load();
assert.strictEqual(pending.length, 2, "two archive requests were started");

pending[1].resolve({
  archiveBucket: "demo.gbarchive",
  items: [{ name: "new.txt", path: "new.txt", size: 2 }]
});
pending[0].resolve({
  archiveBucket: "stale.gbarchive",
  items: [{ name: "old.txt", path: "old.txt", size: 1 }]
});

Promise.all([first, second]).then(() => {
  assert.match(content.innerHTML, /new\.txt/, "newer archive listing is rendered");
  assert.doesNotMatch(content.innerHTML, /old\.txt/, "stale archive listing is ignored");
  assert.strictEqual(window.DriveArchiveBucket.state().items[0].name, "new.txt");
  console.log("issue_4545_archive_stale_response_offline: PASS");
}).catch(error => {
  console.error(error.stack || error);
  process.exitCode = 1;
});
