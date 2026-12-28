#!/usr/bin/env node
"use strict";
/* #4785 — the server's 200 JSON no-pending response is not an SSE stream. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const draft = { id: "draft-1", segments: [{ id: "seg-1", status: "done" }] };
const calls = [];
const A = {
  state: { draft, activeDraftId: draft.id, loadSequence: 4 },
  setStatus(message) { this.status = message; },
  t(key) { return `localized:${key}`; },
  api: {
    async stream(id) {
      calls.push(["stream", id]);
      return Response.json({
        code: "translation_nothing_pending",
        segments: [],
        cost_micro: 0,
        latency_ms: 0
      });
    },
    async getDraft(id) {
      calls.push(["getDraft", id]);
      return { draft };
    },
    async translate(id) {
      calls.push(["translate", id]);
      return { draft };
    }
  },
  render: {
    draftMeta() { calls.push(["draftMeta"]); },
    segments() { calls.push(["segments"]); }
  }
};

const context = vm.createContext({
  window: { GBTranslation: A },
  document: { getElementById() { return null; } }
});
for (const filename of ["05_actions.js", "06_run.js"]) {
  const source = fs.readFileSync(path.join(__dirname, "../translation/modules", filename), "utf8");
  vm.runInContext(source, context, { filename });
}

(async () => {
  A.actions.translate();
  assert.equal(A.state.busy, true);
  assert.equal(A.status, "localized:translation-notice-translating");
  await new Promise(resolve => setImmediate(resolve));

  assert.deepEqual(calls, [["stream", draft.id]], "no retry, draft refresh or re-render");
  assert.equal(A.state.draft, draft);
  assert.deepEqual(A.state.draft.segments, [{ id: "seg-1", status: "done" }]);
  assert.equal(A.status, "localized:translation-error-nothing-pending");
  assert.equal(A.state.busy, false, "translation controls are released");
  console.log("issue 4785 Translation empty stream response: PASS");
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
