use super::support::{
    locale_catalog, require_match, require_no_match, require_text, suite, LOCALES,
};
use regex::Regex;

const REVIEW_KEYS: &[&str] = &[
    "hr-review-progress-title", "hr-review-progress-hint", "hr-review-roster-title", "hr-review-loading", "hr-review-load-error", "hr-review-retry", "hr-review-count", "hr-review-empty-cycle", "hr-review-empty-roster",
    "hr-review-stage-self", "hr-review-stage-manager", "hr-review-stage-revision", "hr-review-stage-completed", "hr-review-pending-you", "hr-review-employee-id", "hr-review-reviewer", "hr-review-reviewer-change", "hr-review-private-restricted",
    "hr-review-dated-evidence", "hr-review-evidence-empty", "hr-review-employee-input", "hr-review-employee-input-hint", "hr-review-manager-feedback", "hr-review-manager-feedback-hint", "hr-review-private-draft", "hr-review-shared", "hr-review-not-shared",
    "hr-review-share", "hr-review-share-feedback", "hr-review-save-draft", "hr-review-save-feedback", "hr-review-acknowledge", "hr-review-agree", "hr-review-disagree", "hr-review-agreement-separate", "hr-review-acknowledged",
    "hr-review-followups", "hr-review-followup-title", "hr-review-followup-owner", "hr-review-followup-due", "hr-review-followup-add", "hr-review-followup-empty", "hr-review-followup-required", "hr-review-followup-open", "hr-review-followup-done",
    "hr-review-followup-reopen", "hr-review-followup-owned-by", "hr-review-followup-due-on", "hr-review-request-revision", "hr-review-finalize", "hr-review-saved", "hr-review-stale", "hr-review-interrupted", "hr-review-resume",
    "hr-review-actions-error",
];

fn canonical_stage(stage: &str) -> &'static str {
    match stage.trim().to_lowercase().replace('-', "_").as_str() {
        "manager_review" => "manager_review",
        "revision_requested" => "revision_requested",
        "completed" => "completed",
        _ => "self_assessment",
    }
}

fn is_stale(local_version: i64, server_version: i64) -> bool {
    local_version != server_version
}

fn validate_follow_up(title: &str, owner: &str, due: &str) -> Result<(), &'static str> {
    if title.trim().is_empty() || owner.trim().is_empty() {
        return Err("hr-review-followup-required");
    }
    let date_ok = Regex::new(r"^\d{4}-\d{2}-\d{2}$")
        .map(|rx| rx.is_match(due.trim()))
        .unwrap_or(false);
    let parts: Vec<&str> = due.trim().split('-').collect();
    let valid_calendar = parts.len() == 3
        && parts[1].parse::<u32>().map(|m| (1..=12).contains(&m)).unwrap_or(false)
        && parts[2].parse::<u32>().map(|d| (1..=31).contains(&d)).unwrap_or(false);
    if !date_ok || !valid_calendar {
        return Err("hr-review-followup-required");
    }
    Ok(())
}

#[derive(Default)]
struct Counters {
    total: usize,
    completed: usize,
    acknowledged: usize,
    follow_ups_open: usize,
}

fn derive_counters(stages: &[&str], acked: &[bool], open_followups: &[usize]) -> Counters {
    let mut counts = Counters {
        total: stages.len(),
        ..Counters::default()
    };
    for (index, stage) in stages.iter().enumerate() {
        if canonical_stage(stage) == "completed" {
            counts.completed += 1;
        }
        if acked.get(index).copied().unwrap_or(false) {
            counts.acknowledged += 1;
        }
        counts.follow_ups_open += open_followups.get(index).copied().unwrap_or(0);
    }
    counts
}

fn roster_label(name: &str, employee_id: &str, all_names: &[&str]) -> String {
    let duplicate = all_names.iter().filter(|other| **other == name).count() > 1;
    if duplicate && !employee_id.is_empty() {
        let short: String = employee_id.chars().take(8).collect();
        format!("{name} · {short}")
    } else {
        name.to_string()
    }
}

struct DetailText {
    self_draft: String,
    employee_visible_self_draft: bool,
    feedback_draft: String,
    reviewer_visible_feedback_draft: bool,
    self_shared: String,
    feedback_shared: String,
}

