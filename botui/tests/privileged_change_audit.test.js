"use strict";
// #3577 — a privileged change leaves a versioned, reconstructable trail
// without copying the protected value. Rust tests cannot run here (no cargo),
// so this pins the shipped contract and its focused unit tests, and records the
// acceptance items that still need a database-backed or fixture test.
//
// Run: node botui/tests/privileged_change_audit.test.js

const fs = require("fs");
const path = require("path");

const REPO = path.join(__dirname, "..", "..");
const CONTRACT = "botserver/crates/botsettings/src/audit_contract.rs";
const CONTRACT_TESTS = "botserver/crates/botsettings/src/audit_contract_tests.rs";
const REDACTION = "botserver/crates/botsettings/src/audit_log_redaction.rs";
const AUDIT_LOG = "botserver/crates/botsettings/src/audit_log.rs";
const COMPLIANCE = "botserver/crates/botcompliance/src/handlers/handle_list_audit_logs.rs";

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

const contract = read(CONTRACT);
const redaction = read(REDACTION);
const auditLog = read(AUDIT_LOG);
const tests = read(CONTRACT_TESTS);

// ── The versioned envelope carries the decision and its outcome ─────────────
check(contract.indexOf("pub const AUDIT_EVENT_VERSION: u16 = 1;") !== -1,
  "the event contract is versioned");
check(contract.indexOf("pub struct ChangeEvent<'a>") !== -1,
  "a privileged change has a typed event");

const event = between(contract, "pub struct ChangeEvent<'a> {", "impl<'a> ChangeEvent<'a> {");
for (const field of [
  "action", "actor_class", "actor_id", "authorized_scope", "target_type",
  "target_id", "decision", "outcome", "policy_revision", "revision", "diff",
  "correlation_id", "note",
]) {
  check(event.indexOf(field) !== -1, "ChangeEvent carries " + field);
}

const details = between(contract, "pub fn to_details(&self) -> String {",
  "/// Reads the contract revision");
for (const field of [
  '"v": AUDIT_EVENT_VERSION',
  '"action": sanitise_label(self.action)',
  '"actor_class": self.actor_class.as_str()',
  '"authorized_scope"',
  '"object"',
  '"decision": self.decision.as_str()',
  '"outcome": self.outcome.as_str()',
  '"policy_revision"',
  '"revision"',
  '"diff"',
  '"correlation_id"',
  '"note"',
]) {
  check(details.indexOf(field) !== -1, "stored envelope carries " + field);
}
check(details.indexOf("self.note.map(sanitise_note)") !== -1,
  "the free-form note is sanitised before storage");
check(details.indexOf("summary.changed.clone()") !== -1,
  "the diff carries field names, not values");

check(contract.indexOf("pub enum Outcome") !== -1, "the outcome is typed");
for (const outcome of ["Attempted", "Completed", "Refused", "Failed", "RolledBack"]) {
  check(contract.indexOf(outcome) !== -1, "Outcome has " + outcome);
}
check(contract.indexOf("matches!(self, Self::Completed)") !== -1,
  "only a completed change counts as a success");
check(contract.indexOf("fn risk_level(self) -> &'static str {") !== -1,
  "refusal/failure and rollback keep distinct risk levels");

// ── Mandatory recording can refuse the change ──────────────────────────────
check(contract.indexOf("pub struct AuditUnavailable;") !== -1,
  "unavailable audit storage is a typed error");
const record = between(contract, "pub fn record_change_event(",
  "fn record_change_best_effort_through<F>");
check(record.indexOf("record_change_through(&event") !== -1,
  "the mandatory recorder goes through the injectable persistence seam");
const seam = between(contract, "fn record_change_through<F>",
  "pub fn record_change_event(");
check(seam.indexOf(".map_err(|_| AuditUnavailable)") !== -1,
  "a storage failure is propagated as the typed error, not swallowed");
check(contract.indexOf("fn persist_prepared(") !== -1 &&
  contract.indexOf("crate::audit_log::persist_event(") !== -1,
  "the production seam writes through the durable audit log");
const prepare = between(contract, "fn prepare_change(", "fn persist_prepared(");
check(prepare.indexOf("success: event.outcome.succeeded()") !== -1,
  "the legacy success column is derived from the typed outcome");
check(contract.indexOf("pub fn record_change_best_effort(") !== -1,
  "a best-effort variant exists for non-mandatory callers");
check(contract.indexOf("fn record_change_best_effort_through<F>") !== -1,
  "the best-effort path is testable without a database");
check(contract.indexOf("audit: privileged change not persisted") !== -1,
  "best-effort failure is logged without field values");

// ── Protected content never becomes the audit payload ──────────────────────
check(redaction.indexOf("pub const MAX_DETAILS_LEN: usize = 512;") !== -1,
  "the detail field is length-capped");
for (const key of ["token", "secret", "password", "api_key", "signature", "authorization"]) {
  check(redaction.toLowerCase().indexOf('"' + key + '"') !== -1,
    "credential-shaped key is redacted: " + key);
}
check(redaction.indexOf("fn redact_urls(") !== -1,
  "a URL keeps only scheme and host");
