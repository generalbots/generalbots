//! Offline Rust botcheck backend/i18n contract for #4307 — HR review progress
//! and private feedback. Source-only: no Node, Python, server or browser.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

const REVIEW_KEYS: [&str; 55] = [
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

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(relative: &str) -> String {
    let path = root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn require(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

#[test]
fn review_progress_backend_enforces_privacy_and_counts() {
    let routes = read("botserver/crates/bothr/src/routes.rs");
    require(&routes, "\"/api/hr/reviews\"", "roster route");
    require(&routes, "get(crate::review_progress_detail::get_review)", "detail route");
    require(&routes, "post(crate::review_progress_save::save_review)", "save route");
    require(&routes, "\"/api/hr/reviews/:employee_id/actions\"", "actions route");

    let detail = read("botserver/crates/bothr/src/review_progress_detail.rs");
    require(&detail, "let is_employee = !actor.is_empty()", "employee role from actor");
    require(&detail, "let is_reviewer = !actor.is_empty()", "reviewer role from actor");
    require(
        &detail,
        "\"self_draft\": if is_employee { row.self_draft } else { String::new() }",
        "private self draft only employee",
    );
    require(
        &detail,
        "\"feedback_draft\": if is_reviewer { row.feedback_draft } else { String::new() }",
        "private feedback only reviewer",
    );
    require(
        &detail,
        "item.visibility == \"shared\" || role == \"reviewer\"",
        "private evidence only reviewer",
    );
    require(&detail, "\"can_edit_feedback\": is_reviewer", "only reviewer edits feedback");
    require(
        &detail,
        "\"can_acknowledge\": is_employee && stage == \"completed\"",
        "acknowledge gate",
    );

    let save = read("botserver/crates/bothr/src/review_progress_save.rs");
    require(&save, "if section != \"self\" && section != \"feedback\"", "valid sections");
    require(
        &save,
        "Only the employee edits their input; only the reviewer edits feedback.",
        "role guard",
    );
    require(
        &save,
        "if current.get(\"version\").and_then(|value| value.as_i64()).unwrap_or(0) != expected",
        "version guard",
    );
    require(&save, "return Err(stale());", "stale conflict");
    require(
        &save,
        "self_shared = CASE WHEN $2 THEN $1 ELSE self_shared END",
        "explicit self sharing",
    );
    require(
        &save,
        "feedback_shared = CASE WHEN $2 THEN $1 ELSE feedback_shared END",
        "explicit feedback sharing",
    );

    let actions = read("botserver/crates/bothr/src/review_progress_actions.rs");
    require(
        &actions,
        "acknowledged_at = COALESCE(acknowledged_at, $1)",
        "acknowledgment keeps first timestamp",
    );
    require(
        &actions,
        "UPDATE hr_review_participants SET agreement = $1,",
        "agreement is a separate write",
    );
    require(&actions, "stage = 'revision_requested'", "revision request stage");
    require(&actions, "stage = 'completed'", "finalize stage");
    require(
        &actions,
        "UPDATE hr_review_cycles c SET completed = (",
        "finalize refreshes cycle count",
    );
    require(&actions, "AND p.stage = 'completed'", "cycle count comes from the roster");
    require(
        &actions,
        "UPDATE hr_review_followups SET status = $1",
        "follow-up reopen touches only follow-up status",
    );
    require(
        &actions,
        "if action == \"complete_followup\" { \"done\" } else { \"open\" }",
        "reopen sets open",
    );
    require(
        &actions,
        "ON CONFLICT (branch_id, cycle_id, employee_id) DO UPDATE SET",
        "reviewer assignment creates a fresh participant row",
    );
    require(
        &actions,
        "WHERE hr_review_participants.version = $6",
        "reviewer assignment keeps version guard",
    );
    assert!(
        !actions.contains("SET stage = 'complete_followup'"),
        "follow-up status never rewrites stage"
    );

    let handlers = read("botserver/crates/bothr/src/handlers.rs");
    require(&handlers, "status IN ('active', 'on_leave')", "cycle total matches the roster");
}

#[test]
fn review_cycle_route_modal_and_tenant_wiring_are_explicit() {
    let html = read("botui/ui/suite/hr/hr.html");
    require(
        &html,
        "<script src=\"/suite/js/gb-modal.js?v=5\"></script>",
        "HR loads the shared dialog",
    );
    require(&html, "04_recruitment.js?v=6", "recruitment cache bust");
    let modal_at = html.find("gb-modal.js").expect("gb-modal script");
    let hr_modules_at = html.find("01_state_utils.js").expect("HR module scripts");
    assert!(modal_at < hr_modules_at, "GBModal precedes HR module scripts");

    let recruitment = read("botui/ui/suite/hr/modules/04_recruitment.js");
    require(&recruitment, "function promptUser(message, defaultValue, failure, onOk)", "guarded modal helper");
    require(
        &recruitment,
        "if (!window.GBModal || typeof window.GBModal.prompt !== 'function')",
        "GBModal availability check",
    );
    require(
        &recruitment,
        "return window.GBModal.prompt(message, defaultValue, onOk);",
        "shared GBModal prompt",
    );
    require(
        &recruitment,
        "promptUser(reviewCyclePromptLabel(), draft.name, reviewCycleStartFailedMessage(), async function (name)",
        "start review uses the guarded prompt",
    );
    assert!(!recruitment.contains("GBModal.prompt(reviewCyclePromptLabel()"), "no bare GBModal global");
    require(&recruitment, "fetchApi('/review-cycles', { method: 'POST'", "review cycle POST");
    require(
        &recruitment,
        "promptUser('Course name:', '', 'Failed to add course', function (course)",
        "course prompt uses the shared dialog",
    );

    let routes = read("botserver/crates/bothr/src/routes.rs");
    require(&routes, "\"/api/hr/review-cycles\"", "review cycles path");
    require(
        &routes,
        "get(handlers::list_review_cycles).post(handlers::start_review_cycle)",
        "review cycles GET and POST wiring",
    );
    assert_eq!(
        routes.matches("\"/api/hr/review-cycles\"").count(),
        1,
        "review cycles route is registered once"
    );

    let handlers = read("botserver/crates/bothr/src/handlers.rs");
    let list_start = handlers.find("pub async fn list_review_cycles").expect("list cycle handler");
    let start_at = handlers[list_start..].find("pub async fn start_review_cycle")
        .map(|offset| list_start + offset).expect("start cycle handler");
    let reports_at = handlers[start_at..].find("pub async fn list_reports")
        .map(|offset| start_at + offset).expect("list reports handler");
    let list_handler = &handlers[list_start..start_at];
    let start_handler = &handlers[start_at..reports_at];
    require(list_handler, "let branch = resolve_branch(&headers);", "cycle list branch");
    require(list_handler, "FROM hr_review_cycles WHERE branch_id = $1", "cycle list tenant filter");
    require(list_handler, "\"items\": items", "cycle list items");
    for private in ["feedback_draft", "feedback_shared", "self_draft", "self_shared", "participants"] {
        assert!(!list_handler.contains(private), "cycle list omits private field {private}");
    }
    require(start_handler, "let branch = resolve_branch(&headers);", "cycle start branch");
    require(start_handler, "INSERT INTO hr_review_cycles", "cycle start insert");
    require(
        start_handler,
        "let name = item.get(\"name\").and_then(|v| v.as_str()).unwrap_or(\"Review Cycle\").to_string();",
        "cycle start body parsing",
    );
}

#[test]
fn every_review_locale_key_exists_in_all_ten_catalogs() {
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/ui-apps-runtime.ftl"));
        for key in REVIEW_KEYS {
            require(
                &catalog,
                &format!("{key} = "),
                &format!("{locale} review key"),
            );
        }
        assert!(!catalog.contains("auto-"), "{locale} must not invent auto keys");
    }
}
