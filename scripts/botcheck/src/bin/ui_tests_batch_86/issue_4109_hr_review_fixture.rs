use super::support::{locale_catalog, require_match, require_text, read, LOCALES};
use serde_json::{json, Value};

const REVIEW_KEYS: &[&str] = &[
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

#[derive(Clone, Debug)]
struct Employee {
    id: &'static str,
    name: &'static str,
    email: &'static str,
    in_roster: bool,
}

fn employees() -> Vec<Employee> {
    vec![
        Employee { id: "e1", name: "Alex Kim", email: "ana@example.com", in_roster: true },
        Employee { id: "e2", name: "Alex Kim", email: "bia@example.com", in_roster: true },
        Employee { id: "e3", name: "Casey Reviewer", email: "casey@example.com", in_roster: false },
    ]
}

#[derive(Clone, Debug)]
struct Participant {
    id: String,
    stage: String,
    self_draft: String,
    self_shared: String,
    feedback_draft: String,
    feedback_shared: String,
    version: i64,
    reviewer_id: String,
    acknowledged_at: Option<&'static str>,
    agreement: String,
    revision_requested_at: Option<&'static str>,
    followups: Vec<(String, String, String, String, String)>,
}

impl Participant {
    fn new(id: &str) -> Self {
        Self {
            id: format!("p-{id}"),
            stage: "self_assessment".to_string(),
            self_draft: String::new(),
            self_shared: String::new(),
            feedback_draft: String::new(),
            feedback_shared: String::new(),
            version: 0,
            reviewer_id: "e3".to_string(),
            acknowledged_at: None,
            agreement: "none".to_string(),
            revision_requested_at: None,
            followups: Vec::new(),
        }
    }
}

fn find_emp<'a>(list: &'a [Employee], id: &str) -> Option<&'a Employee> {
    list.iter().find(|employee| employee.id == id)
}

fn role_of(employee: &Employee, row: &Participant, actor: &str, list: &[Employee]) -> &'static str {
    if actor == employee.email {
        return "employee";
    }
    if let Some(reviewer) = find_emp(list, &row.reviewer_id) {
        if actor == reviewer.email {
            return "reviewer";
        }
    }
    "hr"
}

fn detail(employee: &Employee, row: &Participant, actor: &str, list: &[Employee]) -> Value {
    let role = role_of(employee, row, actor, list);
    let is_employee = role == "employee";
    let is_reviewer = role == "reviewer";
    let reviewer = find_emp(list, &row.reviewer_id);
    json!({
        "id": row.id,
        "employee_id": employee.id,
        "employee_name": employee.name,
        "employee_email": employee.email,
        "reviewer_id": row.reviewer_id,
        "reviewer_name": reviewer.map(|r| r.name),
        "reviewer_email": reviewer.map(|r| r.email),
        "stage": row.stage,
        "next_actor": if row.stage == "completed" { Value::Null } else if row.stage == "manager_review" { json!("reviewer") } else { json!("employee") },
        "version": row.version,
        "agreement": row.agreement,
        "acknowledged_at": row.acknowledged_at,
        "revision_requested_at": row.revision_requested_at,
        "self_shared_at": if row.self_shared.is_empty() { Value::Null } else { json!("2026-12-01T10:00:00Z") },
        "feedback_shared_at": if row.feedback_shared.is_empty() { Value::Null } else { json!("2026-12-02T10:00:00Z") },
        "private": {
            "self_draft": if is_employee { row.self_draft.clone() } else { String::new() },
            "feedback_draft": if is_reviewer { row.feedback_draft.clone() } else { String::new() },
            "visibility": "owner_and_reviewer",
        },
        "shared": { "self": row.self_shared, "feedback": row.feedback_shared },
        "viewer": {
            "email": actor,
            "role": role,
            "can_edit_self": is_employee,
            "can_edit_feedback": is_reviewer,
            "can_acknowledge": is_employee && row.stage == "completed",
            "can_finalize": is_reviewer,
            "can_assign_reviewer": is_reviewer || role == "hr",
            "can_add_followup": is_employee || is_reviewer,
        },
    })
}

