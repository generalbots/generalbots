#!/usr/bin/env node
"use strict";
/* #4763 — opening a Drive photo authenticates the editor's image download. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const source = fs.readFileSync(
  path.resolve(__dirname, "..", "photos", "photos-editor.js"),
  "utf8",
);
const authStart = source.indexOf("  function authHeaders() {");
const authEnd = source.indexOf("\n  function extensionOf", authStart);
const loadStart = source.indexOf("  function loadState(st) {");
const loadEnd = source.indexOf("\n  function init(winId)", loadStart);
assert.ok(authStart >= 0 && authEnd > authStart, "editor auth helper remains isolated");
assert.ok(loadStart >= 0 && loadEnd > loadStart, "editor load helper remains isolated");

const root = {
  querySelector(selector) {
    return selector === "#peLoading" ? { textContent: "Loading", remove() {} } : null;
  },
};
const status = [];
const requests = [];
const window = {
  GBSecurity: {
    buildAuthHeaders(headers) {
      return Object.assign({}, headers, { Authorization: "Bearer test-token" });
    },
  },
};
const context = {
  window,
  URL: { createObjectURL: () => "blob:photo", revokeObjectURL() {} },
  Image: class {
    constructor() {
      this.naturalWidth = 64;
      this.naturalHeight = 64;
    }
    set src(value) {
      this._src = value;
      this.onload();
    }
  },
  fetch(url, options) {
    requests.push({ url, options });
    return Promise.resolve({
      ok: true,
      blob: () => Promise.resolve({ type: "image/png" }),
    });
  },
  rootFor() { return root; },
  q(node, id) {
    return id === "peLoading" ? node.querySelector("#peLoading") : null;
  },
  extensionOf(value) {
    const match = /\.([a-z0-9]+)$/i.exec(String(value || ""));
    return match ? match[1].toLowerCase() : "";
  },
  mimeForExtension() { return "image/png"; },
  renderState() {},
  setStatus(_state, message) { status.push(message); },
};
vm.runInNewContext(
  `${source.slice(authStart, authEnd)}\n${source.slice(loadStart, loadEnd)}\nthis.loadState = loadState;`,
  context,
);

(async () => {
  context.loadState({
    winId: "photo-editor-test",
    bucket: "user-bucket",
    path: "photos/sample.png",
    scope: "user",
  });
  await new Promise((resolve) => setImmediate(resolve));

  assert.equal(requests.length, 1, "editor performs one image download");
  assert.equal(requests[0].url, "/api/files/download-inline");
  assert.equal(requests[0].options.credentials, "same-origin");
  assert.equal(requests[0].options.headers.Authorization, "Bearer test-token");
  assert.equal(requests[0].options.headers["Content-Type"], "application/json");
  assert.deepEqual(JSON.parse(requests[0].options.body), {
    bucket: "user-bucket",
    path: "photos/sample.png",
    scope: "user",
  });
  assert.deepEqual(status, ["Ready"]);
  console.log("issue 4763 Photos editor load auth: PASS");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
