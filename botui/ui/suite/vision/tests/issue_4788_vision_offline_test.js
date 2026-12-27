#!/usr/bin/env node
"use strict";

/* #4788 — Vision MVP offline regression: upload/OCR evidence rendering,
 * explicit unsupported object/damage/plate states, history/reopen error states,
 * deterministic fixtures and localized catalogs. Run with:
 *   node botui/ui/suite/vision/tests/issue_4788_vision_offline_test.js */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

function loadModule(rel, extra) {
  const code = read(rel);
  const ctx = Object.assign({
    console,
    setTimeout,
    clearTimeout,
    Promise,
    Number,
    String,
    Object,
    Array,
    Date,
    JSON,
    Math,
    gbT(key, fallback) { return key + "::" + fallback; }
  }, extra || {});
  ctx.window = ctx;
  ctx.globalThis = ctx;
  vm.runInNewContext(code, ctx, { filename: rel });
  return ctx;
}

const evidenceCtx = loadModule("botui/ui/suite/vision/modules/21_vision_evidence.js");
const evidence = evidenceCtx.GBVisionEvidence;
assert.ok(evidence, "evidence module exported");
assert.strictEqual(evidence.kindLabel("barcodes"), "vision-tab-barcodes::Read codes");
assert.strictEqual(evidence.kindLabel("describe"), "vision-alt-tab::Write alternative text");

const hash = "ab".repeat(32);
const fileEvidence = {
  sha256: hash,
  bytes: 2048,
  declared_mime: "image/png",
  detected_mime: "image/png",
  format: "png",
  width: 64,
  height: 32
};
for (const kind of ["objects", "damage", "plates"]) {
  const html = evidence.renderAnalysis({
    id: "run-" + kind,
    kind,
    status: "unsupported",
    capability: "not_implemented",
    engine: "none",
    evidence: fileEvidence,
    parameters: { filename: "sample-shelf.png" }
  }, { digestMatch: "match" });
  assert.ok(html.includes(hash), kind + " keeps the verifiable digest");
  assert.ok(html.includes("vision-status-unsupported"), kind + " shows explicit unsupported status");
  assert.ok(html.includes("vision-explanation-unsupported"), kind + " explains unsupported mode");
  assert.ok(html.includes("Matches the selected file"), kind + " shows digest comparison");
}

const completed = evidence.renderAnalysis({
  id: "run-ocr",
  kind: "ocr",
  status: "completed",
  capability: "recorded",
  engine: "botmodels",
  evidence: fileEvidence,
  text: "SAMPLE RECEIPT 1001",
  parameters: { filename: "sample-receipt.png" }
}, {});
assert.ok(completed.includes("SAMPLE RECEIPT 1001"), "OCR text is rendered as reviewable text");
assert.ok(completed.includes("vision-recognized-text"), "text review section is present");

const historyHtml = evidence.renderHistory([
  { id: "run-1", kind: "objects", status: "unsupported", evidence: fileEvidence, created_at: "2026-01-15T10:00:00Z" }
], { selectedId: "run-1" });
assert.ok(historyHtml.includes('data-review-id="run-1"'), "history rows remain reopenable");
assert.ok(historyHtml.includes("Object detection"), "history uses the localized mode label");

const stateCtx = loadModule("botui/ui/suite/vision/modules/31_vision_app_state.js");
const state = stateCtx.GBVisionAppState;
assert.ok(state, "app state module exported");
for (const mode of ["objects", "damage", "plates"]) {
  assert.strictEqual(state.isUnsupportedMode(mode), true, mode + " is explicitly unsupported");
  assert.ok(state.modeNotice(mode).startsWith("vision-mode-notice-unsupported::"));
}
assert.strictEqual(state.isUnsupportedMode("ocr"), false);
assert.strictEqual(state.modeNotice("ocr"), "");
assert.strictEqual(state.analysisError(401), "vision-analysis-sign-in::Sign in to analyze images.");
assert.strictEqual(state.analysisError(403), "vision-analysis-forbidden::You do not have permission to analyze images.");
assert.strictEqual(state.analysisError(400), "vision-analysis-invalid-image::The server could not read this file as a supported image.");
assert.strictEqual(state.analysisError(413), "vision-file-too-large::File too large (max. 10MB)");
assert.strictEqual(state.analysisError(500), "vision-analysis-failed::Analysis failed");
assert.strictEqual(state.historyError("auth"), "vision-history-sign-in::Sign in to view your analysis history.");
assert.strictEqual(state.historyError("forbidden"), "vision-history-forbidden::You do not have permission to view this analysis history.");
assert.strictEqual(state.reviewError(state.reviewErrorCode(404)), "vision-review-not-found::This analysis run is no longer available.");
assert.strictEqual(state.reviewError(state.reviewErrorCode(403)), "vision-review-forbidden::You do not have permission to reopen this analysis.");

const html = read("botui/ui/suite/vision/vision.html");
assert.ok(!html.includes("gb-state-loading"), "stale static loading banner is removed");
assert.ok(!html.includes("gb-state-error"), "stale static service-unavailable banner is removed");
assert.ok(html.includes('id="visionModeNotice"'), "mode notice region exists");
assert.ok(html.includes("/suite/vision/vision-app-state.css"), "state styles use absolute suite path");
assert.ok(html.includes("/suite/vision/modules/31_vision_app_state.js"), "app state module is loaded");
assert.ok(html.indexOf("31_vision_app_state.js") < html.indexOf("vision.js"), "state module loads before vision.js");
assert.ok(html.includes("/suite/vision/fixtures/") === false, "fixtures are not hardcoded in the page");

const app = read("botui/ui/suite/vision/vision.js");
assert.ok(app.includes("objects: true, damage: true, plates: true"), "unsupported modes are clickable");
assert.ok(app.includes("reviewErrorCode"), "review detail failures map to honest states");
assert.ok(app.includes("visionReviewRetry"), "review failures offer retry");
assert.ok(app.includes("historyError"), "history failures distinguish auth and permission errors");

const localeKeys = [
  "vision-mode-notice-unsupported",
  "vision-analysis-sign-in",
  "vision-analysis-forbidden",
  "vision-analysis-invalid-image",
  "vision-analysis-rate-limited",
  "vision-history-sign-in",
  "vision-history-forbidden",
  "vision-review-sign-in",
  "vision-review-forbidden",
  "vision-review-not-found",
  "vision-review-load-failed"
];
for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
  const catalog = read("botlib/locales/" + locale + "/vision-scan.ftl");
  for (const key of localeKeys) {
    assert.ok(new RegExp("^" + key + " = .+", "m").test(catalog),
      locale + " is missing " + key);
  }
}

function pngDimensions(bytes) {
  assert.ok(bytes.slice(0, 8).equals(Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])), "PNG magic");
  return { width: bytes.readUInt32BE(16), height: bytes.readUInt32BE(20) };
}
const receipt = fs.readFileSync(path.join(ROOT, "botui/ui/suite/vision/fixtures/sample-receipt.png"));
const shelf = fs.readFileSync(path.join(ROOT, "botui/ui/suite/vision/fixtures/sample-shelf.png"));
const invoice = fs.readFileSync(path.join(ROOT, "botui/ui/suite/vision/fixtures/sample-invoice.pdf"));
assert.deepStrictEqual(pngDimensions(receipt), { width: 64, height: 32 });
assert.deepStrictEqual(pngDimensions(shelf), { width: 80, height: 48 });
assert.ok(invoice.slice(0, 5).toString() === "%PDF-", "PDF fixture magic");

console.log("issue 4788 Vision MVP offline checks: PASS");