fn save_response(
    employee: &Employee,
    row: &mut Participant,
    actor: &str,
    list: &[Employee],
    body: &Value,
) -> (u16, Value) {
    let version = body.get("version").and_then(|v| v.as_i64()).unwrap_or(0);
    if version != row.version {
        return (409, json!({ "code": "stale" }));
    }
    let role = role_of(employee, row, actor, list);
    let section = body.get("section").and_then(|v| v.as_str()).unwrap_or("");
    if (section == "self" && role != "employee") || (section == "feedback" && role != "reviewer") {
        return (403, json!({}));
    }
    let text = body.get("text").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let share = body.get("share").and_then(|v| v.as_bool()).unwrap_or(false);
    if section == "self" {
        row.self_draft = text.clone();
        if share {
            row.self_shared = text;
            if row.stage == "self_assessment" || row.stage == "revision_requested" {
                row.stage = "manager_review".to_string();
            }
        }
    } else {
        row.feedback_draft = text.clone();
        if share {
            row.feedback_shared = text;
        }
    }
    row.version += 1;
    (200, json!({ "item": detail(employee, row, actor, list) }))
}

fn action_response(
    employee: &Employee,
    row: &mut Participant,
    actor: &str,
    list: &[Employee],
    body: &Value,
) -> (u16, Value) {
    let action = body.get("action").and_then(|v| v.as_str()).unwrap_or("");
    let gated = ["acknowledge", "agree", "disagree", "request_revision", "finalize", "assign_reviewer"];
    if gated.contains(&action) {
        let version = body.get("version").and_then(|v| v.as_i64()).unwrap_or(-1);
        if version != row.version {
            return (409, json!({ "code": "stale" }));
        }
    }
    match action {
        "acknowledge" => row.acknowledged_at = Some("2026-12-15T11:00:00Z"),
        "agree" | "disagree" => {
            row.agreement = body.get("agreement").and_then(|v| v.as_str()).unwrap_or("none").to_string();
        }
        "request_revision" => {
            row.stage = "revision_requested".to_string();
            row.revision_requested_at = Some("2026-12-10T09:00:00Z");
        }
        "finalize" => row.stage = "completed".to_string(),
        "assign_reviewer" => {
            row.reviewer_id = body.get("reviewer_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        }
        "add_followup" => {
            let next = row.followups.len() + 1;
            row.followups.push((
                format!("f{next}"),
                body.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                body.get("owner_email").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                body.get("due_date").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                "open".to_string(),
            ));
        }
        "complete_followup" | "reopen_followup" => {
            let id = body.get("followup_id").and_then(|v| v.as_str()).unwrap_or("");
            if let Some(found) = row.followups.iter_mut().find(|f| f.0 == id) {
                found.4 = if action == "complete_followup" { "done" } else { "open" }.to_string();
            }
        }
        _ => {}
    }
    if gated.contains(&action) {
        row.version += 1;
    }
    (200, json!({ "item": detail(employee, row, actor, list) }))
}

fn roster(list: &[Employee], rows: &std::collections::BTreeMap<String, Participant>, actor: &str) -> Value {
    let mut items = Vec::new();
    for employee in list.iter().filter(|e| e.in_roster) {
        let row = rows.get(employee.id).cloned().unwrap_or_else(|| Participant::new(employee.id));
        let mut item = detail(employee, &row, actor, list);
        item["open_followups"] = json!(row.followups.iter().filter(|f| f.4 == "open").count());
        items.push(item);
    }
    json!({ "cycle": { "id": "c1" }, "viewer": { "email": actor }, "items": items })
}

#[test]
fn issue_4109_fixture_contract_and_hr_review_contract_model() {
    let fixture = read("botui/ui/suite/tests/lib/issue_4109_hr_review_fixture.js");
    let modules = [
        "botui/ui/suite/hr/modules/01_state_utils.js",
        "botui/ui/suite/hr/modules/08_review_progress.js",
        "botui/ui/suite/hr/modules/08b_review_progress_render.js",
        "botui/ui/suite/hr/modules/08c_review_progress_actions.js",
    ];
    let sources: Vec<String> = modules.iter().map(|m| read(m)).collect();
    let utils = &sources[0];
    let progress = &sources[1];
    let render = &sources[2];
    let actions = &sources[3];
    let html = read("botui/ui/suite/hr/hr.html");
    let css = read("botui/ui/suite/hr/hr-review-progress.css");

    require_text(&fixture, "const { createDocument } = require(path.join(FIXTURE_ROOT, \"botui/tests/lib/mini_dom.js\"));", "fixture mini-DOM");
    require_text(&fixture, "function makeHr(ROOT)", "fixture factory");
    require_text(&fixture, "module.exports = { makeHr: makeHr, flush: flush };", "fixture exports");
    for module in [
        "hr/modules/01_state_utils.js",
        "hr/modules/08_review_progress.js",
        "hr/modules/08b_review_progress_render.js",
        "hr/modules/08c_review_progress_actions.js",
    ] {
        require_text(&fixture, &format!("loadModule(sandbox, \"{module}\");"), "fixture module load");
    }
    require_text(&fixture, "if (pathname === \"/api/hr/reviews\" && method === \"GET\") {", "fixture roster route");
    require_text(&fixture, "const match = /^\\/api\\/hr\\/reviews\\/([^/]+)(\\/actions)?$/.exec(pathname);", "fixture detail/action route");
    require_text(&fixture, "if ((body.version || 0) !== row.version) return response(409, { code: \"stale\" });", "fixture stale guard");
    require_text(&fixture, "(body.section === \"self\" && role !== \"employee\")", "fixture self role guard");
    require_text(&fixture, "(body.section === \"feedback\" && role !== \"reviewer\")", "fixture feedback role guard");
    require_text(&fixture, "employees.filter((employee) => employee.inRoster !== false)", "fixture roster excludes non-roster reviewers");
    require_text(&fixture, "can_acknowledge: isEmployee && stage === \"completed\"", "fixture acknowledgement gate");
    require_text(&fixture, "can_finalize: isReviewer", "fixture finalize gate");

    require_text(utils, "const API_BASE = '/api/hr';", "state utils API base");
    require_text(utils, "function fetchApi(url, options)", "state utils fetch helper");
    require_text(progress, "function deriveCounters(items)", "derive counters");
    require_text(progress, "function groupRoster(items)", "group roster");
    require_text(progress, "function rosterLabel(item, items)", "disambiguate duplicate names");
    require_text(progress, "return duplicate && id ? name + ' · ' + id.slice(0, 8) : name;", "id suffix");
    require_text(progress, "function visibleText(detail, role, section)", "role scoped drafts");
    require_text(progress, "function isStale(localVersion, serverVersion)", "stale version helper");
    require_text(progress, "return Number(localVersion) !== Number(serverVersion);", "stale comparison");
    require_text(progress, "function validateFollowUp(followUp)", "follow-up validation");
    require_text(progress, "if (!title || !owner) return { ok: false, key: 'hr-review-followup-required' };", "follow-up required fields");
    require_text(progress, "return { ok: true, value: { title: title, owner_email: owner, due_date: due } };", "follow-up payload");
    require_text(render, "This review changed elsewhere. Your text is kept.", "stale notice copy");
    require_text(render, "data-review-section", "review section markup");
    require_text(render, "data-review-action=\"acknowledge\"", "acknowledge action");
    require_text(render, "data-review-action=\"request-revision\"", "revision action");
    require_text(render, "data-review-action=\"resume-save\"", "resume action");
    require_text(actions, "validateFollowUp(followUpPayload())", "actions validate follow-up");
    require_text(actions, "loadReviewRoster(true)", "roster retry");
    require_text(&html, "data-i18n=\"hr-review-progress-title\"", "progress panel title");
    require_text(&html, "id=\"hrReviewRoster\"", "roster host");
    require_text(&html, "id=\"hrReviewDetail\"", "detail host");
    require_text(&html, "08_review_progress.js", "module load");
    require_text(&html, "08b_review_progress_render.js", "render module load");
    require_text(&html, "08c_review_progress_actions.js", "actions module load");
    require_match(&html, r#"id="hrReviewCount"[^>]*role="status"[^>]*aria-live="polite""#, "count live region");
    require_match(&html, r#"id="hrReviewStatus"[^>]*role="status"[^>]*aria-live="polite""#, "status live region");
    require_match(&css, r"\.hr-review-person\s*\{[^}]*min-height:\s*44px", "44px roster cards");
    require_match(&css, r"@media \(max-width: 900px\)[\s\S]*?\.hr-review-layout\s*\{\s*grid-template-columns:\s*1fr", "narrow single column");

    for key in REVIEW_KEYS {
        for locale in LOCALES {
            let catalog = locale_catalog(locale, "ui-apps-runtime.ftl");
            require_match(&catalog, &format!("(?m)^{key} = "), &format!("{locale} catalog {key}"));
        }
    }

    let list = employees();
    let mut rows = std::collections::BTreeMap::new();
    let ana = "ana@example.com";
    let casey = "casey@example.com";
    let hr_actor = "hr@example.com";

    let initial = roster(&list, &rows, ana);
    assert_eq!(initial["items"].as_array().map(|a| a.len()), Some(2), "one row per employee");
    let names: Vec<String> = initial["items"].as_array().map(|a| a.iter().map(|i| i["employee_name"].as_str().unwrap_or("").to_string()).collect()).unwrap_or_default();
    assert_eq!(names, ["Alex Kim", "Alex Kim"]);
    assert_eq!(initial["items"][0]["employee_id"], "e1");
    assert_eq!(initial["items"][1]["employee_id"], "e2");

    rows.insert("e1".to_string(), Participant::new("e1"));
    let e1 = list[0].clone();
    let mut e1_row = Participant::new("e1");
    let row = &mut e1_row;
    let state = detail(&e1, row, ana, &list);
    assert_eq!(state["viewer"]["role"], "employee");
    assert_eq!(state["viewer"]["can_edit_self"], true);
    assert_eq!(state["viewer"]["can_acknowledge"], false);
    assert_eq!(state["private"]["self_draft"], "");

    // Private draft saved without sharing stays private from the reviewer.
    let (status, _) = save_response(&e1, row, ana, &list, &json!({ "section": "self", "text": "Draft A", "share": false, "version": 0 }));
    assert_eq!(status, 200);
    assert_eq!(row.version, 1);
    assert_eq!(row.stage, "self_assessment");
    let manager_view = detail(&e1, row, casey, &list);
    assert_eq!(manager_view["private"]["self_draft"], "");
    assert_eq!(manager_view["shared"]["self"], "");
    assert_eq!(manager_view["viewer"]["can_edit_feedback"], true);

    // Explicit sharing promotes to manager review.
    let (status, _) = save_response(&e1, row, ana, &list, &json!({ "section": "self", "text": "Goals agreed", "share": true, "version": 1 }));
    assert_eq!(status, 200);
    assert_eq!(row.stage, "manager_review");
    assert_eq!(row.self_shared, "Goals agreed");

    // Stale save is rejected and local text can be kept by caller.
    let stale = save_response(&e1, row, ana, &list, &json!({ "section": "self", "text": "Local edit kept", "share": false, "version": 1 }));
    assert_eq!(stale.0, 409);
    assert_eq!(stale.1["code"], "stale");
    assert_eq!(row.self_draft, "Draft A");

    // Wrong role cannot save the other section.
    let forbidden = save_response(&e1, row, ana, &list, &json!({ "section": "feedback", "text": "x", "share": false, "version": 2 }));
    assert_eq!(forbidden.0, 403);
    let (status, _) = save_response(&e1, row, casey, &list, &json!({ "section": "feedback", "text": "Needs more evidence", "share": true, "version": 2 }));
    assert_eq!(status, 200);
    assert_eq!(row.feedback_shared, "Needs more evidence");
    assert_eq!(row.stage, "manager_review");

    let (status, _) = action_response(&e1, row, casey, &list, &json!({ "action": "request_revision", "version": row.version }));
    assert_eq!(status, 200);
    assert_eq!(row.stage, "revision_requested");
    let resubmit = save_response(&e1, row, ana, &list, &json!({ "section": "self", "text": "Added the missing evidence", "share": true, "version": row.version }));
    assert_eq!(resubmit.0, 200);
    assert_eq!(row.stage, "manager_review");

    let stale_action = action_response(&e1, row, casey, &list, &json!({ "action": "finalize", "version": row.version - 1 }));
    assert_eq!(stale_action.0, 409);
    let (status, _) = action_response(&e1, row, casey, &list, &json!({ "action": "finalize", "version": row.version }));
    assert_eq!(status, 200);
    assert_eq!(row.stage, "completed");

    // Acknowledgment and agreement stay separate.
    let ack_version = row.version;
    let (_, ack) = action_response(&e1, row, ana, &list, &json!({ "action": "acknowledge", "version": ack_version }));
    assert_eq!(ack["item"]["viewer"]["role"], "employee");
    assert_eq!(row.agreement, "none");
    assert_eq!(row.acknowledged_at, Some("2026-12-15T11:00:00Z"));
    let (_, _) = action_response(&e1, row, ana, &list, &json!({ "action": "disagree", "agreement": "disagree", "version": row.version }));
    assert_eq!(row.agreement, "disagree");
    assert_eq!(row.acknowledged_at, Some("2026-12-15T11:00:00Z"));

    // Follow-ups add/complete/reopen without rewriting the completed review.
    let review_version = row.version;
    let (status, _) = action_response(&e1, row, casey, &list, &json!({
        "action": "add_followup", "title": "Close the audit gap", "owner_email": "ana@example.com", "due_date": "2027-01-15"
    }));
    assert_eq!(status, 200);
    assert_eq!(row.followups.len(), 1);
    assert_eq!(row.followups[0].1, "Close the audit gap");
    let follow_id = row.followups[0].0.clone();
    let (_, _) = action_response(&e1, row, casey, &list, &json!({ "action": "complete_followup", "followup_id": follow_id }));
    assert_eq!(row.followups[0].4, "done");
    let (_, _) = action_response(&e1, row, casey, &list, &json!({ "action": "reopen_followup", "followup_id": follow_id }));
    assert_eq!(row.followups[0].4, "open");
    assert_eq!(row.version, review_version);
    assert_eq!(row.stage, "completed");

    rows.insert("e1".to_string(), e1_row);
    // Reviewer change through HR records employee id.
    rows.insert("e2".to_string(), Participant::new("e2"));
    let e2 = list[1].clone();
    if let Some(e2_row) = rows.get_mut("e2") {
        let (status, _) = action_response(&e2, e2_row, hr_actor, &list, &json!({
            "action": "assign_reviewer", "reviewer_id": "e1", "version": e2_row.version
        }));
        assert_eq!(status, 200);
        assert_eq!(e2_row.reviewer_id, "e1");
        assert_eq!(detail(&e2, e2_row, ana, &list)["viewer"]["role"], "reviewer");
    }
    let final_roster = roster(&list, &rows, ana);
    assert_eq!(final_roster["items"].as_array().map(|a| a.len()), Some(2));
}
