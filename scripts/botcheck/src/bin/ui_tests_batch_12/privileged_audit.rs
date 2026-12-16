use super::support::{between, read_root_file, repo_root, Checker};
use regex::Regex;

const CONTRACT: &str = "botserver/crates/botsettings/src/audit_contract.rs";
const CONTRACT_TESTS: &str = "botserver/crates/botsettings/src/audit_contract_tests.rs";
const REDACTION: &str = "botserver/crates/botsettings/src/audit_log_redaction.rs";
const AUDIT_LOG: &str = "botserver/crates/botsettings/src/audit_log.rs";
const COMPLIANCE: &str = "botserver/crates/botcompliance/src/handlers/handle_list_audit_logs.rs";
const COMPLIANCE_TESTS: &str = "botserver/crates/botcompliance/src/handlers/audit_logs_tests.rs";
const METADATA_TESTS: &str = "botserver/crates/botcompliance/src/handlers/audit_metadata_tests.rs";

pub fn run() -> Checker {
    let mut c = Checker::default();
    let root = repo_root();

    let contract = read_root_file(&root, CONTRACT);
    let redaction = read_root_file(&root, REDACTION);
    let audit_log = read_root_file(&root, AUDIT_LOG);
    let tests = read_root_file(&root, CONTRACT_TESTS);

    // The versioned envelope carries the decision and its outcome.
    c.check(
        contract.contains("pub const AUDIT_EVENT_VERSION: u16 = 1;"),
        "the event contract is versioned",
    );
    c.check(
        contract.contains("pub struct ChangeEvent<'a>"),
        "a privileged change has a typed event",
    );

    let event = between(
        &contract,
        "pub struct ChangeEvent<'a> {",
        "impl<'a> ChangeEvent<'a> {",
    );
    for field in [
        "action",
        "actor_class",
        "actor_id",
        "authorized_scope",
        "target_type",
        "target_id",
        "decision",
        "outcome",
        "policy_revision",
        "revision",
        "diff",
        "correlation_id",
        "note",
    ] {
        c.check(
            event.contains(field),
            &format!("ChangeEvent carries {field}"),
        );
    }

    let details = between(
        &contract,
        "pub fn to_details(&self) -> String {",
        "/// Reads the contract revision",
    );
    for field in [
        "\"v\": AUDIT_EVENT_VERSION",
        "\"action\": sanitise_label(self.action)",
        "\"actor_class\": self.actor_class.as_str()",
        "\"authorized_scope\"",
        "\"object\"",
        "\"decision\": self.decision.as_str()",
        "\"outcome\": self.outcome.as_str()",
        "\"policy_revision\"",
        "\"revision\"",
        "\"diff\"",
        "\"correlation_id\"",
        "\"note\"",
    ] {
        c.check(
            details.contains(field),
            &format!("stored envelope carries {field}"),
        );
    }
    c.check(
        details.contains("self.note.map(sanitise_note)"),
        "the free-form note is sanitised before storage",
    );
    c.check(
        details.contains("summary.changed.clone()"),
        "the diff carries field names, not values",
    );

    c.check(
        contract.contains("pub enum Outcome"),
        "the outcome is typed",
    );
    for outcome in ["Attempted", "Completed", "Refused", "Failed", "RolledBack"] {
        c.check(
            contract.contains(outcome),
            &format!("Outcome has {outcome}"),
        );
    }
    c.check(
        contract.contains("matches!(self, Self::Completed)"),
        "only a completed change counts as a success",
    );
    c.check(
        contract.contains("fn risk_level(self) -> &'static str {"),
        "refusal/failure and rollback keep distinct risk levels",
    );

    // Mandatory recording can refuse the change.
    c.check(
        contract.contains("pub struct AuditUnavailable;"),
        "unavailable audit storage is a typed error",
    );
    let record = between(
        &contract,
        "pub fn record_change_event(",
        "fn record_change_best_effort_through<F>",
    );
    c.check(
        record.contains("record_change_through(&event"),
        "the mandatory recorder goes through the injectable persistence seam",
    );
    let seam = between(
        &contract,
        "fn record_change_through<F>",
        "pub fn record_change_event(",
    );
    c.check(
        seam.contains(".map_err(|_| AuditUnavailable)"),
        "a storage failure is propagated as the typed error, not swallowed",
    );
    c.check(
        contract.contains("fn persist_prepared(")
            && contract.contains("crate::audit_log::persist_event("),
        "the production seam writes through the durable audit log",
    );
    let prepare = between(&contract, "fn prepare_change(", "fn persist_prepared(");
    c.check(
        prepare.contains("success: event.outcome.succeeded()"),
        "the legacy success column is derived from the typed outcome",
    );
    c.check(
        contract.contains("pub fn record_change_best_effort("),
        "a best-effort variant exists for non-mandatory callers",
    );
    c.check(
        contract.contains("fn record_change_best_effort_through<F>"),
        "the best-effort path is testable without a database",
    );
    c.check(
        contract.contains("audit: privileged change not persisted"),
        "best-effort failure is logged without field values",
    );

    // Protected content never becomes the audit payload.
    c.check(
        redaction.contains("pub const MAX_DETAILS_LEN: usize = 512;"),
        "the detail field is length-capped",
    );
    let redaction_lower = redaction.to_lowercase();
    for key in [
        "token",
        "secret",
        "password",
        "api_key",
        "signature",
        "authorization",
    ] {
        c.check(
            redaction_lower.contains(&format!("\"{key}\"")),
            &format!("credential-shaped key is redacted: {key}"),
        );
    }
    c.check(
        redaction.contains("fn redact_urls("),
        "a URL keeps only scheme and host",
    );
    c.check(
        redaction.contains("fn redact_credential_assignments("),
        "credential assignments are redacted",
    );
    c.check(
        redaction.contains("fn redact_opaque_tokens("),
        "unlabelled JWTs/API keys are redacted",
    );
    c.check(
        redaction.contains("pub fn redact_details("),
        "one shared redactor covers callers and legacy reads",
    );
    c.check(
        audit_log.contains("fn safe_details")
            && audit_log.contains("crate::audit_contract::event_version(details).is_some()"),
        "contract envelopes are kept, legacy prose is redacted on read",
    );
    c.check(
        audit_log.contains("outcome_success"),
        "the stored row distinguishes attempted from completed via success",
    );

    // Product controls cannot rewrite the trail.
    let update_re = Regex::new(r"\bUPDATE\b").ok();
    let delete_re = Regex::new(r"\bDELETE\b").ok();
    let has_rewrite = update_re.map(|re| re.is_match(&audit_log)).unwrap_or(true)
        || delete_re.map(|re| re.is_match(&audit_log)).unwrap_or(true);
    c.check(
        !has_rewrite,
        "the audit-log writer exposes no update or delete path",
    );
    let compliance = read_root_file(&root, COMPLIANCE);
    c.check(
        compliance.contains("fn may_create_audit_log(user: &AuthenticatedUser) -> bool"),
        "creating evidence has its own authorization predicate",
    );
    c.check(
        compliance.contains(
            "user.is_admin() || user.is_super_admin() || user.is_service() || user.is_bot()",
        ),
        "an ordinary user cannot append arbitrary evidence",
    );
    c.check(
        compliance.contains("fn audit_actor_id(user: &AuthenticatedUser) -> Uuid")
            && compliance.contains("Always derived from the authenticated principal"),
        "the actor is derived from the principal, never the body",
    );
    c.check(
        compliance.contains("fn audit_log_scope(")
            && compliance.contains("branch_id: Some(verified_branch)"),
        "reads are tenant-scoped by default",
    );
    c.check(
        compliance.contains("fn audit_log_limit(requested: Option<i64>) -> i64")
            && compliance.contains("MAX_AUDIT_LOG_LIMIT"),
        "retrieval is paged and capped",
    );
    c.check(
        compliance.contains("fn audit_metadata_value(value: &str) -> String")
            && compliance.contains("redact_secrets(value)"),
        "caller metadata passes the shared redactor",
    );
    c.check(
        compliance.contains("MAX_AUDIT_METADATA_VALUE"),
        "caller metadata is bounded",
    );

    // Focused unit tests that already ship.
    for test_name in [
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
    ] {
        c.check(
            tests.contains(test_name),
            &format!("focused unit test exists: {test_name}"),
        );
    }

    let compliance_tests = read_root_file(&root, COMPLIANCE_TESTS);
    c.check(
        compliance_tests.contains("may_create_audit_log(&regular)")
            && compliance_tests.contains("may_create_audit_log(&anonymous)"),
        "the ordinary/anonymous refusal is tested",
    );
    c.check(
        compliance_tests.contains("audit_log_scope("),
        "the tenant-scope decision is tested",
    );
    c.check(
        read_root_file(&root, METADATA_TESTS).contains("token=super-secret-value"),
        "metadata redaction is tested",
    );

    // Rollback, retry and unavailable storage: evidence is now automated.
    let mut missing: Vec<&str> = Vec::new();
    if !tests.contains("RolledBack") {
        missing.push("rollback/retry transition test");
    }
    if !tests.contains("AuditUnavailable") {
        missing.push("unavailable audit-storage test");
    }
    if !contract.contains("retry") {
        missing.push("retry correlation test");
    }
    c.check_extra(
        missing.is_empty(),
        "rollback, retry and unavailable-storage transitions are covered",
        &missing.join(", "),
    );
    c.check(
        !tests.contains("AppState") && !tests.contains("persist_event"),
        "the transition tests need no database or live audit store",
    );
    c
}
