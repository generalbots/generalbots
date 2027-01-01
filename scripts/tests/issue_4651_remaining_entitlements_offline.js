#!/usr/bin/env node
"use strict";
/* #4651 — remaining entitlement creation paths and accounting.
 * Offline source contract; no database or Rust compiler required. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

// Legacy kb_documents rows are counted alongside Drive knowledge-base files,
// and org stats use the same counters as admission.
const store = read("botserver/crates/botbilling/src/entitlements/store.rs");
assert.ok(store.includes("FROM kb_documents kd"));
assert.ok(store.includes("LOWER(TRIM(COALESCE(df.file_type, ''))) IN ('kb', 'gbkb')"));
const stats = read("botserver/src/main_module/routes/org_handlers/handle_get_organization.rs");
for (const resource of ["Users", "Bots", "Workspaces", "KbDocuments"]) {
  assert.ok(stats.includes("EntitlementResource::" + resource), "stats counts " + resource);
}
assert.ok(stats.includes("count_org_resource(&mut conn, org_id, EntitlementResource::KbDocuments)"));

// Vibe bootstrap bot inserts hold the entitlement lock through the insert.
const vibe = read("botserver/crates/botvibe/src/bootstrap/insert_find.rs");
const vibeFnStart = vibe.indexOf("pub(super) fn insert_bot_row");
const vibeFnEnd = vibe.indexOf("/// Look up the branch's bot", vibeFnStart);
const vibeFn = vibe.slice(vibeFnStart, vibeFnEnd);
assert.ok(vibeFn.includes("with_org_entitlement("));
assert.ok(vibeFn.includes(".execute(tx)?"));
assert.ok(!vibeFn.includes("assert_org_entitlement_tx("));
assert.ok(!vibeFn.includes(".execute(conn)"));

// Legacy document ingestion checks KB entitlement inside a lock and surfaces
// a rejected insert instead of silently skipping the row.
const artifacts = read("botserver/src/main_module/migration/documents/artifacts.rs");
const recordStart = artifacts.indexOf("fn record_kb_document");
const record = artifacts.slice(recordStart);
assert.ok(record.includes("lock_org_entitlement_tx(tx, scope.org_id, EntitlementResource::KbDocuments)"));
assert.ok(record.includes("if !present"));
assert.ok(record.includes("assert_org_entitlement_tx("));
assert.ok(record.includes("SELECT EXISTS(SELECT 1 FROM kb_documents WHERE id = $1) AS present"));
assert.ok(artifacts.includes("pub(super) async fn index_kb("));
assert.ok(artifacts.includes(") -> Result<(), String> {"));
const apply = read("botserver/src/main_module/migration/documents/apply.rs");
assert.ok(apply.includes("artifacts::index_kb(state, scope, import_id, item, &version.to_string()).await?;"));

// Verified signup creates the owner's organization membership once so plan
// user seats and owner-only creation paths count the signup account.
const allocation = read("botserver/crates/botcloud/src/resume/allocation.rs");
assert.ok(allocation.includes("pub(crate) fn ensure_owner_membership("));
assert.ok(allocation.includes("canonical_identity::canonical_user_id(directory_user_id)"));
assert.ok(allocation.includes("INSERT INTO user_organizations (user_id, org_id, role, is_default, joined_at)"));
assert.ok(allocation.includes("WHERE EXISTS (SELECT 1 FROM users WHERE id = $1)"));
assert.ok(allocation.includes("SELECT 1 FROM user_organizations WHERE user_id = $1 AND org_id = $2"));
const provision = read("botserver/crates/botcloud/src/resume/provision.rs");
const allocateCall = provision.indexOf("ensure_allocation(conn, attempt, now)?;");
const membershipCall = provision.indexOf("super::allocation::ensure_owner_membership(conn, attempt)?;");
assert.ok(allocateCall >= 0 && membershipCall > allocateCall);

console.log("issue_4651_remaining_entitlements_offline: PASS");
