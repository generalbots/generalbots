//! Offline Rust botcheck regression for #4401.
//!
//! Manual XRM lead conversion must be a single locked transaction: retries and
//! overlapping submissions return the one linked opportunity, interrupted
//! saves roll back cleanly, and ambiguous/ineligible sources return a typed
//! conflict without deleting or guessing. Source-only checks: no server,
//! browser, Node or Python.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn position(source: &str, needle: &str, label: &str) -> usize {
    source
        .find(needle)
        .unwrap_or_else(|| panic!("{label}: missing `{needle}`"))
}

#[test]
fn conversion_route_uses_one_scoped_locked_transaction() {
    let routes = read("botserver/crates/botxrm/src/routes.rs");
    contains(
        &routes,
        ".route(\"/api/xrm/leads/:id/convert\", post(handlers::lifecycle::convert_lead_to_opportunity))",
        "existing authenticated convert route",
    );

    let lifecycle = read("botserver/crates/botxrm/src/handlers/lifecycle.rs");
    let convert = lifecycle
        .split("pub async fn convert_lead_to_opportunity")
        .nth(1)
        .and_then(|rest| rest.split("pub async fn update_lead").next())
        .unwrap_or("");
    assert!(!convert.is_empty(), "conversion handler missing");

    contains(convert, ".transaction::<", "single transaction");
    contains(convert, "xrm_deals::id.eq(id)", "source id scope");
    contains(convert, "xrm_deals::branch_id.eq(branch_id)", "branch scope");
    contains(convert, ".for_update()", "source row lock");
    contains(
        convert,
        "crate::authz::ensure_can_modify(tx, &headers, lead.owner_id)",
        "owner/admin permission check from source",
    );
    contains(
        convert,
        "xrm_deals::lead_id.eq(id)",
        "prior conversion lookup by source link",
    );
    contains(
        convert,
        "xrm_deals::id.ne(id)",
        "self row is not a linked opportunity",
    );
    contains(convert, "ConvertLeadError::Conflict", "typed conflict");
    let convert_error = lifecycle
        .split("impl ConvertLeadError {")
        .nth(1)
        .and_then(|rest| rest.split("\n/// `POST /api/xrm/leads/:id/convert`").next())
        .unwrap_or("");
    contains(
        convert_error,
        "Self::Conflict(message) => (StatusCode::CONFLICT, message)",
        "conflict status mapping",
    );
    contains(convert, "is_lead_stage(lead.stage.as_deref())", "source eligibility");
    contains(convert, "lead.lead_id.is_some()", "converted row cannot convert again");

    let lock_at = position(convert, ".for_update()", "lock position");
    let linked_at = position(convert, "xrm_deals::lead_id.eq(id)", "link lookup position");
    let insert_at = position(
        convert,
        "diesel::insert_into(xrm_deals::table)",
        "opportunity insert position",
    );
    let transition_at = position(convert, "apply_stage_transition(", "stage transition position");
    let transaction_end = position(
        convert,
        ".map_err(ConvertLeadError::into_http)?;",
        "transaction commit position",
    );
    let audit_at = position(convert, "audit::record(", "audit position");
    assert!(lock_at < linked_at, "lock source before looking up prior links");
    assert!(
        linked_at < insert_at,
        "recheck state and prior conversion before inserting"
    );
    assert!(
        insert_at < transition_at,
        "insert linked opportunity before closing the lead"
    );
    assert!(
        transition_at < transaction_end,
        "lead close must stay inside the transaction"
    );
    assert!(
        transaction_end < audit_at,
        "successful conversion audit is emitted only after commit"
    );
}

#[test]
fn conversion_is_idempotent_conflict_safe_and_preserves_context() {
    let lifecycle = read("botserver/crates/botxrm/src/handlers/lifecycle.rs");
    let convert = lifecycle
        .split("pub async fn convert_lead_to_opportunity")
        .nth(1)
        .and_then(|rest| rest.split("pub async fn update_lead").next())
        .unwrap_or("");

    // Completed conversion: 0 links = missing history, 1 = unambiguous result,
    // many = ambiguous. Existing links on a still-open lead are also refused.
    contains(
        convert,
        "[existing] => Ok((lead, existing.clone(), false))",
        "unambiguous completed conversion returns linked result",
    );
    contains(
        convert,
        "\"converted lead has no linked opportunity\"",
        "missing link conflict",
    );
    contains(
        convert,
        "\"lead conversion history is ambiguous; review linked opportunities\"",
        "ambiguous history conflict",
    );
    contains(
        convert,
        "\"lead is not eligible for conversion\"",
        "ineligible source conflict",
    );
    contains(
        convert,
        "\"lead already has linked opportunities; review them before converting\"",
        "existing historical links conflict",
    );
    contains(
        convert,
        "if converted_now {",
        "audit and response distinguish fresh conversion from retry",
    );
    assert_eq!(
        convert.matches("audit::record(").count(),
        1,
        "exactly one conversion audit call"
    );
    contains(convert, "action: \"convert\"", "conversion audit action");
    contains(
        convert,
        "detail: Some(serde_json::json!({ \"opportunity_id\":",
        "audit links the created opportunity",
    );
    contains(
        convert,
        "opportunity.id",
        "audit link uses the committed opportunity id",
    );
    assert!(
        !convert.contains("diesel::delete"),
        "conflicts must never delete linked records"
    );

    // Fresh opportunity derives ownership/context from the permitted source,
    // stays open and is not a win.
    contains(convert, "lead_id: Some(lead.id)", "link to closed source lead");
    contains(
        convert,
        "..lead.clone()",
        "preserve account, contact, owner, amount, currency, close date, tags and pipeline context",
    );
    contains(convert, "stage: Some(\"qualification\".to_string())", "qualification stage");
    contains(
        convert,
        "probability: Some(stage_probability(\"qualification\"))",
        "open opportunity probability",
    );
    contains(convert, "actual_close_date: None", "new opportunity remains open");
    contains(convert, "won: None", "conversion is not a win");
    contains(convert, "closed_at: None", "new opportunity is not closed");
    contains(convert, "lost_reason: None", "new opportunity has no loss reason");
    contains(convert, "stage_id: None", "lead stage id is not copied");
    contains(
        convert,
        "stage: STAGE_CONVERTED",
        "source lead closed as converted",
    );
    contains(
        convert,
        "probability: stage_probability(STAGE_CONVERTED)",
        "source converted probability",
    );
    contains(
        convert,
        "if !transition.changed {",
        "unexpected double conversion rolls back",
    );
    assert_eq!(
        convert.matches("stage: Some(\"converted\".to_string())").count(),
        0,
        "source close goes through the central stage transition"
    );
}

#[test]
fn conversion_does_not_add_blanket_lead_uniqueness() {
    let lifecycle = read("botserver/crates/botxrm/src/handlers/lifecycle.rs");
    contains(
        &lifecycle,
        ".filter(xrm_deals::lead_id.eq(id))",
        "history lookup remains query-scoped",
    );
    assert!(
        !lifecycle.contains("UNIQUE") && !lifecycle.contains("unique index"),
        "conversion serializes on the locked source, not a blanket unique constraint"
    );
}