check(redaction.indexOf("fn redact_credential_assignments(") !== -1,
  "credential assignments are redacted");
check(redaction.indexOf("fn redact_opaque_tokens(") !== -1,
  "unlabelled JWTs/API keys are redacted");
check(redaction.indexOf("pub fn redact_details(") !== -1,
  "one shared redactor covers callers and legacy reads");
check(auditLog.indexOf("fn safe_details") !== -1 &&
  auditLog.indexOf("crate::audit_contract::event_version(details).is_some()") !== -1,
  "contract envelopes are kept, legacy prose is redacted on read");
check(auditLog.indexOf("outcome_success") !== -1,
  "the stored row distinguishes attempted from completed via success");

// ── Product controls cannot rewrite the trail ─────────────────────────────
check(/\bUPDATE\b/.test(auditLog) === false && /\bDELETE\b/.test(auditLog) === false,
  "the audit-log writer exposes no update or delete path");
const compliance = read(COMPLIANCE);
check(compliance.indexOf("fn may_create_audit_log(user: &AuthenticatedUser) -> bool") !== -1,
  "creating evidence has its own authorization predicate");
check(compliance.indexOf("user.is_admin() || user.is_super_admin() || user.is_service() || user.is_bot()") !== -1,
  "an ordinary user cannot append arbitrary evidence");
check(compliance.indexOf("fn audit_actor_id(user: &AuthenticatedUser) -> Uuid") !== -1 &&
  compliance.indexOf("Always derived from the authenticated principal") !== -1,
  "the actor is derived from the principal, never the body");
check(compliance.indexOf("fn audit_log_scope(") !== -1 &&
  compliance.indexOf("branch_id: Some(verified_branch)") !== -1,
  "reads are tenant-scoped by default");
check(compliance.indexOf("fn audit_log_limit(requested: Option<i64>) -> i64") !== -1 &&
  compliance.indexOf("MAX_AUDIT_LOG_LIMIT") !== -1,
  "retrieval is paged and capped");
check(compliance.indexOf("fn audit_metadata_value(value: &str) -> String") !== -1 &&
  compliance.indexOf("redact_secrets(value)") !== -1,
  "caller metadata passes the shared redactor");
check(compliance.indexOf("MAX_AUDIT_METADATA_VALUE") !== -1,
  "caller metadata is bounded");

// ── Focused unit tests that already ship ───────────────────────────────────
for (const test of [
  "fn the_envelope_records_actor_action_target_decision_revision_and_diff()",
  "fn an_attempted_change_is_distinguishable_from_a_completed_one()",
  "fn a_note_cannot_smuggle_a_secret_into_the_trail()",
  "fn the_diff_records_field_names_and_never_the_field_value()",
  "fn a_credential_shaped_field_name_is_redacted_before_it_is_stored()",
  "fn the_diff_is_bounded_and_empty_summaries_are_omitted()",
  "fn a_legacy_prose_note_has_no_contract_version()",
  "fn a_missing_principal_is_recorded_as_anonymous()",
  "fn the_actor_class_follows_the_authenticated_role()",
  "fn a_rollback_is_traceable_and_never_counts_as_success()",
  "fn a_retry_shares_the_correlation_id_and_each_attempt_stays_distinct()",
  "fn a_mandatory_recording_failure_fails_closed()",
  "fn a_best_effort_recording_failure_does_not_block_the_change()",
  "fn a_persisted_best_effort_change_is_reported_as_recorded()",
]) {
  check(tests.indexOf(test) !== -1, "focused unit test exists: " + test);
}

const complianceTests = read(
  "botserver/crates/botcompliance/src/handlers/audit_logs_tests.rs",
);
check(complianceTests.indexOf("may_create_audit_log(&regular)") !== -1 &&
  complianceTests.indexOf("may_create_audit_log(&anonymous)") !== -1,
  "the ordinary/anonymous refusal is tested");
check(complianceTests.indexOf("audit_log_scope(") !== -1,
  "the tenant-scope decision is tested");
check(read("botserver/crates/botcompliance/src/handlers/audit_metadata_tests.rs")
  .indexOf("token=super-secret-value") !== -1,
  "metadata redaction is tested");

// ── Rollback, retry and unavailable storage: evidence is now automated ─────
const missing = [];
if (tests.indexOf("RolledBack") === -1) missing.push("rollback/retry transition test");
if (tests.indexOf("AuditUnavailable") === -1) missing.push("unavailable audit-storage test");
if (contract.indexOf("retry") === -1) missing.push("retry correlation test");
check(missing.length === 0,
  "rollback, retry and unavailable-storage transitions are covered",
  missing.join(", "));
check(tests.indexOf("AppState") === -1 && tests.indexOf("persist_event") === -1,
  "the transition tests need no database or live audit store");
console.log("privileged_change_audit gaps: " +
  (missing.length ? missing.join(", ") : "none"));

console.log(
  "privileged_change_audit: " + (failed === 0 ? "ALL PASS" : failed + " FAILED"),
);
process.exit(failed === 0 ? 0 : 1);