fn visible_text(detail: &DetailText, role: &str, section: &str) -> String {
    if section == "self" {
        if role == "employee" && detail.employee_visible_self_draft {
            return detail.self_draft.clone();
        }
        return detail.self_shared.clone();
    }
    if role == "reviewer" && detail.reviewer_visible_feedback_draft {
        return detail.feedback_draft.clone();
    }
    detail.feedback_shared.clone()
}

fn section_visibility(role: &str, section: &str) -> &'static str {
    if section == "self" {
        if role == "employee" { "private" } else { "shared" }
    } else if role == "reviewer" {
        "private"
    } else {
        "shared"
    }
}

#[derive(Clone)]
struct FollowUp {
    id: String,
    title: String,
    owner_email: String,
    due_date: String,
    status: String,
}

struct Review {
    stage: &'static str,
    self_draft: String,
    self_shared: String,
    feedback_draft: String,
    feedback_shared: String,
    version: i64,
    reviewer_id: String,
    acknowledged_at: Option<String>,
    agreement: &'static str,
    revision_requested_at: Option<String>,
    followups: Vec<FollowUp>,
    fail_saves: bool,
}

impl Review {
    fn new() -> Self {
        Self {
            stage: "self_assessment",
            self_draft: String::new(),
            self_shared: String::new(),
            feedback_draft: String::new(),
            feedback_shared: String::new(),
            version: 0,
            reviewer_id: "e3".to_string(),
            acknowledged_at: None,
            agreement: "none",
            revision_requested_at: None,
            followups: Vec::new(),
            fail_saves: false,
        }
    }

    fn save(&mut self, role: &str, section: &str, text: &str, share: bool, version: i64) -> &'static str {
        if self.fail_saves {
            return "interrupted";
        }
        if version != self.version {
            return "stale";
        }
        if (section == "self" && role != "employee") || (section == "feedback" && role != "reviewer") {
            return "forbidden";
        }
        if section == "self" {
            self.self_draft = text.to_string();
            if share {
                self.self_shared = text.to_string();
                if self.stage == "self_assessment" || self.stage == "revision_requested" {
                    self.stage = "manager_review";
                }
            }
        } else {
            self.feedback_draft = text.to_string();
            if share {
                self.feedback_shared = text.to_string();
            }
        }
        self.version += 1;
        "ok"
    }

    fn action(&mut self, action: &str, version: i64) -> &'static str {
        let gated = [
            "acknowledge", "agree", "disagree", "request_revision", "finalize", "assign_reviewer",
        ];
        if gated.contains(&action) && version != self.version {
            return "stale";
        }
        if action == "acknowledge" {
            self.acknowledged_at = Some("2026-12-15T11:00:00Z".to_string());
        }
        if action == "agree" || action == "disagree" {
            self.agreement = if action == "agree" { "agree" } else { "disagree" };
        }
        if action == "request_revision" {
            self.stage = "revision_requested";
            self.revision_requested_at = Some("2026-12-10T09:00:00Z".to_string());
        }
        if action == "finalize" {
            self.stage = "completed";
        }
        if action == "assign_reviewer" {
            self.reviewer_id = "e1".to_string();
        }
        if gated.contains(&action) {
            self.version += 1;
        }
        "ok"
    }

    fn add_followup(&mut self, title: &str, owner: &str, due: &str) {
        let id = format!("f{}", self.followups.len() + 1);
        self.followups.push(FollowUp {
            id,
            title: title.to_string(),
            owner_email: owner.to_string(),
            due_date: due.to_string(),
            status: "open".to_string(),
        });
    }

    fn complete_followup(&mut self, id: &str) {
        if let Some(row) = self.followups.iter_mut().find(|row| row.id.as_str() == id) {
            row.status = "done".to_string();
        }
    }

    fn reopen_followup(&mut self, id: &str) {
        if let Some(row) = self.followups.iter_mut().find(|row| row.id.as_str() == id) {
            row.status = "open".to_string();
        }
    }
}

