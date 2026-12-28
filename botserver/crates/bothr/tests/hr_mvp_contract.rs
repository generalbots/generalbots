//! Offline #4747 HR MVP contract: recruitment stage progression, actionable
//! performance reviews/goals, workforce surfaces and localized fixtures.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn read(relative: &str) -> String {
    let path = root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn require(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

#[test]
fn recruitment_stage_progression_and_pipeline_are_wired() {
    let routes = read("botserver/crates/bothr/src/routes.rs");
    require(
        &routes,
        "\"/api/hr/recruitment/:id/applications/:application_id/stage\"",
        "application stage route",
    );
    let stage = read("botserver/crates/bothr/src/recruitment_stage.rs");
    require(&stage, "pub(crate) fn can_move", "transition guard");
    require(&stage, "COUNT(*) FILTER (WHERE lower(status) = 'screening')", "measured screening count");
    require(&stage, "COUNT(*) FILTER (WHERE lower(status) = 'interview')", "measured interview count");
    require(&stage, "COUNT(*) FILTER (WHERE lower(status) = 'hired')", "measured hired count");
    let publish = read("botserver/crates/bothr/src/recruitment_publish.rs");
    require(&publish, "pipeline_counts", "pipeline derives from stored applications");
    let candidates = read("botserver/crates/bothr/src/candidates.rs");
    require(&candidates, "Advancing to a vacancy starts the stored application pipeline", "review advance starts application");
    let ui = read("botui/ui/suite/hr/modules/04_recruitment_public.js");
    require(&ui, "data-hr-app-stage", "stage action buttons");
    require(&ui, "updateApplicationStage", "stage action handler");
    require(&ui, "loadVacancyApplications(vacancyId, modal || document)", "stage action refreshes modal");
}

#[test]
fn performance_reviews_ratings_and_goals_are_actionable() {
    let routes = read("botserver/crates/bothr/src/routes.rs");
    require(&routes, "\"/api/hr/goals\"", "goals route");
    require(&routes, "\"/api/hr/goals/:id\"", "goal update route");
    let goals = read("botserver/crates/bothr/src/goals.rs");
    require(&goals, "pub async fn create_goal", "goal create");
    require(&goals, "pub async fn update_goal", "goal update");
    require(&goals, "Goal completion must be between 0 and 100.", "goal completion validation");
    let detail = read("botserver/crates/bothr/src/review_progress_detail.rs");
    require(&detail, "can_manage_review", "HR review management capability");
    require(&detail, "self_rating, p.manager_rating", "ratings in review detail");
    let save = read("botserver/crates/bothr/src/review_progress_save.rs");
    require(&save, "self_rating = CASE WHEN $9 THEN $10 ELSE self_rating END", "self rating save");
    require(&save, "Rating must be between 1 and 5.", "rating validation");
    let render = read("botui/ui/suite/hr/modules/08b_review_progress_render.js");
    require(&render, "data-review-rating", "rating control");
    require(&render, "viewer.can_manage_review", "HR feedback editor");
    let perf = read("botui/ui/suite/hr/modules/05_attendance_perf.js");
    require(&perf, "data-goal-save", "goal save action");
    require(&perf, "async function addGoal", "goal create action");
}

#[test]
fn workforce_attendance_time_off_and_onboarding_are_surfaced() {
    let routes = read("botserver/crates/bothr/src/routes.rs");
    require(&routes, "\"/api/hr/time-off\"", "time-off route");
    require(&routes, "\"/api/hr/onboarding\"", "onboarding route");
    let workforce = read("botserver/crates/bothr/src/workforce.rs");
    require(&workforce, "pub async fn list_time_off", "time-off list handler");
    require(&workforce, "pub async fn update_onboarding", "onboarding update handler");
    let handlers = read("botserver/crates/bothr/src/handlers.rs");
    require(&handlers, "COALESCE(e.name, '') AS employee", "attendance joins employee");
    require(&handlers, "($2::date IS NULL OR a.date = $2::date)", "attendance date filter");
    let html = read("botui/ui/suite/hr/hr.html");
    require(&html, "id=\"hrAttendanceDate\"", "attendance date control");
    require(&html, "id=\"hrTimeOffList\"", "time-off list");
    require(&html, "id=\"hrOnboardingList\"", "onboarding list");
    let perf = read("botui/ui/suite/hr/modules/05_attendance_perf.js");
    require(&perf, "async function loadTimeOff", "time-off loader");
    require(&perf, "async function loadOnboarding", "onboarding loader");
}

#[test]
fn internal_hr_api_is_authorized_without_gating_public_careers() {
    let routes = read("botserver/crates/bothr/src/routes.rs");
    require(&routes, "let api = Router::<S>::new()", "internal HR route group");
    require(
        &routes,
        ".route_layer(axum::middleware::from_fn(crate::access::require_hr_access))",
        "HR authorization middleware",
    );
    let api_end = routes
        .find(".route_layer(axum::middleware::from_fn(crate::access::require_hr_access))")
        .expect("HR API middleware should be wired");
    let public_start = routes
        .find(".route(\"/careers/sitemap.xml\"")
        .expect("public careers routes should remain mounted");
    assert!(
        api_end < public_start,
        "public careers routes must be outside the internal HR middleware group"
    );
}

#[test]
fn employee_profile_uses_directory_access_and_redacts_private_fields() {
    let access = read("botserver/crates/bothr/src/access.rs");
    require(
        &access,
        "if employee_detail && (method == Method::GET || method == Method::HEAD)",
        "employee profile directory access",
    );
    let employees = read("botserver/crates/bothr/src/employees.rs");
    require(
        &employees,
        "authorize_directory(&user)?",
        "employee profile authorization",
    );
    require(
        &employees,
        "if can_manage(&user)",
        "admin-only private profile fields",
    );
    require(
        &employees,
        "employment_type\n             FROM hr_employees",
        "redacted directory profile query",
    );
}

#[test]
fn performance_review_uses_the_canonical_reviews_route() {
    let routes = read("botserver/crates/bothr/src/routes.rs");
    require(&routes, "\"/api/hr/reviews\"", "performance review roster route");
    require(
        &routes,
        "\"/api/hr/reviews/:employee_id\"",
        "performance review detail route",
    );
    let ui = read("botui/ui/suite/hr/modules/08c_review_progress_actions.js");
    require(&ui, "fetchApi('/reviews')", "canonical review roster client path");
    require(&ui, "fetchApi('/reviews/'", "canonical review detail client path");
    assert!(
        !ui.contains("/performance/reviews"),
        "HR UI must not call the undefined /performance/reviews path"
    );
}

#[test]
fn recruitment_queue_is_an_hr_admin_surface() {
    let access = read("botserver/crates/bothr/src/access.rs");
    require(
        &access,
        "(Method::GET, \"/api/hr/candidates\")",
        "candidate queue authorization coverage",
    );
    require(
        &access,
        "Err(StatusCode::FORBIDDEN)",
        "unauthorized HR queue rejection",
    );
    let routes = read("botserver/crates/bothr/src/routes.rs");
    require(
        &routes,
        ".route(\"/api/hr/candidates\", get(candidates::list_candidate_reviews))",
        "candidate queue route",
    );
}

#[test]
fn deterministic_fixture_and_localized_catalogs_exist() {
    let fixture = read("botserver/crates/bothr/src/fixture.rs");
    require(&fixture, "pub fn seed_sample_fixture", "fixture entry point");
    require(&fixture, "ensure_review_schema_on", "fixture initializes HR schema");
    require(&fixture, "Sample Review Cycle", "fixture review cycle");
    let rows = read("botserver/crates/bothr/src/fixture_rows.rs");
    for needle in [
        "Sample time-off request",
        "Sample Health Plan",
        "Complete onboarding checklist",
    ] {
        require(&rows, needle, "fixture data");
    }
    let catalog = read("botlib/locales/en/hr-actions.ftl");
    for key in [
        "hr-application-stage-screening",
        "hr-application-stage-updated",
        "hr-goal-save-failed",
        "hr-review-rating",
        "hr-time-off-title",
        "hr-onboarding-title",
    ] {
        require(&catalog, &format!("{key} = "), "en HR action key");
    }
    for locale in LOCALES {
        let text = read(&format!("botlib/locales/{locale}/hr-actions.ftl"));
        require(&text, "hr-goal-add = ", &format!("{locale} hr-goal-add"));
        require(&text, "hr-application-advance-to = ", &format!("{locale} stage advance"));
        assert!(!text.contains("auto-"), "{locale} must not use auto-* keys");
    }
}
