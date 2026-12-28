#!/usr/bin/env node
"use strict";
/* #4767 — an older Save-to-Drive failure must not replace the current preview status. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const source = fs.readFileSync(path.resolve(__dirname, "../js/preview-window/05_actions.js"), "utf8");

async function run() {
  const statuses = [];
  const toasts = [];
  const state = { conversation: "chat-1", path: "old.txt", generation: 1 };
  let saveCalls = 0;
  const preview = {
    state,
    byId() { return null; },
    status(message, kind) { statuses.push({ message, kind }); },
    fetchPreviewFile() {
      saveCalls += 1;
      return Promise.reject(new Error(saveCalls === 1 ? "HTTP 503" : "HTTP 403"));
    },
    fileUrl() { return "/preview"; },
    mimeOf() { return "text/plain"; },
  };
  const context = {
    window: {
      GBToasts: { show(message, title, kind) { toasts.push({ message, title, kind }); } },
      gbT(_key, fallback, params) {
        return String(fallback).replace("{error}", params && params.error || "");
      },
    },
    document: { __gb_mod_preview_window: preview, cookie: "" },
    fetch() { throw new Error("unexpected network call"); },
  };
  vm.runInNewContext(source, context, { filename: "05_actions.js" });

  preview.saveToDrive();
  state.generation = 2;
  state.path = "new.txt";
  await new Promise((resolve) => setImmediate(resolve));
  assert.deepEqual(statuses, [{ message: "Saving to Drive…", kind: "busy" }],
    "a stale save failure does not overwrite the current preview status");
  assert.equal(toasts.length, 1, "the stale failure remains visible as a toast");
  assert.equal(toasts[0].title, "old.txt", "the toast identifies the file whose save failed");
  assert.equal(toasts[0].kind, "error", "the stale failure toast is an error");

  state.generation = 3;
  state.path = "current.txt";
  preview.saveToDrive();
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(statuses.length, 3, "the current save failure updates the preview status");
  assert.equal(statuses[2].kind, "error", "the current save failure is marked as an error");
  assert.match(statuses[2].message, /HTTP 403/, "the current failure retains its diagnostic");
}

run().then(() => console.log("issue 4767 Preview stale save failure offline: PASS"));
