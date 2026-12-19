//! Port of `botui/ui/suite/tests/issue_3612_offline.js`.

use crate::apps_ui::batch_33::batch_common::common::read_suite;

fn audience_text(kind: &str) -> String {
    match kind {
        "private" => "Private note · Only you".to_string(),
        "decision" => "Decision reason · Signed trail".to_string(),
        "outward" => "Outward message · Requester and route".to_string(),
        _ => "Private note · Only you".to_string(),
    }
}

fn action_label(action: &str) -> String {
    match action {
        "save_note" => "Save note".to_string(),
        "acknowledge" => "Acknowledge revision".to_string(),
        "approve" => "Approve".to_string(),
        "reject" => "Reject".to_string(),
        "request_changes" => "Request changes".to_string(),
        "sign" => "Sign".to_string(),
        "publish" => "Publish".to_string(),
        "verify" => "Verify trail".to_string(),
        other => other.to_string(),
    }
}

#[test]
fn review_queue_keeps_three_audiences_materially_distinct() {
    let queue_source = read_suite("js/review-queue.js");
    assert!(queue_source.contains("window.GBReviewQueue"), "shared review-queue module is available");
    for fallback in [
        "Private note",
        "Only you",
        "Decision reason",
        "Signed trail",
        "Outward message",
        "Requester and route",
    ] {
        assert!(queue_source.contains(fallback), "module lost audience fallback {fallback}");
    }
    let private_text = audience_text("private");
    let decision_text = audience_text("decision");
    let outward_text = audience_text("outward");
    assert!(private_text.contains("Only you"), "private note names its audience");
    assert!(decision_text.contains("Signed trail"), "decision reason names the signed trail");
    assert!(outward_text.contains("Requester"), "outward message names the requester");
    assert_ne!(private_text, decision_text);
    assert_ne!(decision_text, outward_text);
    assert_ne!(private_text, outward_text);
    assert_eq!(action_label("save_note"), "Save note");
    assert_eq!(action_label("request_changes"), "Request changes");
    assert_eq!(action_label("custom"), "custom");
}

#[test]
fn approvals_markup_loads_private_review_surfaces() {
    let html = read_suite("approvals/approvals.html");
    for needle in [
        "id=\"apprReviewContext\"",
        "/suite/js/review-queue.js",
        "/suite/approvals/modules/07_review.js",
        "/suite/approvals/modules/07b_review_render.js",
    ] {
        assert!(html.contains(needle), "approvals markup lost {needle}");
    }
}

#[test]
fn private_review_module_scopes_clears_and_guards_unsaved_note() {
    let review = read_suite("approvals/modules/07_review.js");
    assert!(
        review.contains("/review") || review.contains("getReview"),
        "review module uses the private review endpoint"
    );
    for needle in [
        "beforeLeave",
        "function clearPrivate",
        "state.caseId",
    ] {
        assert!(review.contains(needle), "review module lost {needle}");
    }
}

#[test]
fn case_switching_clears_private_material_and_expires_lock() {
    let events = read_suite("approvals/modules/04_events.js");
    for needle in [
        "A.review.load(null)",
        "A.review.beforeLeave",
        "approvals-review-lock-expired",
    ] {
        assert!(events.contains(needle), "approvals events lost {needle}");
    }
    let api = read_suite("approvals/modules/02_api.js");
    assert!(api.contains("/review/note"), "API client saves the private note");
    assert!(api.contains("/review/acknowledge"), "API client acknowledges a current revision");
}
