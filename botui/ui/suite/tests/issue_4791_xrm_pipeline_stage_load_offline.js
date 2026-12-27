#!/usr/bin/env node
"use strict";

/* #4791 — the pipeline must not invent default stages when persisted stages are
 * empty, malformed or unavailable. Run with node from the repository root. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const source = fs.readFileSync(path.resolve(__dirname, "../xrm/xrm-pipeline.js"), "utf8");
const container = { innerHTML: "", querySelectorAll() { return []; } };
const pipelineRoot = {
  classList: { toggle() {} },
  querySelectorAll() { return []; },
};
const document = {
  body: { addEventListener() {} },
  addEventListener() {},
  getElementById(id) { return id === "xrm-pipeline-view" ? pipelineRoot : null; },
  querySelector(selector) { return selector === ".pipeline-container" ? container : null; },
};
const window = {
  authHeaders() { return {}; },
  gbT(key, fallback) { return fallback; },
  addEventListener() {},
  dispatchEvent() {},
};
const context = {
  window,
  document,
  CustomEvent: function CustomEvent() {},
  fetch() { return new Promise(() => {}); },
  console,
};
vm.runInNewContext(source, context, { filename: "xrm-pipeline.js" });

async function loadWith(fetcher) {
  context.fetch = fetcher;
  await window.loadXrmStages();
  return container.innerHTML;
}

(async function main() {
  const empty = await loadWith(async () => ({ ok: true, json: async () => [] }));
  assert.match(empty, /This pipeline has no stages yet/);
  assert.match(empty, /stage-add-btn/);
  assert.doesNotMatch(empty, /pipeline-column/);
  assert.deepStrictEqual(Array.from(window.__XRM_PIPELINE_STAGES__), []);

  const malformed = await loadWith(async () => ({ ok: true, json: async () => ({ stages: [] }) }));
  assert.match(malformed, /Pipeline stages could not be loaded/);
  assert.doesNotMatch(malformed, /pipeline-column/);
  assert.deepStrictEqual(Array.from(window.__XRM_PIPELINE_STAGES__), []);

  const failed = await loadWith(async () => ({ ok: false, status: 503 }));
  assert.match(failed, /Pipeline stages could not be loaded/);
  assert.doesNotMatch(failed, /pipeline-column/);

  const valid = await loadWith(async () => ({
    ok: true,
    json: async () => [{ id: "stage-1", name: "qualified", stage_order: 1, probability: 25 }],
  }));
  assert.match(valid, /data-stage="qualified"/);
  assert.doesNotMatch(valid, /data-stage="new"/);
  assert.deepStrictEqual(Array.from(window.__XRM_PIPELINE_STAGES__), ["qualified"]);
  console.log("issue 4791 XRM pipeline stage load states: PASS");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
