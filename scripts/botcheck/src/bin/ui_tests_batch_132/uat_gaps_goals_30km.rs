use super::goals_uat_model::{
    goals_stub_payload, render_key_results, GoalsFixture, GOALS_MODULES,
};
use super::support::{exists, require_match, require_text, suite};
use serde_json::json;

#[test]
fn uat_gaps_goals_30km_shipped_modules_expose_crud_and_progress_rendering() {
    for module in GOALS_MODULES {
        assert!(
            exists(&format!("botui/ui/suite/{module}")),
            "goal module missing: {module}"
        );
    }
    let state = suite("goals/modules/01_state_utils.js");
    require_text(
        &state,
        "Object.assign(app, { state, t, escapeHtml, formatDate, humanizeText, announce, showNotification });",
        "state/utils exports",
    );
    let shell = suite("goals/modules/02_shell.js");
    require_text(&shell, "function init()", "shell init");
    let objectives = suite("goals/modules/03_objectives.js");
    require_text(
        &objectives,
        "function renderKeyResults(keyResults)",
        "renderKeyResults defined",
    );
    require_text(&objectives, "class=\"kr-progress\"", "kr progress class");
    require_text(
        &objectives,
        "humanizeText(kr.current_value) || \"0\"",
        "current value uses zero fallback",
    );
    require_text(
        &objectives,
        "humanizeText(kr.target_value) || \"100\"",
        "target value uses 100 fallback",
    );
    require_text(
        &objectives,
        "style=\"width: ${((kr.current_value || 0) / (kr.target_value || 100)) * 100}%\"",
        "progress fill width derived from values",
    );
    require_text(&objectives, "renderKeyResults,", "renderKeyResults exported");
    let runs = suite("goals/modules/04_runs.js");
    require_text(&runs, "function startRunsPolling()", "runs module present");
    let crud = suite("goals/modules/05_crud.js");
    require_text(
        &crud,
        "async function createKeyResult(objectiveId, data)",
        "createKeyResult defined",
    );
    require_text(
        &crud,
        "`/api/goals/objectives/${objectiveId}/key-results`",
        "key result POST endpoint",
    );
    require_text(&crud, "method: \"POST\",", "key result uses POST");
    require_text(&crud, "body: JSON.stringify(data),", "key result serializes body");
    require_text(&crud, "createKeyResult,", "createKeyResult exported");
    let boot = suite("goals/modules/06_boot.js");
    require_text(&boot, "window.createObjective = createObjective;", "boot exports globals");
    require_text(&boot, "initPeriodSelector();", "boot initializes period selector");
}

#[test]
fn uat_gaps_goals_30km_fixture_stub_dashboard_payload() {
    let dashboard = goals_stub_payload("/api/goals/dashboard");
    assert_eq!(dashboard["total_objectives"], json!(0));
    assert_eq!(dashboard["total_key_results"], json!(0));
    assert_eq!(dashboard["average_progress"], json!(0));
    assert_eq!(dashboard["at_risk_objectives"], json!(0));
    assert_eq!(goals_stub_payload("/api/goals/objectives"), json!([]));
    assert_eq!(goals_stub_payload("/api/goals/objectives/x/key-results"), json!([]));
}

#[test]
fn uat_gaps_goals_30km_create_key_result_and_render_5_of_30() {
    let mut fixture = GoalsFixture::new();
    fixture.create_key_result(
        "obj-run",
        &json!({
            "title": "Run 30 km per month",
            "target_value": 30,
            "current_value": 0,
        }),
    );
    let post = match fixture.last_post_key_result() {
        Some(request) => request,
        None => {
            assert!(false, "no key-result creation request issued");
            return;
        }
    };
    assert_eq!(
        post.url, "/api/goals/objectives/obj-run/key-results",
        "key result endpoint url"
    );
    assert_eq!(post.body["target_value"], json!(30), "target is not 30");
    assert_eq!(post.body["current_value"], json!(0), "current is not 0");
    assert_eq!(
        post.body["title"],
        json!("Run 30 km per month"),
        "title forwarded"
    );

    let html = render_key_results(&[json!({
        "title": "Run 30 km per month",
        "current_value": 5,
        "target_value": 30,
    })]);
    assert!(
        html.contains("5 / 30"),
        "progress counts missing: {html}"
    );
    require_match(&html, r"width:\s*16\.", "progress bar is not ~16%");
}
