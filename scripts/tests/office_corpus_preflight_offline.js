#!/usr/bin/env node
"use strict";
/*
 * #4245 — deterministic offline preflight/certification runner regression.
 *
 * Runs scripts/office-corpus-preflight.sh against the real repository and
 * against tampered copies to prove it validates pinned hashes, catalog
 * structure, result reports, matrix schema/status enums, reconciliation
 * evidence and native/product not-run honesty, and emits a JSON report.
 *
 * Run: node scripts/tests/office_corpus_preflight_offline.js
 */

const assert = require("assert");
const childProcess = require("child_process");
const fs = require("fs");
const os = require("os");
const path = require("path");

const ROOT = path.resolve(__dirname, "../..");
const SCRIPT = path.join(ROOT, "scripts", "office-corpus-preflight.sh");

function runPreflight(root, reportPath) {
  const args = ["--root", root];
  if (reportPath) args.push("--report", reportPath);
  const result = childProcess.spawnSync("bash", [SCRIPT, ...args], {
    encoding: "utf8",
    maxBuffer: 16 * 1024 * 1024,
  });
  let report = null;
  try {
    report = JSON.parse(result.stdout);
  } catch (error) {
    throw new Error(
      "preflight did not emit JSON: " + error.message +
      "\nstatus=" + result.status +
      "\nstdout=" + result.stdout.slice(0, 1200) +
      "\nstderr=" + result.stderr.slice(0, 1200)
    );
  }
  return { result, report };
}

function copyTree(src, dst) {
  fs.mkdirSync(dst, { recursive: true });
  for (const entry of fs.readdirSync(src, { withFileTypes: true })) {
    const from = path.join(src, entry.name);
    const to = path.join(dst, entry.name);
    if (entry.isDirectory()) {
      copyTree(from, to);
    } else if (entry.isFile()) {
      fs.copyFileSync(from, to);
    }
  }
}

function makeTamperRoot() {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "office-preflight-"));
  copyTree(path.join(ROOT, "botsampledocs"), path.join(root, "botsampledocs"));
  for (const dir of ["bottest", "scripts", "botserver", "botui"]) {
    fs.symlinkSync(path.join(ROOT, dir), path.join(root, dir), "dir");
  }
  const workday = path.join(root, "bottemplates", "sample-workday");
  fs.mkdirSync(workday, { recursive: true });
  fs.symlinkSync(
    path.join(ROOT, "bottemplates", "sample-workday", "sample-workdays-10x10.zip"),
    path.join(workday, "sample-workdays-10x10.zip")
  );
  fs.copyFileSync(
    path.join(ROOT, "bottemplates", "sample-workday", "catalog.json"),
    path.join(workday, "catalog.json")
  );
  return root;
}

function cleanup(root) {
  if (root && fs.existsSync(root)) {
    fs.rmSync(root, { recursive: true, force: true });
  }
}

function readJson(file) {
  return JSON.parse(fs.readFileSync(file, "utf8"));
}

function writeJson(file, value) {
  fs.writeFileSync(file, JSON.stringify(value, null, 2) + "\n");
}

/* 1. Real repository passes and reports every checked surface. */
const real = runPreflight(ROOT);
assert.strictEqual(real.result.status, 0, JSON.stringify(real.report.errors));
assert.strictEqual(real.report.ok, true);
assert.strictEqual(real.report.tool, "office-corpus-preflight");
assert.strictEqual(real.report.deterministic, true);
assert.strictEqual(real.report.errors.length, 0);
assert.strictEqual(real.report.warnings.length, 0);
assert.strictEqual(real.report.checked.manifest_cases, 6);
assert.strictEqual(real.report.checked.matrix_cases, 6);
assert.strictEqual(real.report.checked.results_reports, 6);
assert.strictEqual(real.report.checked.negative_controls, 11);
assert.strictEqual(real.report.checked.catalog_templates, 10);
assert.strictEqual(real.report.checked.catalog_office_entries, 200);
assert.ok(real.report.checked.pinned_files >= 100, "pinned file count");
assert.strictEqual(real.report.checked.offline_fixes, 7);
assert.ok(real.report.checked.commit_evidence_paths >= 30, "commit evidence paths");
assert.strictEqual(real.report.matrix.status, "offline-verified-native-pending");
const failures = Object.fromEntries(
  real.report.matrix.known_failures.map((failure) => [failure.id, failure])
);
assert.strictEqual(failures["LIFECYCLE-NATIVE-DESKTOP-UNAVAILABLE"].status, "not run");
assert.strictEqual(
  failures["LIFECYCLE-DOCX-SAVE-REFUSED-EXPORT-LOSS"].status,
  "fixed-offline-pending-product-reverify"
);
assert.strictEqual(
  failures["LIFECYCLE-XLSX-OPEN-REFUSED-NESTED-ARCHIVE"].status,
  "fixed-offline-pending-product-reverify"
);
assert.strictEqual(failures["LIFECYCLE-PPTX-ORDINARY-SAVE-MISSING"].status, "failed");
for (const failure of Object.values(failures)) {
  assert.strictEqual(failure.blocks_certification, true, failure.id + " must block certification");
}

/* 2. --report writes the same deterministic JSON report. */
const reportDir = fs.mkdtempSync(path.join(os.tmpdir(), "office-preflight-report-"));
try {
  const reportPath = path.join(reportDir, "preflight.json");
  const withReport = runPreflight(ROOT, reportPath);
  assert.strictEqual(withReport.result.status, 0);
  assert.ok(fs.existsSync(reportPath), "report file written");
  assert.deepStrictEqual(readJson(reportPath), withReport.report);
} finally {
  cleanup(reportDir);
}

