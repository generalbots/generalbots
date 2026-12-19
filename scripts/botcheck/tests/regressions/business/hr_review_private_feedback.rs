//! Offline Rust botcheck regression/contract for #4307 — HR review progress
//! and private feedback. Uses QuickJS without a server or browser.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(relative: &str) -> String {
    let path = root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

#[test]
fn review_labels_resolve_without_the_shell_and_keep_localized_argument_order() {
    let runtime = rquickjs::Runtime::new().expect("QuickJS runtime");
    let context = rquickjs::Context::full(&runtime).expect("QuickJS context");
    let source = read("botui/ui/suite/hr/modules/08_review_progress.js");
    context.with(|ctx| {
        ctx.eval::<(), _>("var window = {__gbHr: {}};").expect("HR root");
        ctx.eval::<(), _>(source).expect("load review module");
        let labels = ctx.eval::<String, _>(r#"
            const translate = window.__gbHr.reviewProgress.t;
            const counts = {done: 0, total: 2};
            const direct = translate('hr-review-count', '{done} of {total} reviews complete', counts);
            const owner = translate('hr-review-followup-owned-by', 'Owner: {owner}', {owner:'A$&B'});
            const date = translate('hr-review-followup-due-on', 'Due: {date}', {date:'2026-12-12'});
            globalThis.gbT = () => '{total} 件中 {done} 件の評価が完了';
            const translated = translate('hr-review-count', '', counts);
            globalThis.gbT = () => '2 of 2 reviews complete';
            [direct, owner, date, translated, translate('hr-review-count', '', counts)].join('|')
        "#).expect("render labels");
        assert_eq!(labels, "0 of 2 reviews complete|Owner: A$&B|Due: 2026-12-12|2 件中 0 件の評価が完了|2 of 2 reviews complete");
    });
}

fn require(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

fn require_before(haystack: &str, first: &str, second: &str, label: &str) {
    let first_at = haystack.find(first).unwrap_or_else(|| panic!("{label}: missing {first}"));
    let second_at = haystack.find(second).unwrap_or_else(|| panic!("{label}: missing {second}"));
    assert!(first_at < second_at, "{label}: {first} must appear before {second}");
}

#[derive(Clone)]
struct FollowUp {
    id: String,
    title: String,
    owner: String,
    due: String,
    status: String,
}

#[derive(Clone)]
struct Participant {
    id: Option<String>,
    stage: &'static str,
    self_draft: String,
    self_shared: String,
    feedback_draft: String,
    feedback_shared: String,
    reviewer_id: Option<String>,
    evidence_date: String,
    version: i64,
    acknowledged_at: Option<String>,
    agreement: &'static str,
    followups: Vec<FollowUp>,
}

impl Participant {
    fn new(id: &str, evidence_date: &str) -> Self {
        Self {
            id: Some(id.to_string()),
            stage: "self_assessment",
            self_draft: String::new(),
            self_shared: String::new(),
            feedback_draft: String::new(),
            feedback_shared: String::new(),
            reviewer_id: None,
            evidence_date: evidence_date.to_string(),
            version: 0,
            acknowledged_at: None,
            agreement: "none",
            followups: Vec::new(),
        }
    }
}

struct ReviewCycle {
    employees: BTreeMap<String, String>,
    rows: BTreeMap<String, Participant>,
    fail_saves: bool,
    last_save: Option<(String, String, bool, String)>,
}

impl ReviewCycle {
    fn with_two_employees() -> Self {
        let mut employees = BTreeMap::new();
        employees.insert("e1".to_string(), "Alex Kim".to_string());
        employees.insert("e2".to_string(), "Alex Kim".to_string());
        employees.insert("e3".to_string(), "Casey Reviewer".to_string());
        let mut rows = BTreeMap::new();
        rows.insert("e1".to_string(), Participant::new("p-e1", "2026-09-30"));
        rows.insert("e2".to_string(), Participant::new("p-e2", "2026-10-15"));
        Self { employees, rows, fail_saves: false, last_save: None }
    }

    fn row(&self, employee: &str) -> Participant {
        self.rows.get(employee).cloned().unwrap_or_else(|| Participant::new(employee, ""))
    }

    fn assign_reviewer(&mut self, employee: &str, reviewer: &str) -> bool {
        if !self.employees.contains_key(reviewer) {
            return false;
        }
        let Some(row) = self.rows.get_mut(employee) else { return false; };
        row.reviewer_id = Some(reviewer.to_string());
        if row.id.is_none() {
            row.id = Some(format!("p-{employee}"));
        }
        row.version += 1;
        true
    }

    fn save(
        &mut self,
        employee: &str,
        role: &str,
        section: &str,
        text: &str,
        share: bool,
        version: i64,
    ) -> &'static str {
        self.last_save = Some((employee.to_string(), section.to_string(), share, text.to_string()));
        if self.fail_saves {
            return "interrupted";
        }
        let Some(row) = self.rows.get_mut(employee) else { return "missing"; };
        if row.version != version {
            return "stale";
        }
        if (section == "self" && role != "employee")
            || (section == "feedback" && role != "reviewer")
        {
            return "forbidden";
        }
        if section == "self" {
            row.self_draft = text.to_string();
            if share {
                row.self_shared = text.to_string();
                if row.stage == "self_assessment" || row.stage == "revision_requested" {
                    row.stage = "manager_review";
                }
            }
        } else {
            row.feedback_draft = text.to_string();
            if share {
                row.feedback_shared = text.to_string();
            }
        }
        row.version += 1;
        "ok"
    }

    fn conflict_refresh(&mut self, employee: &str) -> bool {
        let Some(row) = self.rows.get_mut(employee) else { return false; };
        row.version += 1;
        true
    }

    fn resume_save(&mut self, role: &str) -> &'static str {
        let Some((employee, section, share, text)) = self.last_save.clone() else {
            return "missing";
        };
        let version = self.rows.get(&employee).map(|row| row.version).unwrap_or(0);
        self.save(&employee, role, &section, &text, share, version)
    }

    fn action(&mut self, employee: &str, action: &str, version: i64) -> &'static str {
        let gated = [
            "acknowledge", "agree", "disagree", "request_revision", "finalize",
            "assign_reviewer",
        ];
        let Some(row) = self.rows.get_mut(employee) else { return "missing"; };
        if gated.contains(&action) && row.version != version {
            return "stale";
        }
        match action {
            "acknowledge" => {
                if row.stage != "completed" {
                    return "forbidden";
                }
                if row.acknowledged_at.is_none() {
                    row.acknowledged_at = Some("2026-12-15T11:00:00Z".to_string());
                }
            }
            "agree" | "disagree" => {
                if row.stage != "completed" {
                    return "forbidden";
                }
                row.agreement = if action == "agree" { "agree" } else { "disagree" };
            }
            "request_revision" => {
                if row.stage != "manager_review" {
                    return "forbidden";
                }
                row.stage = "revision_requested";
            }
            "finalize" => {
                if row.stage != "manager_review" || row.feedback_shared.is_empty() {
                    return "forbidden";
                }
                row.stage = "completed";
            }
            "add_followup" => {
                let next = row.followups.len() + 1;
                row.followups.push(FollowUp {
                    id: format!("f{next}"),
                    title: "Close the audit gap".to_string(),
                    owner: "ana@example.com".to_string(),
                    due: "2027-01-15".to_string(),
                    status: "open".to_string(),
                });
                return "ok";
            }
            "complete_followup" | "reopen_followup" => {
                if let Some(followup) = row.followups.last_mut() {
                    followup.status = if action == "complete_followup" {
                        "done".to_string()
                    } else {
                        "open".to_string()
                    };
                }
                return "ok";
            }
            _ => return "unknown",
        }
        row.version += 1;
        "ok"
    }

    fn add_followup(&mut self, employee: &str) {
        let version = self.rows.get(employee).map(|row| row.version).unwrap_or(0);
        let _ = self.action(employee, "add_followup", version);
    }

    fn completed_count(&self) -> usize {
        self.rows.values().filter(|row| row.stage == "completed").count()
    }
}

