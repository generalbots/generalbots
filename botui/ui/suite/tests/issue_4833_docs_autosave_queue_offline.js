#!/usr/bin/env node
"use strict";
/*
 * #4833 — Docs autosave queue regression: a delayed first response must still
 * acknowledge and advance the base before the queued second edit is sent, so
 * both edits persist in order.
 * Run: node botui/ui/suite/tests/issue_4833_docs_autosave_queue_offline.js
 */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const ROOT = path.resolve(__dirname, "../../../..");
const SAVE = path.join(ROOT, "botui/ui/suite/docs/modules/02_save.js");
const CONFLICT = path.join(ROOT, "botui/ui/suite/docs/modules/02a_save_conflict.js");

const timers = new Map();
let nextTimer = 0;
const context = {
  console, Promise, JSON, Number, String, Object, Array, Math, isFinite,
  encodeURIComponent,
  setTimeout(callback) {
    timers.set(++nextTimer, callback);
    return nextTimer;
  },
  clearTimeout(id) { timers.delete(id); },
  document: {
    hidden: false,
    getElementById: () => null,
    addEventListener: () => {},
    querySelectorAll: () => []
  },
  Blob: class Blob { constructor(parts) { this.size = Buffer.byteLength(parts.join("")); } }
};
context.window = context;
context.window.docsWrites = new Map();
context.setSaveStatus = () => {};
context.docsClearSaveReceipt = () => {};
context.docsShowRefusalOutcome = () => {};
context.docsT = (key, fallback) => fallback || key;
context.SAVE_DEBOUNCE_MS = 1;
context.SAVE_ERR_COLOR = "#b00";
context.SAVE_OK_COLOR = "#070";
let article = { dataset: { docId: "doc-queue" }, innerHTML: "<p>one</p>" };
context.getActiveArticle = () => article;
const requests = [];
const resolvers = [];
context.docsWriteRequest = (url, init) => {
  const body = JSON.parse(init.body);
  requests.push({ url, body });
  return new Promise((resolve) => { resolvers.push(resolve); });
};
context.docsConflictGuard = () => ({
  MAX_RETRIES: 2,
  enabled: true,
  reconcile: () => Promise.resolve({ body: article.innerHTML, expectedVersion: 1, merged: false }),
  observe: () => ({ mismatch: false }),
  accept: (docId, entry, saved, body) => {
    entry.baseVersion = Number(saved.new_version);
    entry.baseContent = body;
    return entry.baseVersion;
  },
  state: () => ({ baseVersion: 2 }),
  pending: () => [],
  status: () => "",
  settle: () => {}
});
vm.createContext(context);
vm.runInContext(fs.readFileSync(CONFLICT, "utf8"), context, { filename: CONFLICT });
// The queue calls docsSendSave; fail if the old sync path emits whole bodies.
context.docsSendSave = (docId, entry, localBody) => {
  const payload = {
    id: docId,
    content: localBody,
    title: entry.title,
    expected_version: entry.baseVersion
  };
  const body = JSON.stringify(payload);
  const expected = entry.baseVersion;
  requests.push({ url: "/api/docs/autosave", body: payload });
  return new Promise((resolve) => {
    resolvers.push({
      resolve: () => resolve({
        saved: {
          id: docId, success: true, previous_version: String(expected), new_version: "2"
        },
        body: localBody,
        prepared: { expectedVersion: expected }
      })
    });
  });
};
vm.runInContext(fs.readFileSync(SAVE, "utf8"), context, { filename: SAVE });

(async () => {
  context.scheduleSave("doc-queue", "<p>one edited</p>", "Doc");
  const firstFlush = context.flushDocSave("doc-queue");
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(requests.length, 1);
  assert.equal(requests[0].body.expected_version, undefined);
  // A second edit arrives while the first request is still in flight.
  context.scheduleSave("doc-queue", "<p>one edited</p><p>two edited</p>", "Doc");
  // Expire the debounce while the first write is still in flight. setImmediate
  // alone cannot guarantee that a real one-millisecond timer has fired.
  assert.equal(timers.size, 1);
  const [timer, fire] = timers.entries().next().value;
  timers.delete(timer);
  fire();
  await Promise.resolve();
  assert.equal(requests.length, 1, "only one save is in flight at a time");
  resolvers.shift().resolve();
  await firstFlush;
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(requests.length, 2, "the queued edit is sent after the first ack");
  assert.equal(requests[1].body.expected_version, 2, "the queued edit uses the acknowledged version");
  assert.equal(requests[1].body.content, "<p>one edited</p><p>two edited</p>");
  resolvers.shift().resolve();
  await context.flushDocSave("doc-queue");
  assert.equal(context.docsWrites.has("doc-queue"), false);
  console.log("issue_4833_docs_autosave_queue_offline: OK");
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
