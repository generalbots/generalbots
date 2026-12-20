//! Offline Rust botcheck regressions for the growth-plan review/publication
//! flow (#4297). These checks read the shipped sources and assert the concrete
//! approval, scope, subset and recovery contracts without spawning anything.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

#[test]
fn growth_plan_review_and_approval_are_versioned_and_scoped() {
    let review = read("botserver/crates/botanalytics/src/goals/growth_plan/review.rs");
    let handlers = read("botserver/crates/botanalytics/src/goals/growth_plan/handlers.rs");
    let types = read("botserver/crates/botanalytics/src/goals/growth_plan/types.rs");

    contains(&review, "pub fn draft_plan_hash", "current plan hash");
    contains(&review, "pub fn bind_approval_scoped", "scoped approval binding");
    contains(&review, "financial_source_revision", "approval stores financial source revision");
    contains(&review, "current_source_revision != approved_source_revision", "changed source invalidates approval");
    contains(&review, "\"financial_detail_restricted\"", "restricted financial review");
    contains(&review, "redact_reconciliation(&mut reconciliation)", "restricted contribution gaps");
    contains(&review, "fn is_observer_role", "observer role helper");
    contains(&review, "plan_revision_changed", "revision invalidation reason");
    contains(&review, "project_dates_changed", "project date revalidation");
    contains(&review, "availability_changed", "availability revalidation");
    contains(&review, "initiative.excluded_reason.is_none()", "excluded initiative receives no live work");
    contains(&types, "pub financial_source_revision: Option<String>", "approval source revision field");

    contains(&handlers, "bind_approval_scoped(", "approval handler uses scoped binding");
    contains(&handlers, "approver_must_be_current_user", "approver cannot be spoofed");
    contains(&handlers, "observer_cannot_approve", "observer cannot approve");
    contains(&handlers, "observer_cannot_publish", "observer cannot publish");
    contains(&handlers, "scope_covers_draft(&draft, &led)", "department scope enforced");
    contains(&handlers, "scoped_edit_allowed(&draft, &roots, &edit)", "manager edits limited to scope");
    contains(&handlers, "if !has_edits", "view switch preserves draft");
    contains(&handlers, "plan_edited_after_approval", "edit invalidates approval");
}

#[test]
fn growth_plan_subset_rejection_recomputes_gaps_and_never_claims_full_coverage() {
    let publish = read("botserver/crates/botanalytics/src/goals/growth_plan/publish.rs");
    let handlers = read("botserver/crates/botanalytics/src/goals/growth_plan/handlers.rs");

    contains(&publish, "fn recompute_contributions_for_included", "subset recomputes gaps");
    contains(&publish, "pub fn reject_branch", "branch rejection helper");
    contains(&publish, "recompute_contributions_for_included(draft)", "reject recomputes uncovered gap");
    contains(&publish, "fn publication_status", "publication status helper");
    contains(&publish, "reconciliation.has_gap || reconciliation.has_over_allocation", "partial coverage is not complete");
    contains(&publish, "\"partial\" => \"partially_published\"", "partial draft status");
    contains(&handlers, "reject_branch(", "rejection handler recomputes dependent work");
}

#[test]
fn growth_plan_publish_retry_is_safe_and_requires_consent_for_new_work() {
    let publish = read("botserver/crates/botanalytics/src/goals/growth_plan/publish.rs");
    let handlers = read("botserver/crates/botanalytics/src/goals/growth_plan/handlers.rs");
    let store = read("botserver/crates/botanalytics/src/goals/growth_plan/store.rs");

    contains(&publish, "record.status == \"incomplete\"", "resume only incomplete publication");
    contains(&publish, "if !is_resume && request.consent != Some(true)", "resume cannot bypass consent");
    contains(&publish, "\"complete\" | \"partial\"", "double click returns published record");
    contains(&publish, "stable_item_id(draft.draft_id, &idempotency_key)", "stable publication key");
    contains(&publish, "item.attempts >= MAX_PUBLICATION_ATTEMPTS", "retry cap reported");
    contains(&publish, "resumable_action(draft.draft_id, draft.revision)", "resumable action returned");
    contains(&publish, "store::save_publication(conn, context, &record)", "durable publication saved");
    contains(&publish, "store::save_consent(conn, context, draft.draft_id, &consent)", "consent recorded after validation");
    contains(&publish, "build_notifications(", "notification preview separate from send");
    contains(&publish, "request.notification_recipients", "notification recipients separated");
    contains(&publish, "notifications_sent = 0", "publish never sends notifications");
    contains(&publish, "ON CONFLICT (id) DO NOTHING", "task insert idempotent");
    contains(&publish, "ON CONFLICT DO NOTHING", "project insert idempotent");
    contains(&publish, ".on_conflict_do_nothing()", "goal insert idempotent");
    contains(&publish, "if let Some(project_id) = project_id", "task project link recorded");
    contains(&publish, "insert_entity_link(", "task links reconciled");
    contains(&store, "load_publication_by_key", "publication lookup by key");
    assert!(
        !handlers.contains("\"publish\",\n                request.notification_preview"),
        "handler must not record publish consent before validation"
    );
}

#[test]
fn growth_plan_cancel_and_rejection_do_not_imply_consent_and_are_role_checked() {
    let handlers = read("botserver/crates/botanalytics/src/goals/growth_plan/handlers.rs");

    contains(&handlers, "if !super::review::can_edit_plan(&role)", "edit role checked");
    contains(&handlers, "plan_cancelled", "cancel invalidates approval");
    contains(&handlers, "branch_rejected", "reject invalidates approval");
    contains(&handlers, "store::save_publication(", "cancellation persisted on publication record");
    contains(&handlers, "draft.revision = draft.revision.saturating_add(1)", "rejection versions plan");
    contains(&handlers, "request.reason.as_deref(),\n            false,", "cancel consent is not implied");
}
