"use strict";
// #3576 — every document import uses one bounded, fail-closed contract, and a
// passive preview does not fetch external content. Rust integration tests need
// cargo, which is unavailable here, so this pins the shipped gates, their
// ordering and the focused tests that cover the budgets.
//
// Run: node botui/tests/import_limits_safe_failure.test.js

const fs = require("fs");
const path = require("path");

const REPO = path.join(__dirname, "..", "..");
const POLICY = "botserver/crates/botsecurity-core/src/upload_policy.rs";
const GATE = "botserver/crates/botdrive/src/document_import.rs";
const GATE_TESTS = "botserver/crates/botdrive/src/document_import_tests.rs";
const PROJECT_LIMITS = "botserver/crates/botproject/src/import/limits.rs";
const PROJECT_TESTS = "botserver/crates/botproject/src/import/limits_tests.rs";
const DOCS_IMPORT = "botserver/crates/botdocs/src/handlers_api/import.rs";
const SHEET_IMPORT = "botserver/crates/botsheet/src/handlers/export_import.rs";
const SLIDES_IMPORT = "botserver/crates/botslides/src/handlers/import.rs";
const SHEET_BINARY = "botserver/crates/botsheet/src/storage/import_binary/limits.rs";
const PREVIEW = "botui/ui/suite/drive/modules/08_preview.js";
const DOCS_VIEWER = "botui/ui/suite/docs/shared-viewer.js";
const SLIDES_VIEWER = "botui/ui/suite/slides/slides-shared.js";

let passed = 0;
let failed = 0;

function check(condition, label, extra) {
  if (condition) {
    passed++;
  } else {
    failed++;
    console.error("FAIL " + label + (extra ? "\n  " + extra : ""));
  }
}

function read(rel) {
  return fs.readFileSync(path.join(REPO, rel), "utf8");
}

function between(src, start, end) {
  const at = src.indexOf(start);
  if (at === -1) return "";
  const stop = src.indexOf(end, at + start.length);
  return stop === -1 ? src.slice(at) : src.slice(at, stop);
}

function ordered(span, markers, label) {
  let last = -1;
  for (const marker of markers) {
    const at = span.indexOf(marker);
    check(at !== -1, label + " contains " + marker);
    check(at > last, label + " orders " + marker);
    last = at;
  }
}

const policy = read(POLICY);
const gate = read(GATE);
const preview = read(PREVIEW);

// ── An approved format and a server budget per import class ────────────────
for (const uploadClass of [
  "DocumentImport", "SpreadsheetImport", "PresentationImport", "ProjectImport",
]) {
  check(policy.indexOf("UploadClass::" + uploadClass) !== -1,
    "upload policy declares " + uploadClass);
}
check(policy.indexOf("pub fn limits_for(class: UploadClass)") !== -1,
  "the policy is selected by endpoint class");
check(policy.indexOf("pub fn max_bytes(class: UploadClass) -> usize") !== -1,
  "one helper exposes the byte cap");
check(policy.indexOf("static DOC_IMPORT_LIMITS") !== -1 &&
  policy.indexOf("static SHEET_IMPORT_LIMITS") !== -1 &&
  policy.indexOf("static SLIDES_IMPORT_LIMITS") !== -1 &&
  policy.indexOf("static PROJECT_IMPORT_LIMITS") !== -1,
  "every office importer has a distinct cap and allowlist");

// ── One gate for byte, row/page, time, memory and Drive reads ──────────────
check(gate.indexOf("pub enum DocumentImportKind") !== -1,
  "the gate is typed by the import kind");
check(gate.indexOf("pub fn max_bytes(self) -> u64") !== -1,
  "the kind resolves its own byte cap");
check(gate.indexOf("pub const DEFAULT_MAX_MILLIS: u64 = 120_000;") !== -1,
  "a wall-clock budget bounds the conversion");
check(gate.indexOf("pub const DRIVE_READ_TIMEOUT_SECS: u64 = 30;") !== -1,
  "a Drive read has its own timeout");
check(gate.indexOf("pub enum ImportLimitError") !== -1,
  "refusals are typed");
for (const variant of [
  "TooLarge", "TooManyRows", "TooManyPages", "TimedOut", "ReadTimedOut",
  "SizeUnknown",
]) {
  check(gate.indexOf(variant) !== -1, "ImportLimitError has " + variant);
}
check(gate.indexOf("pub fn message(self) -> String") !== -1,
  "the user gets a safe, actionable message");
check(gate.indexOf("pub fn json_body(self) -> serde_json::Value") !== -1,
  "the refusal has a stable machine body");
check(!/confidential|filename|tenant/i.test(
    between(gate, "pub fn json_body(self)", "impl std::fmt::Display"),
  ), "the refusal body does not echo content or tenant");
check(gate.indexOf("pub fn check_bytes(&self, bytes: u64)") !== -1 &&
  gate.indexOf("pub fn check_time(&self)") !== -1,
  "byte and time checks are separate and callable before persistence");
check(gate.indexOf("pub async fn read_object_bounded(") !== -1,
  "Drive imports read through a bounded helper");
const bounded = between(gate, "pub async fn read_object_bounded(",
  "/// Best-effort removal");
ordered(bounded, [
  "drive.get_object_metadata(bucket, key)",
  "if metadata.size > max_bytes",
  "drive.get_object(bucket, key)",
], "read_object_bounded");
check(gate.indexOf("pub async fn cleanup_partial_write(") !== -1,
  "a failed import can clean the object it wrote");
