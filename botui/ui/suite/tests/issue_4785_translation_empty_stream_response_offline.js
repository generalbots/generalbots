#!/usr/bin/env node
"use strict";
/* #4785 — the server's 200 JSON no-pending response is not an SSE stream. */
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
const translateStart = source.indexOf("  function translate() {");
const translateEnd = source.indexOf("\n\n  function fileName(", translateStart);
assert.ok(currentStart >= 0 && currentEnd > currentStart, "current-draft guard remains available");
assert.ok(translateStart >= 0 && translateEnd > translateStart, "translate action remains available");

const A = {
  state: { draft: { id: "draft-1" }, activeDraftId: "draft-1", loadSequence: 4 },
  actions: { setBusy() {}, fail(error) { throw error; } },
  setStatus(message) { this.status = message; },
  t(key) { return key; }
};
let translateCalls = 0;
let refreshed = 0;
let rendered = 0;
const context = {
  A,
  api: {
    stream() {
      return Promise.resolve({
        ok: true,
        body: {},
        headers: { get: () => "application/json" },
        json: () => Promise.resolve({ code: "translation_nothing_pending", segments: [] })
      });
    },
    getDraft() {
      refreshed += 1;
      return Promise.resolve({ draft: { id: "draft-1", segments: [{ id: "seg-1", status: "done" }] } });
    },
    translate() {
      translateCalls += 1;
      return Promise.resolve({ draft: { id: "draft-1" } });
    }
  },
  render: {
    draftMeta() {},
    segments() { rendered += 1; }
  }
};
vm.runInNewContext(
  source.slice(currentStart, currentEnd) + "\n" +
  source.slice(translateStart, translateEnd) +
  "\nthis.translate = translate;",
  context
);

(async () => {
  context.translate();
  await new Promise(resolve => setTimeout(resolve, 0));
  assert.equal(translateCalls, 0, "an already-complete job does not start a second translation");
  assert.equal(refreshed, 1, "the current draft is refreshed from the server");
  assert.equal(rendered, 1, "the refreshed segments replace stale client state");
  assert.equal(A.status, "translation-notice-translated", "the stale translating notice is cleared");
  console.log("issue 4785 Translation empty stream response: PASS");
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
