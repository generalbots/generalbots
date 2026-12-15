#!/usr/bin/env node
"use strict";

/*
 * #3710 — the server side of the Docs conflict guard: POST /api/docs/save and
 * /api/docs/autosave accept an optional `expected_version`, refuse a stale one
 * with `409 doc_save_version_conflict` naming the current revision and body,
 * and keep the historical unconditional write when the field is absent.
 *
 * Source contract plus the shipped guard recovering from the exact refusal
 * body the server produces. No browser, no cargo: the Rust assertions are
 * structural (the crate's own unit tests cover the helpers) and fail if the
 * conditional write or the flat 409 fields disappear.
 *
 * Run: node botui/ui/suite/tests/issue_3710_docs_autosave_conditional_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const TYPES = "botserver/crates/botdocs/src/types_core.rs";
const CRUD = "botserver/crates/botdocs/src/handlers_api/crud.rs";
const DRIVE = "botserver/crates/botdocs/src/storage_drive.rs";
const GATE = "botserver/crates/botdocs/src/storage_save_version.rs";
const PAYLOAD = "botserver/crates/botdocs/src/storage_save_back/payload.rs";
const DOCS = "botbook/src/08-rest-api-tools/docs-api.md";
const GUARD = "botui/ui/suite/docs/docs-conflict-guard.js";
const MERGE_ENGINE = "botui/ui/suite/docs/docs-conflict-merge.js";

let passed = 0;
let failed = 0;

function check(condition, message, detail) {
  if (condition) {
    passed += 1;
    console.log("PASS " + message);
    return;
  }
  failed += 1;
  console.error("FAIL " + message + (detail === undefined ? "" : " — " + detail));
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

/* The struct body up to the closing brace on its own line. */
function block(source, header) {
  const start = source.indexOf(header);
  if (start < 0) return "";
  const end = source.indexOf("\n}", start);
  return end < 0 ? source.slice(start) : source.slice(start, end + 2);
}

function loadGuard() {
  const sandbox = { console: { log() {}, error() {}, warn() {}, debug() {} }, Date };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(read(MERGE_ENGINE), sandbox, { filename: MERGE_ENGINE });
  vm.runInContext(read(GUARD), sandbox, { filename: GUARD });
  return sandbox.DocsConflictGuard;
}

async function main() {
  const types = read(TYPES);
  const crud = read(CRUD);
  const drive = read(DRIVE);
  const gate = read(GATE);
  const payload = read(PAYLOAD);
  const docs = read(DOCS);
  const guardSource = read(GUARD);

  /* 1. The request carries the precondition and stays backwards compatible. */
  const request = block(types, "pub struct DocsSaveRequest");
  check(/pub expected_version:\s*Option<u64>/.test(request),
    "DocsSaveRequest carries an optional expected_version");
  check(/#\[serde\(default\)\][\s\S]{0,200}?pub expected_version:/.test(request),
    "expected_version is serde-defaulted so an old body still deserializes");
  check(request.indexOf("pub content: String") < request.indexOf("pub expected_version"),
    "content stays required: only the precondition is new");

  /* 2. Both entry points thread it into the storage request. */
  const threaded = crud.split("expected_version: req.expected_version").length - 1;
  check(threaded === 2,
    "save and autosave both pass expected_version to the storage layer",
    String(threaded));

  /* 3. The gate runs before the body is written, and absent means allow. */
  const gateAt = drive.indexOf("version_allows(expected_version");
  const writeAt = drive.indexOf("content.as_bytes()");
  check(gateAt >= 0 && writeAt > gateAt,
    "the version precondition is checked before the body write");
  check(/None => true/.test(gate),
    "an absent expected_version keeps the unconditional write (old callers)");
  check(/DocsSaveError::VersionConflict\(Box::new\(DocsVersionConflict/.test(drive),
    "a stale version returns the typed Docs version conflict");

  /* 4. The 409 body is exactly what the client guard reads. */
  check(/"doc_save_version_conflict"/.test(gate) || /doc_save_version_conflict/.test(gate),
    "the refusal has a stable machine code");
  check(/StatusCode::CONFLICT/.test(gate),
    "the refusal is a 409");
  ["current_version", "current_content", "current_title", "current_updated_at"].forEach((field) => {
    check(gate.indexOf('"' + field + '"') >= 0,
      "the 409 names " + field);
  });
  check(/DocsSaveError::VersionConflict\(conflict\) => \(\*conflict\)\.into_response\(\)/.test(payload),
    "the save path answers the 409 instead of a generic 500");

  /* 5. Client and server agree on the wire names. */
  check(guardSource.indexOf("current_version") >= 0 &&
    guardSource.indexOf("current_content") >= 0,
    "the shipped guard reads the same current_* fields the server sends");
  check(read("botui/ui/suite/docs/modules/02a_save_conflict.js").indexOf("expected_version") >= 0,
    "the shipped editor sends expected_version");
  check(docs.indexOf("expected_version") >= 0 && docs.indexOf("409") >= 0,
    "the Docs API page documents the precondition and the 409");

  /* 6. Behaviour: the shipped guard recovers from the server's refusal shape
     without a reload when current_content is present. */
  const guard = loadGuard();
  const refusal = {
    code: "doc_save_version_conflict",
    expected_version: 3,
    current_version: 5,
    current_content: "<p>remote paragraph</p>",
    current_title: "Quarterly report"
  };
  let reloaded = false;
  const recovered = await guard.recover(
    "doc-3710",
    { baseVersion: 3, baseContent: "<p>base paragraph</p>" },
    "<p>local paragraph</p>",
    refusal,
    () => {
      reloaded = true;
      return Promise.resolve(null);
    }
  );
  check(recovered.expectedVersion === 5,
    "recovery retries from the current_version the server named",
    String(recovered.expectedVersion));
  check(recovered.body.indexOf("remote paragraph") >= 0 &&
    recovered.body.indexOf("local paragraph") >= 0,
    "recovery keeps both revisions instead of overwriting the remote body");
  check(reloaded === false,
    "a refusal that carries current_content needs no extra reload");

  console.log("\n" + "=".repeat(64));
  console.log("DOCS AUTOSAVE CONDITIONAL WRITE CONTRACT (#3710)");
  console.log("=".repeat(64));
  console.log("PASS " + passed + " | FAIL " + failed);
  console.log("=".repeat(64));
  process.exitCode = failed > 0 ? 1 : 0;
}

main().catch((error) => {
  console.error("FAIL harness crashed — " + (error && error.stack ? error.stack : error));
  process.exitCode = 1;
});