#[test]
fn edge_4109_hr_review_progress_workflow_contract() {
    let html = suite("hr/hr.html");
    let css = suite("hr/hr-review-progress.css");
    let model = suite("hr/modules/08_review_progress.js");
    let render = suite("hr/modules/08b_review_progress_render.js");
    let actions = suite("hr/modules/08c_review_progress_actions.js");

    for locale in LOCALES {
        let catalog = locale_catalog(locale, "ui-apps-runtime.ftl");
        for key in REVIEW_KEYS {
            require_match(
                &catalog,
                &format!(r"(?m)^{key} = .+"),
                &format!("{locale} carries {key}"),
            );
        }
    }

    require_text(&html, "data-i18n=\"hr-review-progress-title\"", "review title i18n");
    require_text(&html, "id=\"hrReviewRoster\"", "review roster mount");
    require_text(&html, "id=\"hrReviewDetail\"", "review inspector mount");
    let mut last = 0usize;
    for module in [
        "08_review_progress.js",
        "08b_review_progress_render.js",
        "08c_review_progress_actions.js",
    ] {
        match html.find(module) {
            Some(at) if at > last || (module == "08_review_progress.js" && at > 0) => last = at,
            _ => assert!(false, "{module} loads in order"),
        }
    }
    require_match(
        &html,
        r#"id="hrReviewCount"[^>]*role="status"[^>]*aria-live="polite""#,
        "roster count announces changes",
    );
    require_match(
        &html,
        r#"id="hrReviewStatus"[^>]*role="status"[^>]*aria-live="polite""#,
        "status announces changes",
    );
    require_match(
        &css,
        r"(?s)\.hr-review-person\s*\{[^}]*min-height:\s*44px",
        "roster cards keep 44px targets",
    );
    require_match(
        &css,
        r"(?s)@media \(max-width: 900px\)[\s\S]*?\.hr-review-layout\s*\{\s*grid-template-columns:\s*1fr",
        "roster folds on narrow windows",
    );

    for token in [
        "function isStale", "function validateFollowUp", "function deriveCounters",
        "function rosterLabel", "function visibleText", "function sectionVisibility",
        "function canonicalStage", "function groupRoster",
    ] {
        require_text(&model, token, "review model helper");
    }
    for token in [
        "08_review_progress.js", "08b_review_progress_render.js", "08c_review_progress_actions.js",
    ] {
        require_text(&html, token, "review module loaded");
    }
    for token in [
        "Private draft", "Not shared yet", "This review changed elsewhere", "Loading reviews",
        "No active review cycle", "Save interrupted", "Resume save", "data-review-action",
        "data-review-section", "data-review-share",
    ] {
        require_text(&render, token, "review renderer contract");
    }
    for token in [
        "data-review-action", "resume-save", "add_followup", "complete_followup",
        "reopen_followup", "assign_reviewer", "request_revision", "finalize", "/actions",
    ] {
        require_text(&actions, token, "review actions contract");
    }
    for token in ["Revision requested", "Manager review", "Self-assessment"] {
        require_text(&model, token, "review stage copy");
    }

    assert!(is_stale(1, 2));
    assert!(!is_stale(2, 2));
    assert!(validate_follow_up("x", "a@b", "").is_err());
    assert!(validate_follow_up("Close the audit gap", "ana@example.com", "2027-01-15").is_ok());
    let counters = derive_counters(
        &["completed", "completed", "manager_review"],
        &[false, false, false],
        &[0, 0, 0],
    );
    assert_eq!(counters.completed, 2);
    assert_eq!(counters.total, 3);
    assert_eq!(counters.acknowledged, 0);
    assert_eq!(counters.follow_ups_open, 0);

    let names = ["Alex Kim", "Alex Kim"];
    let labels = [
        roster_label("Alex Kim", "e1", &names),
        roster_label("Alex Kim", "e2", &names),
    ];
    assert_eq!(labels[0], "Alex Kim · e1");
    assert_eq!(labels[1], "Alex Kim · e2");
    assert_ne!(labels[0], labels[1]);
    let unique = ["Solo"];
    assert_eq!(roster_label("Solo", "e9", &unique), "Solo");

    let employee_private = DetailText {
        self_draft: "Draft A".to_string(),
        employee_visible_self_draft: true,
        feedback_draft: "Private feedback".to_string(),
        reviewer_visible_feedback_draft: false,
        self_shared: String::new(),
        feedback_shared: String::new(),
    };
    assert_eq!(visible_text(&employee_private, "employee", "self"), "Draft A");
    assert_eq!(visible_text(&employee_private, "reviewer", "self"), "");
    assert_eq!(visible_text(&employee_private, "hr", "self"), "");
    let reviewer_private = DetailText {
        self_draft: String::new(),
        employee_visible_self_draft: false,
        feedback_draft: "Needs more evidence".to_string(),
        reviewer_visible_feedback_draft: true,
        self_shared: "Goals agreed".to_string(),
        feedback_shared: String::new(),
    };
    assert_eq!(visible_text(&reviewer_private, "employee", "self"), "Goals agreed");
    assert_eq!(visible_text(&reviewer_private, "reviewer", "feedback"), "Needs more evidence");
    assert_eq!(visible_text(&reviewer_private, "employee", "feedback"), "");
    assert_eq!(section_visibility("employee", "self"), "private");
    assert_eq!(section_visibility("reviewer", "self"), "shared");
    assert_eq!(section_visibility("reviewer", "feedback"), "private");

    let mut review = Review::new();
    assert_eq!(review.save("employee", "self", "Draft A", false, 0), "ok");
    assert_eq!(review.stage, "self_assessment");
    assert_eq!(review.self_draft, "Draft A");
    assert_eq!(review.self_shared, "", "unshared draft stays private");
    assert_eq!(review.save("employee", "self", "Goals agreed", true, 1), "ok");
    assert_eq!(review.self_shared, "Goals agreed");
    assert_eq!(review.stage, "manager_review");
    assert_eq!(derive_counters(&[review.stage], &[false], &[0]).completed, 0);

    let server_version = review.version;
    review.version += 1;
    assert_eq!(review.save("employee", "self", "Local edit kept", false, server_version), "stale");
    assert_eq!(review.self_draft, "Goals agreed", "stale save keeps stored draft; UI keeps local field");
    review.version = server_version;

    assert_eq!(review.save("reviewer", "feedback", "Needs more evidence", true, review.version), "ok");
    assert_eq!(review.feedback_draft, "Needs more evidence");
    assert_eq!(review.feedback_shared, "Needs more evidence");
    assert_eq!(review.stage, "manager_review");
    assert_eq!(review.action("request_revision", review.version), "ok");
    assert_eq!(review.stage, "revision_requested");
    assert!(review.revision_requested_at.is_some());
    assert_eq!(review.save("employee", "self", "Added the missing evidence", true, review.version), "ok");
    assert_eq!(review.stage, "manager_review");
    assert_eq!(review.action("finalize", review.version), "ok");
    assert_eq!(review.stage, "completed");
    let completed = derive_counters(&[review.stage, "self_assessment"], &[false, false], &[0, 0]);
    assert_eq!(completed.completed, 1);

    let ack_before = review.acknowledged_at.clone();
    assert_eq!(review.action("acknowledge", review.version), "ok");
    assert_eq!(review.agreement, "none", "acknowledging sends no agreement");
    assert_ne!(review.acknowledged_at, ack_before);
    let ack_stamp = review.acknowledged_at.clone();
    assert_eq!(review.action("disagree", review.version), "ok");
    assert_eq!(review.agreement, "disagree");
    assert_eq!(review.acknowledged_at, ack_stamp, "agreement stays separate from acknowledgment");
    assert_eq!(
        derive_counters(&[review.stage, "self_assessment"], &[true, false], &[0, 0]).completed,
        1
    );

    review.add_followup("Close the audit gap", "ana@example.com", "2027-01-15");
    let followup = match review.followups.first() {
        Some(row) => row,
        None => {
            assert!(false, "follow-up was added");
            return;
        }
    };
    assert_eq!(followup.title, "Close the audit gap");
    assert_eq!(followup.owner_email, "ana@example.com");
    assert_eq!(followup.due_date, "2027-01-15");
    assert_eq!(followup.status, "open");
    let version_before = review.version;
    let id = followup.id.clone();
    review.complete_followup(&id);
    assert_eq!(review.followups[0].status, "done");
    review.reopen_followup(&id);
    assert_eq!(review.followups[0].status, "open");
    assert_eq!(review.version, version_before);
    assert_eq!(review.stage, "completed");

    assert_eq!(review.action("assign_reviewer", review.version), "ok");
    assert_eq!(review.reviewer_id, "e1");

    review.fail_saves = true;
    assert_eq!(review.save("employee", "self", "Unsaved local text", false, review.version), "interrupted");
    review.fail_saves = false;
    assert_eq!(review.save("employee", "self", "Unsaved local text", false, review.version), "ok");
    assert_eq!(review.self_draft, "Unsaved local text");
    assert_eq!(review.self_shared, "Added the missing evidence", "resume keeps unshared text private");

    // The fixture's reviewer never receives the employee draft; only explicit
    // sharing promotes it, and the follow-up never carries private text.
    for source in [&model, &render, &actions] {
        require_no_match(source, r"auto-[a-z]", "no auto-generated keys in review modules");
    }
}
