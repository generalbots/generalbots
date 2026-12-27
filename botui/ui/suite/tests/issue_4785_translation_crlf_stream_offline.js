#!/usr/bin/env node
"use strict";
/* #4785 — CRLF SSE frames are parsed even when CRLF spans reader chunks. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const source = fs.readFileSync(
  path.join(__dirname, "../translation/modules/06_run.js"),
  "utf8"
);
const currentStart = source.indexOf("  function isCurrentDraft(");
const currentEnd = source.indexOf("\n\n  function patchSegment(", currentStart);
const readStart = source.indexOf("  function readStream(");
const readEnd = source.indexOf("\n\n  function translate(", readStart);
assert.ok(currentStart >= 0 && currentEnd > currentStart, "current-draft guard remains available");
assert.ok(readStart >= 0 && readEnd > readStart, "stream reader remains available");

const A = {
  state: {
    activeDraftId: "draft-1",
    loadSequence: 3,
    draft: { id: "draft-1", segments: [{ id: "seg-1", target: "old", status: "pending" }] }
  },
  render: { segments() {}, syncReview() {} },
  statusLabel(value) { return value; },
  SEGMENT_STATUS: {}
};
const row = {
  querySelector(selector) {
    if (selector === ".gb-tr-seg-target") return { value: "old" };
    if (selector === ".gb-tr-badge") return { textContent: "" };
    return null;
  }
};
const bytes = text => new TextEncoder().encode(text);
const wire = 'event: segment\r\ndata: {"id":"seg-1","target":"Bonjour","status":"done"}\r\n\r\n';
const cut = wire.indexOf("\r\n") + 1; // Split between CR and LF.
const chunks = [bytes(wire.slice(0, cut)), bytes(wire.slice(cut))];
const context = {
  A,
  document: { querySelector() { return row; }, activeElement: null },
  TextDecoder
};
vm.runInNewContext(
  source.slice(currentStart, readEnd) +
  "\nthis.readStream = readStream;",
  context
);

(async () => {
  await context.readStream({ body: { getReader() {
    return { read() { return Promise.resolve(chunks.length
      ? { done: false, value: chunks.shift() }
      : { done: true }); } };
  } } }, "draft-1", 3);
  assert.equal(A.state.draft.segments[0].target, "Bonjour", "CRLF segment frame updates the target");
  assert.equal(A.state.draft.segments[0].status, "done", "CRLF segment frame updates the status");
  console.log("issue 4785 Translation CRLF stream: PASS");
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
