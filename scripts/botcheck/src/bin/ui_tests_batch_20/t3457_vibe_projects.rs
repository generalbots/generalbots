//! Assertions for the #3457 Vibe project discovery port.

use serde_json::{json, Value};
use super::common::{check, suite_file};
use super::t3457_model::*;

#[test]
fn issue_3457_failure_states_keep_status() {
    let unauthorized = vibe_api(response(401, json!({"error": "unauthorized"}), false));
    check(unauthorized.get("success") == Some(&Value::Bool(false)), "failure flag");
    check(unauthorized.get("http_status") == Some(&json!(401)), "status kept");
    check(unauthorized.get("auth_required") == Some(&Value::Bool(true)), "sign-in required");
    let result = vibe_projects_result(&unauthorized);
    check(state_of(&result) == "auth", "auth state");
    check(result.get("projects") == Some(&Value::Null), "no empty project list");

    let forbidden = vibe_api(response(403, json!({"error": "forbidden"}), false));
    check(forbidden.get("http_status") == Some(&json!(403)), "403 status");
    check(state_of(&vibe_projects_result(&forbidden)) == "error", "error state");

    let offline = vibe_api(response(503, Value::Null, true));
    check(offline.get("http_status") == Some(&json!(503)), "503 status");
    check(offline.get("success") == Some(&Value::Bool(false)), "503 failure");
    check(state_of(&vibe_projects_result(&offline)) == "error", "503 error state");
}

#[test]
fn issue_3457_malformed_and_network_are_failures() {
    let malformed = vibe_api(response(200, Value::Null, true));
    check(
        malformed.get("success") == Some(&Value::Bool(false))
            && malformed.get("malformed") == Some(&Value::Bool(true)),
        "malformed failure",
    );
    check(state_of(&vibe_projects_result(&malformed)) == "error", "malformed is an error");

    let offline = vibe_api(FetchResult::Network("offline".to_string()));
    check(
        offline.get("success") == Some(&Value::Bool(false))
            && offline.get("network_error") == Some(&Value::Bool(true)),
        "network failure",
    );
    check(offline.get("http_status") == Some(&json!(0)), "no HTTP status");
}

#[test]
fn issue_3457_only_successful_empty_is_first_prompt() {
    let data = vibe_api(response(200, json!({"success": true, "projects": []}), false));
    let result = vibe_projects_result(&data);
    check(state_of(&result) == "empty", "empty state");
    let one = vibe_projects_result(&json!({"success": true, "projects": [{"id": "p1"}]}));
    check(
        state_of(&one) == "ok" && one["projects"].as_array().map(|list| list.len()) == Some(1),
        "ok state",
    );
    let missing = vibe_projects_result(&json!({"success": true}));
    check(state_of(&missing) == "error", "missing array is malformed, not empty");

    let direct = vibe_api(response(401, json!({}), false));
    check(state_of(&vibe_projects_result(&direct)) == "auth", "401 failure keeps auth");
    let rejected = vibe_api(response(500, json!({}), false));
    check(state_of(&vibe_projects_result(&rejected)) == "error", "500 is an error");
    let direct_auth = vibe_projects_result(&json!({"success": false, "http_status": 401}));
    check(state_of(&direct_auth) == "auth", "explicit 401 success:false is auth");
}

#[test]
fn issue_3457_project_discovery_preserves_known_selection() {
    let mut failed = ProjectContext::new(503, json!({"error": "unavailable"}), false);
    let mut failed_list = ProjectList::default();
    failed.load_vibe_projects(&mut failed_list);
    let text = failed_list.all_text();
    check(text.contains("Could not load your projects"), "error message");
    check(!text.contains("create your first project"), "no first-project prompt");
    check(failed.current_project_id.as_deref() == Some("keep-me"), "selection kept");
    check(text.contains("Retry"), "retry offered");

    let mut empty = ProjectContext::new(200, json!({"success": true, "projects": []}), false);
    empty
        .storage
        .set_session("gb-vibe-project-id", "keep-me");
    let mut empty_list = ProjectList::default();
    empty.load_vibe_projects(&mut empty_list);
    let empty_text = empty_list.all_text();
    check(empty_text.contains("create your first project"), "first-project prompt");
    check(empty.current_project_id.is_none(), "stale selection cleared");
    check(
        empty.storage.get_session("gb-vibe-project-id").is_none(),
        "storage cleared",
    );

    let mut listed = ProjectContext::new(
        200,
        json!({"success": true, "projects": [{"id": "keep-me", "name": "Known project", "status": "active"}]}),
        false,
    );
    let mut listed_list = ProjectList::default();
    listed.load_vibe_projects(&mut listed_list);
    check(listed.current_project_id.as_deref() == Some("keep-me"), "selection kept");
    check(
        !listed_list.all_text().to_ascii_lowercase().contains("unavailable"),
        "no error state",
    );
}

#[test]
fn issue_3457_vibe_sources_keep_failure_contract() {
    let helpers = suite_file("vibe/agents/01_api_helpers.js");
    for needle in [
        "function vibeApiFailure(status, message, extra)",
        "function vibeApi(path, options)",
        "function vibeProjectsResult(data)",
        "malformed: true",
        "network_error: true",
        "auth_required: status === 401",
        "state: status === 401 || data.auth_required === true ? \"auth\" : \"error\"",
        "malformed project list",
    ] {
        check(helpers.contains(needle), &format!("01_api_helpers.js lost contract: {needle}"));
    }
    let projects = suite_file("vibe/agents/02_projects.js");
    for needle in [
        "function loadVibeProjects()",
        "function vibeClearKnownProject()",
        "vibe-projects-load-failed",
        "vibe-projects-empty",
        "action-retry",
        "gb-vibe-project-id",
        "storedId = sessionStorage.getItem(\"gb-vibe-project-id\") || \"\";",
    ] {
        check(projects.contains(needle), &format!("02_projects.js lost contract: {needle}"));
    }
}