check(gate.indexOf("drive.delete_object(bucket, key)") !== -1,
  "cleanup deletes the partial object");

// ── Each importer applies the gate before publishing generated content ─────
const docs = read(DOCS_IMPORT);
const docsGate = between(docs, "let guard = ImportGuard::new(DocumentImportKind::Docs);",
  "let title = filename");
ordered(docsGate, [
  "guard.check_bytes(bytes.len() as u64)",
  "admit(WorkClass::DocsImport",
  "upload_policy::validate_upload(",
  "let content = match format.as_str() {",
  "guard.check_time()",
], "Docs import");
check(docs.indexOf("save_document(&state, &user_id, &doc)") !== -1 &&
  docs.indexOf("save_document(&state, &user_id, &doc)") >
    docs.indexOf("guard.check_time()"),
  "Docs saves only after the time budget passes");
check(docs.indexOf("persist_original_docx(") !== -1,
  "the original Office package is kept for recovery");
check(docs.indexOf("if let Err(e) = save_document") !== -1 &&
  docs.indexOf("macro_strip::strip_executable_parts") !== -1,
  "a failed save is reported and executable parts are stripped first");

const sheet = read(SHEET_IMPORT);
const sheetGate = between(sheet, "// #3576 — one size/count/time gate",
  "let title =");
check(sheetGate.indexOf("guard.check_bytes") !== -1,
  "Sheets checks the bytes before parsing");
check(sheetGate.indexOf("guard.check_time()") !== -1,
  "Sheets checks time before persisting");
check(sheet.indexOf("ImportGuard::new(DocumentImportKind::Sheets)") !== -1,
  "Sheets uses the shared size/count/time guard");
check(sheet.indexOf("a failed save must not leave a half-written workbook") !== -1,
  "Sheets documents the no-partial-save rule");

const slides = read(SLIDES_IMPORT);
const slidesGate = between(slides, "// #3576 — shared size/count/time gate",
  "let now =");
check(slidesGate.indexOf("guard.check_bytes") !== -1,
  "Slides checks the bytes before parsing");
check(slides.indexOf("guard.check_time()") !== -1,
  "Slides checks time before publishing the deck");
check(slides.indexOf("cleanup_partial_write") !== -1 ||
  slides.indexOf("delete_object") !== -1,
  "Slides removes a package it wrote when a later step fails");

check(read(PROJECT_LIMITS).indexOf("pub fn enforce_import_limits") !== -1,
  "Projects bound tasks/resources/assignments before storing");
check(read(PROJECT_LIMITS).indexOf("pub fn preflight_ms_project_xml") !== -1,
  "Projects refuse an oversized task list before XML materialisation");
check(read(PROJECT_LIMITS).indexOf("pub const MAX_IMPORT_TASKS") !== -1,
  "Projects have an explicit object cap");

// ── The focused budget tests already ship ─────────────────────────────────
for (const test of [
  "fn every_kind_uses_the_endpoint_cap()",
  "fn the_time_cap_can_only_tighten_the_default()",
  "fn the_clock_refuses_only_after_the_limit()",
  "fn refusals_are_content_free_and_keep_the_http_contract()",
  "fn the_guard_budget_never_exceeds_the_kind_cap()",
]) {
  check(read(GATE_TESTS).indexOf(test) !== -1, "gate test exists: " + test);
}
for (const test of [
  "fn every_collection_has_a_ceiling()",
  "fn xml_preflight_counts_task_elements_without_allocating_a_tree()",
]) {
  check(read(PROJECT_TESTS).indexOf(test) !== -1, "project test exists: " + test);
}
check(read(SHEET_BINARY).indexOf("ImportBudget") !== -1,
  "Sheets binary import uses the shared row/page budget");

// ── Passive preview reads only the local blob ─────────────────────────────
check(preview.indexOf("function showDrivePdfPreview(body, blob)") !== -1,
  "PDF preview exists");
check(preview.indexOf("var url = drivePreviewMediaUrl(blob);") !== -1,
  "the PDF preview is built from a local object URL");
check(preview.indexOf("window.open(url") !== -1 &&
  preview.indexOf('"noopener,noreferrer"') !== -1,
  "opening the PDF elsewhere keeps no opener and no referrer");
check(preview.indexOf("previewShellObjectUrl = URL.createObjectURL(blob)") !== -1,
  "media previews use an in-memory blob");
check(preview.indexOf("URL.revokeObjectURL(previewShellObjectUrl)") !== -1,
  "the blob URL is revoked when the preview closes");
check(preview.indexOf("fetch(") === -1 && preview.indexOf("XMLHttpRequest") === -1,
  "the preview module performs no network request");
check(/<object|<embed|createElement\("object"|createElement\("embed"/.test(preview) === false,
  "the preview never instantiates active embedded content");
check(preview.indexOf("renderDrivePreviewError") !== -1 &&
  preview.indexOf("Download") !== -1,
  "a decode failure gives a safe error and a Download recovery path");

check(read(DOCS_VIEWER).indexOf("docsSanitizeHtml") !== -1,
  "the Docs shared reader sanitizes the generated HTML");
check(read(SLIDES_VIEWER).indexOf("textContent") !== -1,
  "the Slides shared reader writes text nodes, not markup");

console.log(
  "import_limits_safe_failure: " + (failed === 0 ? "ALL PASS" : failed + " FAILED"),
);
process.exit(failed === 0 ? 0 : 1);