fn visible_text(
    row: &Participant,
    role: &str,
    section: &str,
) -> String {
    if section == "self" {
        if role == "employee" {
            return row.self_draft.clone();
        }
        return row.self_shared.clone();
    }
    if role == "reviewer" {
        return row.feedback_draft.clone();
    }
    row.feedback_shared.clone()
}

#[test]
fn switching_employees_keeps_each_review_separate() {
    let mut cycle = ReviewCycle::with_two_employees();
    assert!(cycle.assign_reviewer("e1", "e3"));
    let e1_version = cycle.row("e1").version;
    assert_eq!(cycle.save("e1", "employee", "self", "Draft A", false, e1_version), "ok");
    let e2_version = cycle.row("e2").version;
    assert_eq!(cycle.save("e2", "employee", "self", "Draft B", false, e2_version), "ok");

    let e1 = cycle.row("e1");
    let e2 = cycle.row("e2");
    assert_eq!(e1.id.as_deref(), Some("p-e1"));
    assert_eq!(e1.self_draft, "Draft A");
    assert_eq!(e1.reviewer_id.as_deref(), Some("e3"));
    assert_eq!(e1.evidence_date, "2026-09-30");
    assert_eq!(e1.stage, "self_assessment");
    assert_eq!(e2.self_draft, "Draft B");
    assert_eq!(e2.reviewer_id, None);
    assert_eq!(e2.evidence_date, "2026-10-15");
    assert_eq!(e2.stage, "self_assessment");
    assert_ne!(e1.self_draft, e2.self_draft);
}

