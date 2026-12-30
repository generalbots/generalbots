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
const statusLabel = { textContent: "" };
const preview = {
  state,
  MAX_POLLS: 10,
  STABLE_CYCLES: 3,
  byId: id => id === "gbPreviewStatus" ? statusLabel : {},
  fetchPreviewFile: async () => response.slice(),
  mimeOf: () => "text/plain",
  render(bytes) { renders.push([bytes[0], bytes[1025]]); },
  recents: { record(current, version) { versions.push(version); } },
  status(message, kind) { statusLabel.textContent = message; assert.notEqual(kind, "error", message); },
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
  assert.deepEqual(renders, [[65, 66]], "the viewer renders the changed byte");
  assert.notEqual(state.signature, initial);
  assert.deepEqual(versions, [state.signature], "Recent receives the updated version");

  // This same-size edit leaves the old sum(bytes[i] * (i + 1)) unchanged:
  // byte 0 increases by two while byte 1 decreases by one.
  const collidingEdit = edited.slice();
  collidingEdit[0] = 67;
  collidingEdit[1] = 64;
  response = collidingEdit;
  const beforeCollisionEdit = state.signature;
  await poll();
  assert.notEqual(state.signature, beforeCollisionEdit, "offsetting byte edits change the signature");
  assert.deepEqual(renders, [[65, 66], [67, 66]], "the viewer renders the colliding two-byte edit");
  assert.equal(versions.length, 2, "Recent receives each distinct version");
  await poll();
  assert.equal(renders.length, 2);
  assert.equal(versions.length, 2, "identical polling responses do not duplicate updates");
  statusLabel.textContent = "Saved to Drive";
  await poll();
  await poll();
  assert.equal(statusLabel.textContent, "Saved to Drive", "stable polling preserves action results");
  console.log("issue 4767 Preview same-size watch edits: PASS");
})().catch(error => { console.error(error); process.exitCode = 1; });
