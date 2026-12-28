"use strict";

// #4767 — a same-size edit between sample positions must refresh Preview and Recent.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const original = new Uint8Array(2048).fill(65);
const edited = original.slice();
edited[1025] = 66;
const renders = [];
const versions = [];
let response = original;
const state = { conversation: "sample", path: "notes.txt", generation: 1, polls: 0, stable: 0 };
const preview = {
  state,
  MAX_POLLS: 10,
  STABLE_CYCLES: 3,
  byId: () => ({}),
  fetchPreviewFile: async () => response.slice(),
  mimeOf: () => "text/plain",
  render(bytes) { renders.push(bytes[1025]); },
  recents: { record(current, version) { versions.push(version); } },
  status(message, kind) { assert.notEqual(kind, "error", message); },
};
const context = vm.createContext({
  window: {},
  document: { __gb_mod_preview_window: preview, readyState: "loading", addEventListener() {} },
});
for (const file of ["03_media.js", "99_open.js"]) {
  const source = fs.readFileSync(path.join(__dirname, "../js/preview-window", file), "utf8");
  vm.runInContext(source, context, { filename: file });
}

async function poll() {
  preview.poll(state.generation);
  await new Promise(setImmediate);
}

(async () => {
  state.signature = preview.signatureOf(original);
  const initial = state.signature;
  await poll();
  assert.equal(renders.length, 0, "unchanged bytes stay stable");
  response = edited;
  await poll();
  assert.deepEqual(renders, [66], "the viewer renders the changed byte");
  assert.notEqual(state.signature, initial);
  assert.deepEqual(versions, [state.signature], "Recent receives the updated version");
  await poll();
  assert.equal(renders.length, 1);
  assert.equal(versions.length, 1, "identical polling responses do not duplicate updates");
  console.log("issue 4767 Preview same-size watch edits: PASS");
})().catch(error => { console.error(error); process.exitCode = 1; });