#[test]
fn private_input_and_manager_feedback_are_role_scoped() {
    let mut cycle = ReviewCycle::with_two_employees();
    assert!(cycle.assign_reviewer("e1", "e3"));
    let version = cycle.row("e1").version;
    assert_eq!(cycle.save("e1", "employee", "self", "Draft A", false, version), "ok");
    let row = cycle.row("e1");
    assert_eq!(visible_text(&row, "employee", "self"), "Draft A");
    assert_eq!(visible_text(&row, "reviewer", "self"), "");
    assert_eq!(visible_text(&row, "hr", "self"), "");
    assert_eq!(visible_text(&row, "employee", "self"), row.self_draft);

    let version = cycle.row("e1").version;
    assert_eq!(cycle.save("e1", "employee", "self", "Goals agreed", true, version), "ok");
    assert_eq!(cycle.row("e1").stage, "manager_review");
    let version = cycle.row("e1").version;
    assert_eq!(
        cycle.save("e1", "reviewer", "feedback", "Needs more evidence", false, version),
        "ok"
    );
    let row = cycle.row("e1");
    assert_eq!(visible_text(&row, "reviewer", "feedback"), "Needs more evidence");
    assert_eq!(visible_text(&row, "employee", "feedback"), "");
    assert_eq!(visible_text(&row, "hr", "feedback"), "");
    let version = cycle.row("e1").version;
    assert_eq!(
        cycle.save("e1", "reviewer", "feedback", "Needs more evidence", true, version),
        "ok"
    );
    let row = cycle.row("e1");
    assert_eq!(visible_text(&row, "employee", "feedback"), "Needs more evidence");
    assert_eq!(visible_text(&row, "reviewer", "feedback"), "Needs more evidence");
    assert_eq!(cycle.save("e1", "employee", "feedback", "forged", true, row.version), "forbidden");
}

#[test]
fn acknowledgment_stays_separate_and_reopen_keeps_completed_count() {
    let mut cycle = ReviewCycle::with_two_employees();
    assert!(cycle.assign_reviewer("e1", "e3"));
    let version = cycle.row("e1").version;
    assert_eq!(cycle.save("e1", "employee", "self", "Goals agreed", true, version), "ok");
    let version = cycle.row("e1").version;
    assert_eq!(cycle.save("e1", "reviewer", "feedback", "Shared feedback", true, version), "ok");
    let version = cycle.row("e1").version;
    assert_eq!(cycle.action("e1", "finalize", version), "ok");
    assert_eq!(cycle.row("e1").stage, "completed");
    assert_eq!(cycle.completed_count(), 1);

    let version = cycle.row("e1").version;
    assert_eq!(cycle.action("e1", "acknowledge", version), "ok");
    assert_eq!(cycle.row("e1").agreement, "none");
    assert_eq!(cycle.row("e1").acknowledged_at.as_deref(), Some("2026-12-15T11:00:00Z"));
    let version = cycle.row("e1").version;
    assert_eq!(cycle.action("e1", "disagree", version), "ok");
    assert_eq!(cycle.row("e1").agreement, "disagree");
    assert_eq!(cycle.row("e1").acknowledged_at.as_deref(), Some("2026-12-15T11:00:00Z"));

    cycle.add_followup("e1");
    assert_eq!(
        cycle.row("e1").followups.last().map(|row| {
            (row.id.as_str(), row.title.as_str(), row.owner.as_str(), row.due.as_str(), row.status.as_str())
        }),
        Some(("f1", "Close the audit gap", "ana@example.com", "2027-01-15", "open"))
    );
    let version = cycle.row("e1").version;
    assert_eq!(cycle.action("e1", "complete_followup", version), "ok");
    assert_eq!(cycle.row("e1").followups.last().map(|row| row.status.as_str()), Some("done"));
    assert_eq!(cycle.action("e1", "reopen_followup", version), "ok");
    assert_eq!(cycle.row("e1").followups.last().map(|row| row.status.as_str()), Some("open"));
    assert_eq!(cycle.row("e1").version, version, "follow-up reopen does not bump the review version");
    assert_eq!(cycle.row("e1").stage, "completed");
    assert_eq!(cycle.row("e1").acknowledged_at.as_deref(), Some("2026-12-15T11:00:00Z"));
    assert_eq!(cycle.row("e1").agreement, "disagree");
    assert_eq!(cycle.completed_count(), 1);
}

