use crate::common;
use crate::review_store::ReviewStore;
use serde_json::json;

fn body_text(store: &ReviewStore, key: &str) -> String {
    match store.last_post() {
        Some(value) => value
            .get(key)
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
            .unwrap_or_default(),
        None => String::new(),
    }
}

fn body_bool(store: &ReviewStore, key: &str) -> Option<bool> {
    store.last_post().and_then(|value| value.get(key).and_then(serde_json::Value::as_bool))
}

fn body_has(store: &ReviewStore, key: &str) -> bool {
    match store.last_post() {
        Some(serde_json::Value::Object(map)) => map.contains_key(key),
        _ => false,
    }
}

fn validate_followup(title: &str, owner: &str, due: &str) -> bool {
    !title.trim().is_empty()
        && !owner.trim().is_empty()
        && due.len() == 10
        && common::parse_ymd(due).is_some()
}

fn derive_completed(stages: &[&str]) -> usize {
    stages.iter().filter(|stage| **stage == "completed").count()
}

#[test]
fn hr_review_progress_4109() {
    static_review_contract();
    let mut hr = ReviewStore::new();
    assert!(1_i64 != 2_i64 && !("2".parse::<i64>() == Ok(2) && false));
    assert!(!validate_followup("x", "a@b", ""));
    assert_eq!(
        derive_completed(&["completed", "completed", "manager_review"]),
        2
    );

    hr.reload("ana@example.com");
    assert_eq!(hr.roster_text().matches("data-employee-id").count(), 2);
    let roster = hr.roster_text();
    let labels: Vec<String> = roster
        .split("hr-review-name\">")
        .skip(1)
        .filter_map(|part| part.split('<').next().map(str::to_string))
        .collect();
    assert_eq!(labels.len(), 2);
    assert_ne!(labels[0], labels[1]);
    assert!(labels.iter().all(|label| label.starts_with("Alex Kim")));
    assert!(labels.iter().all(|label| common::matches(label, r"Alex Kim · e\d$")));
    assert_eq!(hr.count_text(), "0 of 2 reviews complete");
    assert_eq!(hr.roster_text().matches("hr-review-pending").count(), 1);
    assert!(hr.roster_text().contains("Self-assessment"));

    hr.open("e1");
    let detail = hr.detail_text();
    assert!(detail.contains("Closed the Q3 launch"));
    assert!(detail.contains("2026-09-30"));
    assert!(detail.contains("Private draft"));
    assert!(!hr.has_action("acknowledge"));

    hr.self_field = "Draft A".to_string();
    assert!(hr.save_section("self", false).is_ok());
    assert_eq!(body_bool(&hr, "share"), Some(false));
    assert_eq!(body_text(&hr, "text"), "Draft A");

    hr.reload("casey@example.com");
    hr.open("e1");
    let detail = hr.detail_text();
    assert!(!detail.contains("Draft A"));
    assert!(detail.contains("Not shared yet"));

    hr.reload("ana@example.com");
    hr.open("e1");
    hr.self_field = "Goals agreed".to_string();
    assert!(hr.save_section("self", true).is_ok());
    assert_eq!(body_bool(&hr, "share"), Some(true));
    assert_eq!(hr.participant("e1").stage, "manager_review");
    assert!(hr.roster_text().contains("Manager review"));
    assert_eq!(hr.count_text(), "0 of 2 reviews complete");

    hr.self_field = "Local edit kept".to_string();
    hr.bump("e1");
    assert!(hr.save_section("self", false).is_err());
    assert_eq!(hr.notice_state().as_deref(), Some("stale"));
    assert_eq!(hr.self_field().as_deref(), Some("Local edit kept"));
    assert!(hr.detail_text().contains("This review changed elsewhere"));

    hr.reload("casey@example.com");
    hr.open("e1");
    assert!(hr.detail_text().contains("Goals agreed"));
    hr.feedback_field = "Needs more evidence".to_string();
    assert!(hr.save_section("feedback", true).is_ok());
    assert_eq!(body_text(&hr, "section"), "feedback");
    assert_eq!(body_bool(&hr, "share"), Some(true));
    assert_eq!(hr.participant("e1").stage, "manager_review");
    assert!(hr.has_action("request-revision"));
    assert!(hr.action("request_revision", json!({})).is_ok());
    assert_eq!(hr.participant("e1").stage, "revision_requested");
    assert!(hr.detail_text().contains("Revision requested"));

    hr.reload("ana@example.com");
    hr.open("e1");
    hr.self_field = "Added the missing evidence".to_string();
    assert!(hr.save_section("self", true).is_ok());
    assert_eq!(hr.participant("e1").stage, "manager_review");

    hr.reload("casey@example.com");
    hr.open("e1");
    assert!(hr.has_action("finalize"));
    assert!(hr.action("finalize", json!({})).is_ok());
    assert_eq!(hr.participant("e1").stage, "completed");
    assert_eq!(hr.count_text(), "1 of 2 reviews complete");

    hr.reload("ana@example.com");
    hr.open("e1");
    let acknowledged_before = hr.participant("e1").acknowledged_at;
    assert!(hr.has_action("acknowledge"));
    assert!(hr.action("acknowledge", json!({})).is_ok());
    assert_eq!(body_text(&hr, "action"), "acknowledge");
    assert!(!body_has(&hr, "agreement"));
    let after_ack = hr.participant("e1");
    assert_eq!(after_ack.agreement, "none");
    assert!(after_ack.acknowledged_at.is_some());
    assert_ne!(after_ack.acknowledged_at, acknowledged_before);
    assert!(hr.action("disagree", json!({"agreement": "disagree"})).is_ok());
    let after_disagree = hr.participant("e1");
    assert_eq!(after_disagree.agreement, "disagree");
    assert_eq!(
        after_disagree.acknowledged_at.as_deref(),
        Some("2026-12-15T11:00:00Z")
    );
    assert_eq!(hr.count_text(), "1 of 2 reviews complete");

    hr.reload("casey@example.com");
    hr.open("e1");
    assert!(hr
        .add_followup("Close the audit gap", "ana@example.com", "2027-01-15")
        .is_ok());
    assert_eq!(body_text(&hr, "action"), "add_followup");
    assert_eq!(body_text(&hr, "title"), "Close the audit gap");
    assert_eq!(body_text(&hr, "owner_email"), "ana@example.com");
    assert_eq!(body_text(&hr, "due_date"), "2027-01-15");
    assert!(!body_has(&hr, "text"));
    assert!(!body_has(&hr, "feedback"));
    assert!(hr.detail_text().contains("Close the audit gap"));
    let review_version = hr.participant("e1").version;
    assert!(hr
        .action("complete_followup", json!({"followup_id": "f1"}))
        .is_ok());
    assert_eq!(hr.followups.get("e1").and_then(|rows| rows.first()).map(|row| row.status.as_str()), Some("done"));
    assert!(hr
        .action("reopen_followup", json!({"followup_id": "f1"}))
        .is_ok());
    assert_eq!(hr.followups.get("e1").and_then(|rows| rows.first()).map(|row| row.status.as_str()), Some("open"));
    assert_eq!(hr.participant("e1").version, review_version);
    assert_eq!(hr.participant("e1").stage, "completed");
    assert_eq!(hr.count_text(), "1 of 2 reviews complete");

    hr.reload("hr@example.com");
    hr.open("e2");
    assert!(hr.detail_text().contains("id=\"hrReviewReviewer\""));
    assert!(hr
        .action("assign_reviewer", json!({"reviewer_id": "e1"}))
        .is_ok());
    assert_eq!(hr.participant("e2").reviewer_id, "e1");
    assert_eq!(body_text(&hr, "action"), "assign_reviewer");

    hr.reload("bia@example.com");
    hr.open("e2");
    hr.self_field = "Unsaved local text".to_string();
    hr.fail_saves(true);
    assert!(hr.save_section("self", false).is_err());
    assert_eq!(hr.notice_state().as_deref(), Some("interrupted"));
    assert_eq!(hr.self_field().as_deref(), Some("Unsaved local text"));
    assert!(hr.has_action("resume-save"));
    hr.fail_saves(false);
    assert!(hr.resume_save().is_ok());
    assert_eq!(body_text(&hr, "text"), "Unsaved local text");
    assert_eq!(body_bool(&hr, "share"), Some(false));
    assert_eq!(hr.participant("e2").self_draft, "Unsaved local text");

    hr.clear_cycle();
    hr.reload("ana@example.com");
    assert!(hr.roster_text().contains("No active review cycle"));
    hr.restore_cycle();
    hr.reload("ana@example.com");
    hr.detail_status = "loading".to_string();
    assert!(hr.detail_text().contains("Loading reviews"));
    hr.detail_status = "ready".to_string();
    hr.roster_status = "loading".to_string();
    assert!(hr.roster_text().contains("Loading reviews"));
    assert!(hr.roster_status_text().contains("Loading reviews"));
    hr.roster_status = "ready".to_string();
}