/* 3. Tampered copies fail closed with specific, actionable diagnostics. */
const tamper = makeTamperRoot();
try {
  const clean = runPreflight(tamper);
  assert.strictEqual(clean.result.status, 0, JSON.stringify(clean.report.errors));
  assert.strictEqual(clean.report.ok, true);
  assert.ok(clean.report.warnings.some((line) => line.includes("git metadata unavailable")));

  // 3a. Pinned fixture byte tamper.
  const fixture = path.join(tamper, "botsampledocs", "cases", "DOCX-AGREEMENT-01.docx");
  const fixtureBytes = fs.readFileSync(fixture);
  fs.writeFileSync(fixture, Buffer.concat([fixtureBytes, Buffer.from("tamper")]));
  let outcome = runPreflight(tamper);
  assert.strictEqual(outcome.result.status, 1);
  assert.strictEqual(outcome.report.ok, false);
  assert.ok(
    outcome.report.errors.some((line) => line.includes("hash mismatch for botsampledocs/cases/DOCX-AGREEMENT-01.docx")),
    outcome.report.errors.join("\n")
  );
  fs.writeFileSync(fixture, fixtureBytes);

  // 3b. Native stage falsely marked PASS/verified.
  const matrixPath = path.join(tamper, "botsampledocs", "matrix.json");
  const originalMatrix = fs.readFileSync(matrixPath, "utf8");
  const matrix = JSON.parse(originalMatrix);
  matrix.cases[0].stages.native_desktop_reopen = "PASS";
  writeJson(matrixPath, matrix);
  outcome = runPreflight(tamper);
  assert.strictEqual(outcome.result.status, 1);
  assert.ok(
    outcome.report.errors.some((line) => line.includes("lifecycle stage native_desktop_reopen must stay 'not run'")),
    outcome.report.errors.join("\n")
  );
  fs.writeFileSync(matrixPath, originalMatrix);

  // 3c. Invalid known_failures status enum.
  const badStatus = JSON.parse(originalMatrix);
  badStatus.known_failures.find((f) => f.id === "LIFECYCLE-PPTX-ORDINARY-SAVE-MISSING").status = "passed";
  writeJson(matrixPath, badStatus);
  outcome = runPreflight(tamper);
  assert.strictEqual(outcome.result.status, 1);
  assert.ok(
    outcome.report.errors.some((line) => line.includes("unexpected status passed")),
    outcome.report.errors.join("\n")
  );
  fs.writeFileSync(matrixPath, originalMatrix);

  // 3d. Matrix summary drift.
  const badSummary = JSON.parse(originalMatrix);
  badSummary.summary.offline_structure_passed = 5;
  writeJson(matrixPath, badSummary);
  outcome = runPreflight(tamper);
  assert.strictEqual(outcome.result.status, 1);
  assert.ok(
    outcome.report.errors.some((line) => line.includes("summary.offline_structure_passed")),
    outcome.report.errors.join("\n")
  );
  fs.writeFileSync(matrixPath, originalMatrix);

  // 3e. Result report falsely marks a lifecycle stage verified.
  const reportPath = path.join(tamper, "botsampledocs", "results", "2026-12-17.1", "DOCX-AGREEMENT-01.json");
  const originalReport = fs.readFileSync(reportPath, "utf8");
  const report = JSON.parse(originalReport);
  report.unmodified.stage_status.open_verified = "verified";
  writeJson(reportPath, report);
  outcome = runPreflight(tamper);
  assert.strictEqual(outcome.result.status, 1);
  assert.ok(
    outcome.report.errors.some((line) => line.includes("report stage_status.open_verified must stay not run")),
    outcome.report.errors.join("\n")
  );
  fs.writeFileSync(reportPath, originalReport);

  // 3f. Catalog/archive structure mismatch.
  const archive = path.join(tamper, "bottemplates", "sample-workday", "sample-workdays-10x10.zip");
  const catalogPath = path.join(tamper, "bottemplates", "sample-workday", "catalog.json");
  const originalCatalog = fs.readFileSync(catalogPath, "utf8");
  const catalog = JSON.parse(originalCatalog);
  catalog.templates.finance.locales.en.brief.sha256 = "0".repeat(64);
  writeJson(catalogPath, catalog);
  outcome = runPreflight(tamper);
  assert.strictEqual(outcome.result.status, 1);
  assert.ok(
    outcome.report.errors.some((line) => line.includes("SHA-256 mismatch for bottemplates/sample-workday/catalog.json")),
    outcome.report.errors.join("\n")
  );
  fs.writeFileSync(catalogPath, originalCatalog);
  assert.ok(fs.statSync(archive).isFile(), "archive remains present for the catalog test");

  // 3g. Reconciled known failure cannot claim live product/native verification.
  const badClaim = JSON.parse(originalMatrix);
  const docxFailure = badClaim.known_failures.find(
    (f) => f.id === "LIFECYCLE-DOCX-SAVE-REFUSED-EXPORT-LOSS"
  );
  docxFailure.reconciliation.product_reverified = true;
  writeJson(matrixPath, badClaim);
  outcome = runPreflight(tamper);
  assert.strictEqual(outcome.result.status, 1);
  assert.ok(
    outcome.report.errors.some((line) => line.includes("must not claim product re-verification")),
    outcome.report.errors.join("\n")
  );
} finally {
  cleanup(tamper);
}

console.log("PASS office_corpus_preflight_offline (real corpus + report + 7 tamper cases)");
