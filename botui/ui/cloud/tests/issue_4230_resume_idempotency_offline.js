#!/usr/bin/env node
"use strict";
/* #4230 — duplicate provisioning and cleanup replay guards for signup resume.
 * Offline source contract; no database or Rust compiler required.
 * Run: node botui/ui/cloud/tests/issue_4230_resume_idempotency_offline.js */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const slice = (source, startMarker, endMarker) => {
  const start = source.indexOf(startMarker);
  assert.ok(start >= 0, "missing marker " + startMarker);
  const end = endMarker ? source.indexOf(endMarker, start) : source.length;
  assert.ok(end > start, "missing end marker " + endMarker);
  return source.slice(start, end);
};

// Duplicate provisioning: stage rows are insert-once, allocation returns the
// existing owner ids, and each replayable stage checks Done/Skipped first.
const allocation = read("botserver/crates/botcloud/src/resume/allocation.rs");
const insertStage = slice(allocation, "pub(crate) fn insert_stage(", "fn create_free_invoice_inner(");
assert.ok(insertStage.includes("ON CONFLICT (attempt_id, stage) DO NOTHING"));
const ensureStages = slice(allocation, "fn ensure_stages_for_attempt(", "fn allocate_inner(");
assert.ok(ensureStages.includes("insert_stage(conn, attempt.id, STAGE_DIRECTORY, StageStatus::Pending, now)?;"));
assert.ok(ensureStages.includes("insert_stage(conn, attempt.id, STAGE_WORKSPACE, StageStatus::Done, now)?;"));
assert.ok(ensureStages.includes("StageStatus::Skipped"));
assert.ok(ensureStages.includes("StageStatus::Pending"));
assert.ok(!ensureStages.includes("DELETE FROM signup_attempt_stages"));
const allocateInner = slice(allocation, "fn allocate_inner(", "/// Ensure the verified signup owner");
assert.ok(allocateInner.includes("load_attempt_by_id_for_update(conn, attempt_id)?"));
assert.ok(allocateInner.includes(
  "if attempt.org_id.is_some() && attempt.branch_id.is_some() && attempt.bot_id.is_some()")
);
assert.ok(allocateInner.includes("ensure_stages_for_attempt(conn, &attempt, now)?;"));
const ensureAllocation = slice(allocation, "pub(crate) fn ensure_allocation(", "struct PlanCountsRow");
assert.ok(ensureAllocation.includes(
  "if attempt.org_id.is_some() && attempt.branch_id.is_some() && attempt.bot_id.is_some()")
);
assert.ok(ensureAllocation.includes('diesel::sql_query("BEGIN")'));
assert.ok(ensureAllocation.includes('diesel::sql_query("COMMIT")'));
assert.ok(ensureAllocation.includes('diesel::sql_query("ROLLBACK")'));
assert.ok(ensureAllocation.includes("allocate_inner(conn, attempt.id, now)"));

const provision = read("botserver/crates/botcloud/src/resume/provision.rs");
const ensureRoute = slice(provision, "fn ensure_route(", "/// Advances the post-verification");
assert.ok(ensureRoute.includes("ON CONFLICT (domain) DO NOTHING"));
assert.ok(ensureRoute.includes("SELECT bot_id FROM bot_domains WHERE domain = $1 LIMIT 1"));
assert.ok(ensureRoute.includes("Some(row) if row.bot_id == bot_id => Ok(())"));
assert.ok(ensureRoute.includes('Err("route_conflict")'));
assert.ok(provision.includes("Some(StageStatus::Done | StageStatus::Skipped)"));
assert.ok(provision.includes("start_stage(conn, attempt.id, STAGE_BOT_FILES, now)?;"));
assert.ok(provision.includes("start_stage(conn, attempt.id, STAGE_ROUTE, now)?;"));
assert.ok(provision.includes("finish_stage(conn, attempt.id, STAGE_BOT_FILES, StageStatus::Done, None, now)?;"));
assert.ok(provision.includes("finish_stage(conn, attempt.id, STAGE_ROUTE, StageStatus::Done, None, now)?;"));

