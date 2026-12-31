#!/usr/bin/env node
"use strict";
/*
 * #3716 — offline static contracts for the durable-revision hardening:
 *   1. sync_ops reads revision, log bounds and replay page in one
 *      REPEATABLE READ transaction;
 *   2. Docs socket teardown aborts and awaits both sibling tasks;
 *   3. collab_versions rows persist the durable revision.
 *
 * Pure source/SQL inspection: no server, browser, network, cargo or database.
 *
 * Run: node scripts/tests/issue_3716_offline_hardening_offline.js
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

/* 1. sync_ops single snapshot. */
const sync = read("botserver/src/main_module/routes/collab_ops/sync.rs");
const snapshotReader = between(sync, "fn read_sync_snapshot(", "\n/// `GET /api/collab/ops?");
assert(
  snapshotReader.includes("conn.transaction::<SyncSnapshot, diesel::result::Error, _>(|tx|"),
  "read_sync_snapshot must run in a transaction",
);
assert(
  snapshotReader.includes("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ"),
  "sync snapshot must use REPEATABLE READ",
);
for (const call of [
  "read_current_version(tx,",
  "read_max_lamport(tx,",
  "read_oldest_lamport(tx,",
  "cursor_is_shared(tx,",
  "load_ops(tx,",
]) {
  assert(snapshotReader.includes(call), `read_sync_snapshot must call ${call}`);
}
const syncHandler = between(sync, "pub async fn sync_ops(", "\n#[cfg(test)]");
assert(syncHandler.includes("read_sync_snapshot("), "sync_ops must use the single snapshot reader");
for (const bypass of [
  "read_current_version(&mut conn",
  "read_max_lamport(&mut conn",
  "read_oldest_lamport(&mut conn",
  "cursor_is_shared(&mut conn",
  "load_ops(&mut conn",
]) {
  assert(!syncHandler.includes(bypass), `sync_ops still reads outside the transaction: ${bypass}`);
}
assert(
  !snapshotReader.includes("lock_resource("),
  "sync read path must stay a read-only snapshot, not take the writer lock",
);

/* 2. Docs socket teardown parity with Sheet/Slides. */
const docs = read("botserver/crates/botdocs/src/collaboration/handle_docs_connection.rs");
assert(docs.includes("let mut receive_task = tokio::spawn"), "Docs receive task must be mutable");
assert(docs.includes("let mut send_task = tokio::spawn"), "Docs send task must be mutable");
assert(docs.includes("_ = &mut receive_task => {}"), "Docs select must borrow receive task");
assert(docs.includes("_ = &mut send_task => {}"), "Docs select must borrow send task");
const teardown = between(docs, "tokio::select! {", "let released = {");
for (const marker of [
  "receive_task.abort();",
  "send_task.abort();",
  "let _ = receive_task.await;",
  "let _ = send_task.await;",
]) {
  assert(teardown.includes(marker), `Docs teardown missing: ${marker}`);
}
assert(
  teardown.indexOf("receive_task.await;") < teardown.indexOf("let _ = send_task.await;"),
  "Docs teardown awaits both tasks",
);

/* 3. Snapshot durable revision in schema and API mapping. */
const migrationUp = read(
  "botserver/migrations/7.0.9-collab-version-revision/up.sql",
);
const migrationDown = read(
  "botserver/migrations/7.0.9-collab-version-revision/down.sql",
);
assert(
  migrationUp.includes("ADD COLUMN IF NOT EXISTS revision BIGINT"),
  "revision column must be added idempotently",
);
assert(
  migrationUp.includes("idx_collab_versions_revision"),
  "snapshot revision lookup index missing",
);
assert(
  migrationDown.includes("DROP COLUMN IF EXISTS revision"),
  "rollback must drop the revision column",
);

const snapshot = read("botserver/src/main_module/routes/collab_routes/snapshot.rs");
const snapshotInsert = between(snapshot, "INSERT INTO collab_versions", "RETURNING id::text");
assert(snapshotInsert.includes("name, revision"), "snapshot insert must include revision");
assert(snapshotInsert.includes("$8"), "snapshot insert must bind the revision value");
assert(snapshot.includes(".bind::<BigInt, _>(version)"), "snapshot must bind current version");
assert(snapshot.includes('"revision": version'), "snapshot response must expose revision");

const versions = read("botserver/src/main_module/routes/collab_routes/versions.rs");
assert(
  versions.includes("octet_length(content)::bigint AS size, revision, created_at"),
  "version list query must select revision",
);
assert(
  versions.includes("content_hash, name, revision, created_at"),
  "version detail query must select revision",
);
const restore = between(versions, "pub async fn restore_version(", "pub async fn name_version(");
assert(restore.includes("read_current_version"), "restore must record the current durable revision");
assert(restore.includes("name, revision"), "restore insert must store revision");
assert(restore.includes(".bind::<BigInt, _>(revision)"), "restore must bind revision");
assert(restore.includes("revision: Some(revision)"), "restore response must expose revision");

assert(
  (versions.match(/pub revision: Option<i64>/g) || []).length === 2,
  "version list/detail DTOs must expose nullable revision",
);
assert(
  (versions.match(/pub\(crate\) revision: Option<i64>/g) || []).length === 2,
  "version list/detail rows must map revision",
);

console.log("#3716 offline hardening contracts: PASS");
