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

// Owner membership admission runs in one Users entitlement transaction with
// the advisory lock held through the insert, and is replay-idempotent.
const ownerFnStart = allocation.indexOf("pub(crate) fn ensure_owner_membership_for(");
const ownerFnEnd = allocation.indexOf("/// Idempotently allocates", ownerFnStart);
assert.ok(ownerFnStart >= 0 && ownerFnEnd > ownerFnStart, "owner transaction function present");
const ownerFn = allocation.slice(ownerFnStart, ownerFnEnd);
for (const token of [
  "conn.transaction::<(),",
  "EntitlementError, _>",
  "lock_org_entitlement_tx(tx, org_id, EntitlementResource::Users)?;",
  "if state.member || !state.user_present",
  "assert_org_entitlement_tx(tx, org_id, branch_id, EntitlementResource::Users)?;",
  ".execute(tx)?;",
]) {
  assert.ok(ownerFn.includes(token), "owner transaction contains " + token);
}
assert.ok(!ownerFn.includes(".execute(conn)"), "owner insert no longer uses autocommit conn");
const ownerTests = read("botserver/crates/botcloud/src/resume/owner_membership_tests.rs");
assert.ok(ownerTests.includes("concurrent_last_user_seat_allows_only_one_owner_membership"));
assert.ok(ownerTests.includes("Barrier::new(2)"));
assert.ok(ownerTests.includes("replaying the winning owner membership stays idempotent"));

// KB ingestion checks existence and entitlement under the same lock before
// upserting the legacy row.
const kbLock = record.indexOf("lock_org_entitlement_tx(tx, scope.org_id, EntitlementResource::KbDocuments)");
const kbExists = record.indexOf("SELECT EXISTS(SELECT 1 FROM kb_documents WHERE id = $1) AS present");
const kbAssert = record.indexOf("assert_org_entitlement_tx(");
assert.ok(kbLock >= 0 && kbExists > kbLock && kbAssert > kbExists,
  "KB fix locks, checks existing row, then checks entitlement");

// Reconciliation persists overages and exposes an operator-readable report.
const reconcile = read("botserver/crates/botbilling/src/entitlements/reconcile.rs");
for (const token of [
  "#[derive(Debug, Clone, PartialEq, Eq, Serialize)]\npub struct EntitlementOverage",
  "pub fn format_overage_report(",
  "pub fn operator_report(&self) -> String",
  "pub fn overage_report_json(&self) -> serde_json::Value",
  "pub fn list_entitlement_overages_with_pool(",
  'tracing::warn!(target: "entitlements", "{}", report.operator_report());',
  "organization_entitlement_overages",
]) {
  assert.ok(reconcile.includes(token), "reconcile contains " + token);
}
const policy = read("botserver/crates/botbilling/src/entitlements/policy.rs");
assert.ok(/#\[derive\([^\]]*Serialize[^\]]*\)\]\s*#\[serde\(rename_all = "snake_case"\)\]\s*pub enum EntitlementResource/
  .test(policy), "resource serializes with stable snake_case keys");
const billing = read("botserver/crates/botbilling/src/entitlements/tests.rs");
assert.ok(billing.includes("fn overage_report_renders_operator_lines_and_serializes_json"));
const docs = read("botbook/src/07-user-interface/apps/billing.md");
assert.ok(docs.includes("## Plan entitlement overages"));
assert.ok(docs.includes("list_entitlement_overages_with_pool"));
assert.ok(docs.includes("entitlement_reconciliation"));

console.log("issue_4651_remaining_entitlements_offline: PASS");
