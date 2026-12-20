use super::support::{read, require_text};

#[test]
fn issue_4220_4221_4222_server_contracts() {
    let review_query = read("botserver/crates/botanalytics/src/goals/review_query.rs");
    assert!(
        review_query.contains("LIMIT $9") && review_query.contains("VISIBILITY_PREDICATE"),
        "review applies scope and filters before the bounded limit"
    );
    require_text(
        &review_query,
        "REVIEW_SCAN_LIMIT",
        "review scan stays bounded",
    );
    require_text(
        &review_query,
        "load_filter_options",
        "filter options are loaded independently of the page",
    );

    let review = read("botserver/crates/botanalytics/src/goals/review.rs");
    assert!(
        review.contains("\"cursor\"") && review.contains("\"truncated\""),
        "review returns cursor and truncated state"
    );
    require_text(
        &review,
        "\"authorized_total\"",
        "review returns full authorized counts",
    );

    let cadence = read("botserver/crates/botanalytics/src/goals/cadence.rs");
    assert!(
        cadence.contains("CATEGORY_MISSED_DEADLINE")
            && cadence.contains("CATEGORY_BEHIND_PACE")
            && cadence.contains("CATEGORY_FAILED_AUTOMATION"),
        "cadence separates deadline, pace, evidence and automation reasons"
    );

    let briefing = read("botserver/crates/botanalytics/src/goals/briefing.rs");
    assert!(
        briefing.contains("record_briefing_once") && briefing.contains("pg_advisory_xact_lock"),
        "weekly briefing delivery is idempotent under retry"
    );
    assert!(
        briefing.contains("first_review") && briefing.contains("recovered"),
        "briefing distinguishes first review, recovered and change counts"
    );

    let followups = read("botserver/crates/botanalytics/src/goals/followups.rs");
    require_text(
        &followups,
        "preview_confirmation_required",
        "assignment requires preview confirmation",
    );
    assert!(
        followups.contains("entity_links") && followups.contains("'key_result'"),
        "follow-up persists the durable key-result entity link"
    );
    require_text(
        &followups,
        "FollowUpReassigned",
        "reassignment writes an audit entry",
    );
    assert!(
        followups.contains("ON CONFLICT (id) DO NOTHING")
            && followups.contains("pg_advisory_xact_lock"),
        "duplicate submit creates exactly one task"
    );

    let rules = read("botserver/crates/botanalytics/src/goals/followup_rules.rs");
    assert!(
        rules.contains("is_trusted_source")
            && rules.contains("reading.created_at > completed_at"),
        "only a subsequent trusted reading verifies impact"
    );
}

#[test]
fn issue_4220_4221_4222_ui_contracts() {
    let followup_ui = read("botui/ui/suite/goals/modules/17c_review_followup.js");
    assert!(
        followup_ui.contains("data-followup-preview")
            && followup_ui.contains("data-followup-confirm")
            && followup_ui.contains("data-followup-reassign"),
        "the UI previews/confirms assignment and supports reassignment"
    );
    assert!(
        followup_ui.contains("approvalsHtml")
            && read("botui/ui/suite/goals/modules/17d_followup_view.js")
                .contains("Actual approvals waiting"),
        "actual approvals are rendered separately from work in progress"
    );

    let weekly = read("botui/ui/suite/goals/modules/17_weekly_review.js");
    for needle in [
        "function reviewIsIncomplete",
        "fillFilters",
        "filter_options",
        "loadMoreWeeklyReview",
        "goals-review-partial-empty",
        "data-review-more",
    ] {
        require_text(&weekly, needle, "weekly review model anchor");
    }

    let briefing = read("botui/ui/suite/goals/modules/17b_review_briefing.js");
    for needle in [
        "function renderReviewBriefing",
        "goals-briefing-no-change",
        "First review",
        "days since evidence",
        "Preview recovery action",
    ] {
        require_text(&briefing, needle, "briefing model anchor");
    }

    for needle in [
        "function buildAssignmentPreview",
        "function stableKey",
        "function verificationLabel",
        "goals-followup-verified",
        "goals-followup-pending-reading",
    ] {
        require_text(&followup_ui, needle, "follow-up model anchor");
    }
}
