#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const { setImmediate: settle } = require("node:timers/promises");

const receipt = fs.readFileSync(require.resolve("../fixtures/sample-receipt.png"));
const text = "SAMPLE RECEIPT 1001\nTwo sample items, total 42.00";
const run = {
  id: "receipt", kind: "ocr", status: "completed", engine: "botmodels",
  parameters: { source: "sample-fixture", filename: "sample-receipt.png" },
  evidence: { width: 64, height: 32, bytes: receipt.length, ocr_text: text },
  image_url: "data:image/png;base64," + receipt.toString("base64")
};
const shelf = {
  id: "shelf", kind: "objects", status: "unsupported", engine: "none",
  parameters: { source: "sample-fixture", filename: "sample-shelf.png" }
};

function control() {
  return {
    addEventListener(type, handler) { this[type] = handler; },
    contains() { return false; }, removeAttribute() {}, focus() {},
    querySelector() { return null; }
  };
}
const nodes = {};
for (const id of ["historyList", "resultsBody", "resultsTitle", "btnBackToUpload",
  "uploadArea", "fileInput", "visionRetry", "visionReviewRetry", "btnExtractTable"]) nodes[id] = control();
const readers = [], layouts = [];
const details = new Map([[run.id, run], [shelf.id, shelf]]);
const context = vm.createContext({
  document: { getElementById: id => nodes[id], querySelectorAll: () => [] },
  FileReader: class {
    readAsDataURL(file) { this.result = "data:image/png;base64," + file.name; readers.push(this); }
    readAsArrayBuffer() { this.onerror(); }
  },
  async fetch(url, options) {
    if (url === "/api/vision/analyze") return { ok: true, json: async () => run };
    if (url === "/api/vision/layout/parse") {
      layouts.push(JSON.parse(options.body));
      return { ok: true, json: async () => ({}) };
    }
    if (url === "/api/vision/history") return { ok: true, json: async () => ({ items: [run, shelf] }) };
    const item = details.get(url.split("/").pop());
    if (!item) throw new Error("Unexpected offline request");
    return { ok: true, json: async () => item };
  }
});
context.window = context;
for (const file of ["../modules/21_vision_evidence.js", "../vision.js"]) {
  vm.runInContext(fs.readFileSync(require.resolve(file), "utf8"), context, { filename: file });
}

async function review(id) {
  nodes.historyList.click({ target: { closest: () => ({ getAttribute: () => id }) } });
  await settle();
}

(async () => {
  await settle();
  assert.match(nodes.historyList.innerHTML, /Sample · OCR/);
  const evidence = context.GBVisionEvidence;
  const live = evidence.renderAnalysis({ ...run, parameters: {} });
  assert.match(live, /A recognition engine recorded this run/);
  nodes.fileInput.change({ target: { files: [{ name: "pending.png", size: 200, type: "image/png" }] } });
  await review("shelf");
  assert.match(nodes.resultsBody.innerHTML, /No recognition engine/);
  await review("receipt");
  const [panel, raw] = nodes.resultsBody.innerHTML.split("<details");
  assert.match(panel, /Sample · Recognized text/);
  assert.ok(panel.includes(text));
  assert.doesNotMatch(panel, /botmodels|A recognition engine recorded/);
  assert.match(raw, /botmodels/);
  details.set("receipt", shelf);
  await review("receipt");
  assert.match(nodes.resultsBody.innerHTML, /visionReviewRetry/);
  details.set("receipt", run);
  nodes.visionReviewRetry.click();
  await settle();
  assert.match(nodes.resultsBody.innerHTML, /SAMPLE RECEIPT/);
  await review("shelf");
  await review("receipt");
  nodes.btnBackToUpload.click();
  assert.match(nodes.resultsTitle.textContent, /^OCR/);
  assert.match(nodes.resultsBody.innerHTML, /Cancelled/);
  assert.match(nodes.resultsBody.innerHTML, /visionRetry/);
  nodes.fileInput.change({ target: { files: [{ name: "new.png", size: 100, type: "image/png" }] } });
  readers[1].onload();
  await settle();
  readers[0].onload();
  await settle();
  context.GBVisionTableReview = { open: () => false, originalText: () => "", renderFallback() {} };
  await nodes.btnExtractTable.click();
  assert.equal(layouts.length, 1);
  assert.equal(layouts[0].file_name, "new.png");
  assert.equal(layouts[0].data_base64, "new.png", "late reads cannot replace newer upload bytes");
  console.log("Vision sample review and interrupted upload: PASS");
})().catch(error => { console.error(error); process.exitCode = 1; });
