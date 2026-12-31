#!/usr/bin/env node
"use strict";
/*
 * #3716 — remaining cross-replica write-safety contracts:
 *   1. Docs saves take a PostgreSQL transaction-scoped advisory lock keyed by
 *      the document path before reading the sidecar version and release it only
 *      after both body/sidecar writes (and package refresh).
 *   2. Slides deck JSON saves use the versioned storage read and a conditional
 *      `put_object_if_match`; a conflict is refused as `409 stale_revision`.
 *   3. The new Rust regression tests are wired into their modules.
 *
 * Pure source inspection: no server, browser, network, cargo or database.
 *
 * Run: node scripts/tests/issue_3716_cross_replica_write_safety_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../..");

function read(relative) {
  const file = path.join(ROOT, relative);
  assert(fs.existsSync(file), `missing file: ${relative}`);
  return fs.readFileSync(file, "utf8");
}

function between(source, startMarker, endMarker) {
  const start = source.indexOf(startMarker);
  assert(start !== -1, `missing marker: ${startMarker}`);
  const end = source.indexOf(endMarker, start + startMarker.length);
  return source.slice(start, end === -1 ? source.length : end);
}

/* 1. Docs durable revision lock. */
const saveLock = read("botserver/crates/botdocs/src/storage_save_lock.rs");
for (const marker of [
  'const SAVE_LOCK_PREFIX: &str = "botdocs-save";',
  "pg_advisory_xact_lock(hashtextextended($1, 0))",
  "SET LOCAL lock_timeout = '10s'",
  'diesel::sql_query("BEGIN")',
  'diesel::sql_query("COMMIT")',
  'diesel::sql_query("ROLLBACK")',
  "impl Drop for DurableSaveLock",
]) {
  assert(saveLock.includes(marker), `Docs save lock missing: ${marker}`);
}
assert(
  !saveLock.includes(".unwrap(") && !saveLock.includes(".expect("),
  "production Docs save lock must not panic",
);

const docsSave = read("botserver/crates/botdocs/src/storage_drive.rs");
assert(
  docsSave.includes('#[path = "storage_save_lock.rs"]\nmod save_lock;'),
  "Docs save lock module must be wired into storage_drive",
);
const critical = between(
  docsSave,
  "async fn save_document_with_extras(",
  "pub async fn set_document_classification(",
);
const lockAt = critical.indexOf("DurableSaveLock::acquire(state, &doc_path)");
const versionAt = critical.indexOf("let previous_version = stored_revision");
const bodyWriteAt = critical.indexOf(".put_object(\n            &state.bucket_name,\n            &doc_path");
const metaWriteAt = critical.indexOf(".put_object(\n            &state.bucket_name,\n            &meta_path");
const commitAt = critical.indexOf("durable_guard.commit();");
assert(lockAt !== -1, "Docs save must acquire the durable lock");
assert(versionAt !== -1, "Docs save must read the stored revision");
assert(bodyWriteAt !== -1 && metaWriteAt !== -1, "Docs save must write body and sidecar");
assert(commitAt !== -1, "Docs save must commit the durable lock");
assert(lockAt < versionAt, "durable lock must be taken before the revision check");
assert(versionAt < bodyWriteAt && bodyWriteAt < metaWriteAt, "body then sidecar under lock");
assert(metaWriteAt < commitAt, "durable lock is released after both writes");
assert(
  critical.includes("let durable_guard = match save_lock::DurableSaveLock::acquire"),
  "Docs save must hold the guard variable across the critical section",
);

/* 2. Slides deck JSON conditional write. */
const slidesStorage = read("botserver/crates/botslides/src/storage_source.rs");
const conditionalSave = between(
  slidesStorage,
  "pub async fn save_presentation_to_drive_conditional",
  "\n/// Checked package read",
);
assert(
  conditionalSave.includes(".put_object_if_match("),
  "Slides conditional deck save must call put_object_if_match",
);
assert(
  conditionalSave.includes("ConditionalWriteError::Conflict"),
  "Slides conditional deck save must surface a conflict",
);
assert(
  conditionalSave.includes("expected: Option<&SourceVersion>"),
  "Slides conditional deck save must carry the loaded validator",
);
const versionedLoad = between(
  slidesStorage,
  "pub async fn load_presentation_for_save",
  "\n/// #3716 — replace the deck JSON",
);
assert(
  versionedLoad.includes('get_object_versioned("gbo", &path)'),
  "Slides save load must read the storage validator",
);
assert(
  versionedLoad.includes("SourceVersion {") && versionedLoad.includes("etag: Some(stored.etag)"),
  "Slides save load must retain the ETag validator",
);
assert(
  versionedLoad.includes("load_unversioned_for_save"),
  "Slides must keep a compatibility path for adapters without versioned reads",
);

const slidesSave = read("botserver/crates/botslides/src/handlers/presentations/save.rs");
assert(
  slidesSave.includes("load_presentation_for_save(drive, owner_id, presentation_id)"),
  "Slides save route must load with the storage validator",
);
assert(
  slidesSave.includes("save_revision::persist_deck("),
  "Slides save route must persist through the conditional helper",
);
assert(
  slidesSave.includes("conditional_write,"),
  "Slides save route must pass whether conditional writes are supported",
);
const slidesRevision = read(
  "botserver/crates/botslides/src/handlers/presentations/save_revision.rs",
);
assert(
  slidesRevision.includes("save_presentation_to_drive_conditional("),
  "Slides save helper must use the conditional deck write",
);
assert(
  slidesRevision.includes("DeckSaveError::Conflict") &&
    slidesRevision.includes("stale_revision_rejection("),
  "Slides save conflict must map to stale_revision 409",
);
assert(
  !slidesRevision.includes(".unwrap(") && !slidesRevision.includes(".expect("),
  "Slides save helper must not panic",
);
assert(
  slidesSave.includes('#[path = "save_revision.rs"]\nmod save_revision;'),
  "Slides save helper module must be wired",
);

/* 3. Regression tests exist and are wired. */
const docsLockTests = read("botserver/crates/botdocs/src/storage_save_lock.rs");
assert(
  docsLockTests.includes("fn lock_keys_are_prefixed_and_document_scoped()"),
  "Docs lock Rust test missing",
);
const slidesTests = read(
  "botserver/crates/botslides/src/handlers/presentations/save_revision_cas_tests.rs",
);
for (const testName of [
  "async fn a_conditional_deck_write_refuses_a_version_that_moved()",
  "async fn a_second_replica_deck_save_is_refused_with_stale_revision()",
  "async fn a_new_deck_save_uses_a_create_only_precondition()",
]) {
  assert(slidesTests.includes(testName), `Slides CAS Rust test missing: ${testName}`);
}
assert(
  slidesSave.includes('#[path = "save_revision_cas_tests.rs"]\nmod revision_cas_tests;'),
  "Slides CAS test module must be wired",
);

console.log("#3716 cross-replica write-safety contracts: PASS");
