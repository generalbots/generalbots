use super::goals_uat_model::{
    goals_stub_payload, render_key_results, GoalsFixture, GOALS_MODULES,
};
use super::support::{exists, require_match, require_text, suite};
use serde_json::json;

#[test]
fn uat_gaps_goals_12books_shipped_modules_support_key_result_crud() {
    for module in GOALS_MODULES {
        assert!(
            exists(&format!("botui/ui/suite/{module}")),
            "goal module missing: {module}"
        );
    }
    let objectives = suite("goals/modules/03_objectives.js");
    require_text(
        &objectives,
        "function renderKeyResults(keyResults)",
        "renderKeyResults defined",
    );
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
}

#[test]
fn uat_gaps_goals_12books_fixture_stub_dashboard_payload() {
    let dashboard = goals_stub_payload("/api/goals/dashboard");
    assert_eq!(dashboard["total_objectives"], json!(0));
    assert_eq!(dashboard["total_key_results"], json!(0));
    assert_eq!(dashboard["average_progress"], json!(0));
    assert_eq!(dashboard["at_risk_objectives"], json!(0));
    assert_eq!(goals_stub_payload("/api/goals/objectives"), json!([]));
}

#[test]
fn uat_gaps_goals_12books_create_key_result_and_render_1_of_12() {
    let mut fixture = GoalsFixture::new();
    fixture.create_key_result(
        "obj-books",
        &json!({
            "title": "Read 12 books this year",
            "target_value": 12,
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
        post.url, "/api/goals/objectives/obj-books/key-results",
        "key result endpoint url"
    );
    assert_eq!(post.body["target_value"], json!(12), "target is not 12");
    assert_eq!(post.body["current_value"], json!(0), "current is not 0");
    assert_eq!(
        post.body["title"],
        json!("Read 12 books this year"),
        "title forwarded"
    );

    let html = render_key_results(&[json!({
        "title": "Read 12 books this year",
        "current_value": 1,
        "target_value": 12,
    })]);
    assert!(
        html.contains("1 / 12"),
        "progress counts missing: {html}"
    );
    require_match(&html, r"width:\s*8\.3", "progress bar is not ~8.33%");
}
