#!/usr/bin/env node
"use strict";

/*
 * #3521 — offline contract for verifiable Vision evidence.
 *
 * A recognition result must come from recorded evidence, not from a constant:
 *   1. the review module renders the SHA-256, size, dimensions and engine;
 *   2. legacy labels/confidence are never rendered as findings;
 *   3. the server records evidence and reports `unsupported`/`rejected`;
 *   4. the review list selects a run and keeps the digest visible;
 *   5. every new string ships in all ten locale catalogs.
 *
 * Run: node botui/ui/suite/tests/issue_3521_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const KEYS = [
    "vision-status-unsupported",
    "vision-status-rejected",
    "vision-status-unknown",
    "vision-evidence-heading",
    "vision-evidence-empty",
    "vision-evidence-sha256",
    "vision-evidence-bytes",
    "vision-evidence-dimensions",
    "vision-evidence-declared-type",
    "vision-evidence-detected-type",
    "vision-evidence-engine",
    "vision-evidence-engine-none",
    "vision-evidence-unavailable",
    "vision-evidence-file-match",
    "vision-evidence-matches",
    "vision-evidence-mismatch",
    "vision-evidence-not-compared",
    "vision-evidence-filename",
    "vision-evidence-recorded-at",
    "vision-evidence-raw",
    "vision-explanation-unsupported",
    "vision-explanation-rejected",
    "vision-explanation-unavailable",
    "vision-explanation-failed",
    "vision-explanation-completed",
    "vision-explanation-legacy",
    "vision-review-heading",
    "vision-review-hint",
    "vision-review-empty",
    "vision-review-recorded",
    "vision-review-back"
];

function read(file) {
    return fs.readFileSync(path.join(ROOT, file), "utf8");
}

function tWithParams(key, fallback, params) {
    let text = fallback != null ? fallback : key;
    Object.keys(params || {}).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
}

const sandbox = { window: { gbT: tWithParams }, console, Date };
vm.createContext(sandbox);
vm.runInContext(read("botui/ui/suite/vision/modules/21_vision_evidence.js"), sandbox);
const V = sandbox.window.GBVisionEvidence;
assert(V, "the review module exports GBVisionEvidence");

assert.strictEqual(V.statusKey("unsupported"), "unsupported");
assert.strictEqual(V.statusKey("bogus"), "unknown");
assert.strictEqual(V.statusLabel("rejected"), "Not a recognised image");
assert.strictEqual(V.formatBytes(2048), "2.0 KB");
assert.strictEqual(V.dimensionText({ width: 640, height: 480 }), "640 × 480 px");
assert.strictEqual(V.digestMatch("abc", "abc"), "match");
assert.strictEqual(V.digestMatch("abc", "abd"), "mismatch");
assert.strictEqual(V.digestMatch("", "abd"), "unknown");

const digest = "ab".repeat(32);
const evidence = {
    sha256: digest,
    bytes: 2048,
    declared_mime: "image/png",
    detected_mime: "image/png",
    format: "png",
    width: 640,
    height: 480
};
const html = V.renderAnalysis({
    id: "run-1",
    status: "unsupported",
    kind: "ocr",
    capability: "not_implemented",
    engine: "none",
    evidence,
    labels: ["detected"],
    confidence: "0.95",
    parameters: { filename: "receipt.png" },
    created_at: "2026-12-13T10:00:00Z"
}, { digestMatch: "match" });

assert(html.includes(digest), "the full server digest is rendered");
assert(html.includes("640 × 480 px"), "the measured dimensions are rendered");
assert(html.includes("2.0 KB"), "the measured size is rendered");
assert(html.includes("None connected"), "the missing engine is explicit");
assert(html.includes("Matches the selected file"), "the client re-check is rendered");
assert(html.includes("No recognition engine is connected"), "the unsupported reason is explicit");
assert(!html.includes("0.95"), "a stored confidence is never rendered");
assert(!/"detected"/.test(html), "a stored label is never rendered");
assert(!html.includes("confidence"), "the review view has no confidence field");

const legacy = V.renderAnalysis({ status: "completed", labels: ["detected"], confidence: "0.95" });
assert(legacy.includes("predates verifiable evidence"), "legacy rows are labelled as legacy");
assert(legacy.includes("No verifiable evidence"), "legacy rows render no evidence");
assert(!legacy.includes("0.95"), "legacy confidence is hidden");
assert(!legacy.includes(">detected<"), "legacy labels are hidden");

const list = V.renderHistory([
    { id: "run-1", kind: "ocr", status: "unsupported", created_at: "2026-12-13T10:00:00Z", evidence },
    { id: "run-2", kind: "plates", status: "rejected", created_at: "2026-12-13T09:00:00Z" }
], { selectedId: "run-1" });
assert(list.includes('data-review-id="run-1"'), "the review row is selectable");
assert(list.includes("selected"), "the selected row is marked");
assert(list.includes(digest.slice(0, 12)), "the row keeps the digest prefix visible");
assert(list.includes("Not a recognised image"), "the row states the rejected status");

const escaped = V.renderHistoryItem({ id: '"><script>', kind: "ocr", status: "rejected" }, false);
assert(escaped.includes("&quot;&gt;&lt;script&gt;"), "review ids are escaped before rendering");

const page = read("botui/ui/suite/vision/vision.html");
assert(page.includes("/suite/vision/modules/21_vision_evidence.js"), "the page loads the evidence module first");
assert(page.includes('id="btnBackToUpload"'), "the review view offers a way back to the upload");
assert(page.includes('data-i18n="vision-review-heading"'), "the history panel is the review view");

const app = read("botui/ui/suite/vision/vision.js");
assert(app.includes("window.GBVisionEvidence"), "the app renders through the evidence module");
assert(app.includes("renderHistory"), "the app renders the review list");
assert(app.includes("clientDigest"), "the app recomputes the digest before upload");
assert(!app.includes("confidenceValue"), "the app has no confidence renderer");
assert(!app.includes("result-confidence"), "the app no longer emits confidence bars");

const handlers = read("botserver/crates/botvision/src/handlers.rs");
assert(handlers.includes("evidence::decode_data_url"), "the server decodes the uploaded bytes");
assert(handlers.includes("evidence::inspect"), "the server measures the uploaded bytes");
assert(handlers.includes('("unsupported", "not_implemented")'), "a readable image is unsupported, never fabricated");
assert(handlers.includes("evidence,"), "the analysis response carries evidence");
assert(!handlers.includes('"detected"'), "the old constant label is gone");
assert(!handlers.includes("Decimal::new(95"), "the old constant confidence is gone");

const storage = read("botserver/crates/botvision/src/storage.rs");
assert(storage.includes("ADD COLUMN IF NOT EXISTS evidence"), "existing installs gain the evidence column");
const manifest = read("botserver/crates/botvision/Cargo.toml");
assert(manifest.includes("sha2 ="), "the crate hashes evidence with sha2");
assert(manifest.includes("hex ="), "the crate renders the digest as hex");

for (const locale of LOCALES) {
    const catalog = read(`botlib/locales/${locale}/suite-apps-extra.ftl`);
    for (const key of KEYS) {
        assert(catalog.includes(`${key} =`), `${locale} carries ${key}`);
    }
}

console.log("issue_3521_offline: all checks passed");