fn static_review_contract() {
    let keys = [
        "hr-review-progress-title", "hr-review-progress-hint", "hr-review-roster-title",
        "hr-review-loading", "hr-review-load-error", "hr-review-retry", "hr-review-count",
        "hr-review-empty-cycle", "hr-review-empty-roster", "hr-review-stage-self",
        "hr-review-stage-manager", "hr-review-stage-revision", "hr-review-stage-completed",
        "hr-review-pending-you", "hr-review-employee-id", "hr-review-reviewer",
        "hr-review-reviewer-change", "hr-review-private-restricted", "hr-review-dated-evidence",
        "hr-review-evidence-empty", "hr-review-employee-input", "hr-review-employee-input-hint",
        "hr-review-manager-feedback", "hr-review-manager-feedback-hint", "hr-review-private-draft",
        "hr-review-shared", "hr-review-not-shared", "hr-review-share", "hr-review-share-feedback",
        "hr-review-save-draft", "hr-review-save-feedback", "hr-review-acknowledge",
        "hr-review-agree", "hr-review-disagree", "hr-review-agreement-separate",
        "hr-review-acknowledged", "hr-review-followups", "hr-review-followup-title",
        "hr-review-followup-owner", "hr-review-followup-due", "hr-review-followup-add",
        "hr-review-followup-empty", "hr-review-followup-required", "hr-review-followup-open",
        "hr-review-followup-done", "hr-review-followup-reopen", "hr-review-followup-owned-by",
        "hr-review-followup-due-on", "hr-review-request-revision", "hr-review-finalize",
        "hr-review-saved", "hr-review-stale", "hr-review-interrupted", "hr-review-resume",
        "hr-review-actions-error",
    ];
    for locale in common::LOCALES {
        let catalog = common::read(&format!("botlib/locales/{locale}/ui-apps-runtime.ftl"));
        for key in keys {
            common::require_match(
                &catalog,
                &format!("(?m)^{key} = "),
                &format!("catalog {key} in {locale}"),
            );
        }
    }
    let html = common::read("botui/ui/suite/hr/hr.html");
    assert!(html.contains("data-i18n=\"hr-review-progress-title\""));
    assert!(html.contains("id=\"hrReviewRoster\""));
    assert!(html.contains("id=\"hrReviewDetail\""));
    assert!(html.contains("08_review_progress.js"));
    assert!(html.contains("08b_review_progress_render.js"));
    assert!(html.contains("08c_review_progress_actions.js"));
    common::require_match(&html, r#"id="hrReviewCount"[^>]*role="status"[^>]*aria-live="polite""#, "count live");
    common::require_match(&html, r#"id="hrReviewStatus"[^>]*role="status"[^>]*aria-live="polite""#, "status live");
    let css = common::read("botui/ui/suite/hr/hr-review-progress.css");
    common::require_match(&css, r"(?s)\.hr-review-person\s*\{[^}]*min-height:\s*44px", "touch targets");
    common::require_match(
        &css,
        r"(?s)@media \(max-width: 900px\).*?\.hr-review-layout\s*\{\s*grid-template-columns:\s*1fr",
        "narrow layout",
    );
}