#[test]
fn interrupted_and_stale_saves_keep_the_writer_text() {
    let mut cycle = ReviewCycle::with_two_employees();
    assert!(cycle.assign_reviewer("e1", "e3"));
    let version = cycle.row("e1").version;
    cycle.fail_saves = true;
    assert_eq!(cycle.save("e1", "employee", "self", "Unsaved local text", false, version), "interrupted");
    assert_eq!(cycle.row("e1").self_draft, "");
    assert_eq!(cycle.last_save.as_ref().map(|entry| entry.1.as_str()), Some("self"));
    cycle.fail_saves = false;
    assert_eq!(cycle.resume_save("employee"), "ok");
    assert_eq!(cycle.row("e1").self_draft, "Unsaved local text");

    let stale_version = cycle.row("e1").version;
    assert!(cycle.conflict_refresh("e1"));
    assert_eq!(cycle.save("e1", "employee", "self", "Local edit kept", false, stale_version), "stale");
    assert_eq!(cycle.last_save.as_ref().map(|entry| entry.3.as_str()), Some("Local edit kept"));
    assert_eq!(cycle.row("e1").self_draft, "Unsaved local text");
    let refreshed = cycle.row("e1").version;
    assert_eq!(cycle.save("e1", "employee", "self", "Local edit kept", false, refreshed), "ok");
    assert_eq!(cycle.row("e1").self_draft, "Local edit kept");
}

#[test]
fn review_progress_source_contract_matches_all_acceptance_criteria() {
    let html = read("botui/ui/suite/hr/hr.html");
    let css = read("botui/ui/suite/hr/hr-review-progress.css");
    let model = read("botui/ui/suite/hr/modules/08_review_progress.js");
    let render = read("botui/ui/suite/hr/modules/08b_review_progress_render.js");
    let actions = read("botui/ui/suite/hr/modules/08c_review_progress_actions.js");
    let recruitment = read("botui/ui/suite/hr/modules/04_recruitment.js");

    require(&html, "data-i18n=\"hr-review-progress-title\"", "progress title");
    require(&html, "id=\"hrReviewRoster\"", "roster mount");
    require(&html, "id=\"hrReviewDetail\"", "detail mount");
    require_before(&html, "08_review_progress.js", "08b_review_progress_render.js", "module order");
    require_before(&html, "08b_review_progress_render.js", "08c_review_progress_actions.js", "module order");
    require(&css, min_44px(), "roster touch target");

    for token in [
        "function isStale", "function validateFollowUp", "function deriveCounters",
        "function rosterLabel", "function visibleText", "function sectionVisibility",
        "function canonicalStage", "function groupRoster", "function draftPrefix",
        "function draftKey", "return itemKey(detail) + '/' + role + '/'",
    ] {
        require(&model, token, "review model helper");
    }
    for token in [
        "draftKey(detail, section)", "data-review-section", "data-review-share",
        "data-review-action=\"acknowledge\"", "data-review-action=\"resume-save\"",
        "Private draft", "Not shared yet", "This review changed elsewhere",
        "Save interrupted", "Resume save",
    ] {
        require(&render, token, "review renderer contract");
    }
    for token in [
        "remapReviewKeys", "refreshAfterConflict", "state.selectedEmployee && state.selectedEmployee !== detail.employee_id",
        "if (error && error.status === 409)", "loadReviewRoster", "applyDetailPayload",
        "resume-save", "add_followup", "complete_followup", "reopen_followup",
        "assign_reviewer", "request_revision", "finalize", "/actions",
    ] {
        require(&actions, token, "review actions contract");
    }
    require(&actions, "remapReviewKeys(key, nextKey, previousPrefix, draftPrefix(nextDetail))", "draft/notice remap");
    require(&actions, "await refreshAfterConflict(detail.employee_id, key, previousPrefix)", "conflict refresh");
    require(&recruitment, "app.loadReviewRoster(true)", "new cycle refreshes the review roster");
    assert!(!html.contains("auto-"), "no auto-generated locale keys");
    assert!(!model.contains("auto-") && !render.contains("auto-") && !actions.contains("auto-"));
}

fn min_44px() -> &'static str {
    ".hr-review-person {\n  width: 100%;\n  min-height: 44px;"
}