const bucket = read("botserver/crates/botcloud/src/integration/bucket_provision.rs");
assert.ok(bucket.includes("Idempotently ensures"));
assert.ok(bucket.includes('"--ignore-existing"'));
assert.ok(bucket.includes("Missing templates are not replaced with a generic bot"));

// Duplicate cleanup: only unverified expired/cancelled/failed attempts are
// eligible, cleanup locks the attempt row, and replaying cannot write a second
// audit row or delete again after owners are cleared.
const cleanup = read("botserver/crates/botcloud/src/resume/cleanup.rs");
const eligible = slice(cleanup, "fn cleanup_is_eligible(", "fn has_provisional_resources(");
assert.ok(eligible.includes("attempt.parsed_verification() == VerificationState::Verified"));
assert.ok(eligible.includes("SignupStatus::Expired | SignupStatus::Cancelled | SignupStatus::Failed"));
const cleanupInner = slice(cleanup, "fn cleanup_inner(", "/// Runs cleanup inside the caller's transaction");
assert.ok(cleanupInner.includes("load_attempt_by_id_for_update(conn, attempt_id)?"));
assert.ok(cleanupInner.includes("if !cleanup_is_eligible(&attempt, now)"));
assert.ok(cleanupInner.includes("if !has_provisional_resources(&attempt)"));
assert.ok(cleanupInner.includes("cleanup_state = 'cleaned'"));
assert.ok(cleanupInner.includes("delete_provisional_rows(conn, &attempt, reason, now)?;"));
const sweep = slice(cleanup, "pub fn sweep_provisional_cleanup(", null);
assert.ok(sweep.includes("cleanup_state IN ('none', 'failed')"));
assert.ok(sweep.includes("cleanup_attempted_at <= $1 - interval '5 minutes'"));
assert.ok(sweep.includes("verification_state <> 'verified'"));
const dirCandidates = slice(cleanup, "fn directory_cleanup_candidates(", "pub async fn cleanup_directory_identity_for_attempt(");
assert.ok(dirCandidates.includes("verification_state <> 'verified'"));
assert.ok(dirCandidates.includes("directory_identity_owned = true"));
assert.ok(dirCandidates.includes("cleanup_attempted_at <= $1 - interval '5 minutes'"));
const markCleaned = slice(cleanup, "fn mark_directory_identity_cleaned(", "fn record_directory_cleanup_failure(");
assert.ok(markCleaned.includes("directory_identity_owned = true"));
assert.ok(markCleaned.includes("if affected == 0 {"));
assert.ok(markCleaned.indexOf("if affected == 0 {") < markCleaned.indexOf("insert_audit("));
const standalone = slice(cleanup, "pub(crate) fn cleanup_provisional_resources_standalone(", "pub(crate) fn expire_attempt_cleanup_aware(");
assert.ok(standalone.includes('diesel::sql_query("ROLLBACK")'));
assert.ok(standalone.includes("record_cleanup_failure(conn, attempt_id, &error, now)"));

const cleanupSql = read("botserver/crates/botcloud/src/resume/cleanup_sql.rs");
const auditDeleted = slice(cleanupSql, "fn audit_deleted(", "/// Deletes every durable row");
assert.ok(auditDeleted.includes("if affected == 0 {"));
assert.ok(auditDeleted.includes("return Ok(());"));
assert.ok(cleanupSql.includes("cleanup_state = 'cleaned'"));
assert.ok(cleanupSql.includes("tenant_id = NULL, org_id = NULL"));
assert.ok(cleanupSql.includes("signup_provisional_cleanup_audit"));
const directory = read("botserver/crates/botcloud/src/resume/directory.rs");
assert.ok(directory.includes("StatusCode::NOT_FOUND"));
assert.ok(directory.includes("including when no directory is configured or the"));

// Client duplicate clicks cannot start parallel status/retry requests.
const progress = read("botui/ui/login/js/signup-progress.js");
assert.ok(progress.includes("if (request || leaving || (automatic && (document.hidden || polls >= 60))) return;"));
assert.ok(progress.includes("if (!current || button.hidden || request) return;"));
assert.ok(progress.includes("if (current || request) return false;"));
assert.ok(progress.includes("if (request !== controller) return;"));

console.log("issue_4230_resume_idempotency_offline: PASS");
