use super::support::{read, require_text};
use super::vibe_deploy_model::{DeployModel, Destination, Project};
use serde_json::json;

fn setup(model: &mut DeployModel, projects: Vec<Project>, current_id: &str, kind: &str) {
    model.setup(projects, current_id, kind);
}

fn start_run(model: &mut DeployModel, expected_id: &str, run_id: &str) -> Option<usize> {
    model.deploy_pipeline();
    let start = model.take("/api/vibe/run", Some("POST"));
    assert!(start.is_some(), "deploy starts a pipeline request");
    let start_index = match start {
        Some(index) => index,
        None => return None,
    };
    let project_id = match model.requests[start_index]
        .body
        .as_ref()
        .and_then(|body| body.get("project_id"))
        .and_then(|value| value.as_str())
    {
        Some(value) => value.to_string(),
        None => String::new(),
    };
    assert_eq!(
        project_id, expected_id,
        "pipeline starts for the viewed project {expected_id}"
    );
    model.resolve_request(
        start_index,
        &json!({
            "success": true,
            "run_id": run_id,
            "release": format!("rel-{run_id}")
        }),
    );
    let poll = model.take(&format!("/api/vibe/run/{run_id}"), None);
    assert!(poll.is_some(), "the run is polled by its run id");
    poll
}

fn count_run_starts(model: &DeployModel) -> usize {
    model
        .requests
        .iter()
        .filter(|request| {
            request.endpoint == "/api/vibe/run" && request.method == "POST"
        })
        .count()
}

#[test]
fn deploy_completion_source_contract() {
    let completion = read("botui/ui/suite/vibe/dialog-deploy/04_completion.js");
    for needle in [
        "function waitDeployFinished(runId, attempt, destination)",
        "function resumeDeployment()",
        "function promoteBotProd(destination, runId)",
        "function retryPromotion()",
        "function openAppTab(envName, destination, runId)",
        "has no stored destination",
        "Retry promotion",
        "Resume monitoring",
        "\"/bot/deploy-prod\"",
    ] {
        require_text(&completion, needle, "deploy completion contract");
    }
    let actions = read("botui/ui/suite/vibe/dialog-deploy/03_actions.js");
    for needle in [
        "function deployPipeline()",
        "M.waitDeployFinished(destination.runId, 0, destination);",
        "\"/api/vibe/projects/\"",
        "\"/preview?env=\"",
    ] {
        require_text(&actions, needle, "deploy actions contract");
    }
}

#[test]
fn bot_completion_promotes_the_runs_original_project() {
    let mut model = DeployModel::new();
    setup(
        &mut model,
        vec![
            Project { id: "A".to_string(), name: "Alpha".to_string() },
            Project { id: "B".to_string(), name: "Beta".to_string() },
        ],
        "A",
        "bot",
    );
    let poll = match start_run(&mut model, "A", "rA") {
        Some(index) => index,
        None => return,
    };
    model.state_project_id = Some("B".to_string());
    model.state_project_name = "Beta".to_string();
    model.current_project_kind = "app".to_string();
    model.resolve_request(poll, &json!({ "state": "completed" }));
    let promote = model.take("/api/vibe/projects/A/bot/deploy-prod", Some("POST"));
    assert!(promote.is_some(), "Alpha completion promotes Alpha, not Beta");
    assert!(
        !model
            .requests
            .iter()
            .any(|request| request.endpoint.contains("/projects/B/")),
        "no request touches Beta during Alpha completion"
    );
    if let Some(index) = promote {
        model.resolve_request(index, &json!({ "success": true }));
    }
    assert_eq!(model.openings.len(), 1);
    assert_eq!(model.openings[0].bot, "alpha");
    assert_eq!(model.openings[0].bot_env, "production");
    assert!(!model.openings.iter().any(|opening| opening.bot == "beta"));
    assert!(
        model.grid_html.contains("Promotion complete for")
            && model.grid_html.contains("Alpha"),
        "success state names Alpha promotion"
    );
}

#[test]
fn app_completion_uses_original_project_preview() {
    let mut model = DeployModel::new();
    setup(
        &mut model,
        vec![Project { id: "A".to_string(), name: "Alpha".to_string() }],
        "A",
        "app",
    );
    let poll = match start_run(&mut model, "A", "rApp") {
        Some(index) => index,
        None => return,
    };
    model.state_project_id = Some("B".to_string());
    model.state_project_name = "Beta".to_string();
    model.resolve_request(poll, &json!({ "state": "completed" }));
    let preview = model.take("/api/vibe/projects/A/preview?env=production", None);
    assert!(preview.is_some(), "App completion reads Alpha preview endpoint");
    assert!(
        !model
            .requests
            .iter()
            .any(|request| request.endpoint.contains("/projects/B/")),
        "no app action targets newly viewed project"
    );
    if let Some(index) = preview {
        model.resolve_request(
            index,
            &json!({ "preview_url": "https://alpha.general.test/" }),
        );
    }
    assert_eq!(model.popups.len(), 1);
    assert_eq!(model.popups[0].href, "https://alpha.general.test/");
    assert!(model.grid_html.contains("Alpha"));
}

#[test]
fn two_runs_finishing_in_reverse_order_keep_their_destinations() {
    let mut model = DeployModel::new();
    setup(
        &mut model,
        vec![
            Project { id: "A".to_string(), name: "Alpha".to_string() },
            Project { id: "B".to_string(), name: "Beta".to_string() },
        ],
        "A",
        "bot",
    );
    let alpha_poll = match start_run(&mut model, "A", "rA") {
        Some(index) => index,
        None => return,
    };
    model.state_project_id = Some("B".to_string());
    model.state_project_name = "Beta".to_string();
    model.current_project_kind = "app".to_string();
    let beta_poll = match start_run(&mut model, "B", "rB") {
        Some(index) => index,
        None => return,
    };
    model.resolve_request(beta_poll, &json!({ "state": "completed" }));
    let beta_preview = model.take("/api/vibe/projects/B/preview?env=production", None);
    assert!(beta_preview.is_some(), "Beta completion targets Beta app preview");
    if let Some(index) = beta_preview {
        model.resolve_request(
            index,
            &json!({ "preview_url": "https://beta.general.test/" }),
        );
    }
    model.resolve_request(alpha_poll, &json!({ "state": "completed" }));
    let alpha_promote = model.take("/api/vibe/projects/A/bot/deploy-prod", Some("POST"));
    assert!(alpha_promote.is_some(), "Alpha later completion targets Alpha bot");
    if let Some(index) = alpha_promote {
        model.resolve_request(index, &json!({ "success": true }));
    }
    assert_eq!(model.popups.len(), 1);
    assert_eq!(model.popups[0].href, "https://beta.general.test/");
    assert!(model.openings.iter().any(|opening| opening.bot == "alpha"));
    assert!(!model.openings.iter().any(|opening| opening.bot == "beta"));
}

#[test]
fn failed_promotion_keeps_run_reference_and_retries_only_promotion() {
    let mut model = DeployModel::new();
    setup(
        &mut model,
        vec![Project { id: "A".to_string(), name: "Alpha".to_string() }],
        "A",
        "bot",
    );
    let poll = match start_run(&mut model, "A", "rFail") {
        Some(index) => index,
        None => return,
    };
    model.resolve_request(poll, &json!({ "state": "completed" }));
    let promote = model.take("/api/vibe/projects/A/bot/deploy-prod", Some("POST"));
    if let Some(index) = promote {
        model.resolve_request(
            index,
            &json!({ "success": false, "error": "denied" }),
        );
    }
    assert!(
        model.grid_html.contains("run #rFail")
            && model.grid_html.contains("promotion failed"),
        "failed promotion keeps run reference and names failure"
    );
    assert_eq!(model.openings.len(), 0, "failed promotion opens no chat");
    let run_starts_before = count_run_starts(&model);
    model.retry_promotion();
    let retry = model.take("/api/vibe/projects/A/bot/deploy-prod", Some("POST"));
    assert!(retry.is_some(), "retry promotion targets same project again");
    let run_starts_after = count_run_starts(&model);
    assert!(
        run_starts_before == 1 && run_starts_after == 1,
        "retrying promotion does not repeat completed pipeline"
    );
    if let Some(index) = retry {
        model.resolve_request(index, &json!({ "success": true }));
    }
    assert!(model.grid_html.contains("Promotion complete"));
}

#[test]
fn monitoring_timeout_keeps_run_reference_and_resumes_same_run() {
    let mut model = DeployModel::new();
    let destination = Destination {
        project_id: "A".to_string(),
        project_name: "Alpha".to_string(),
        kind: "bot".to_string(),
        env: "production".to_string(),
        run_id: None,
        release: None,
    };
    model.wait_deploy_finished("rSlow", 121, Some(destination));
    assert_eq!(model.requests.len(), 0, "timeout does not restart pipeline");
    assert!(
        model.grid_html.contains("rSlow") && model.grid_html.contains("still running"),
        "timeout keeps run reference"
    );
    model.resume_deployment();
    let resume = model.take("/api/vibe/run/rSlow", None);
    assert!(resume.is_some(), "resume monitoring polls original run id");
    if let Some(index) = resume {
        model.resolve_request(index, &json!({ "state": "completed" }));
    }
    assert!(
        model
            .take("/api/vibe/projects/A/bot/deploy-prod", Some("POST"))
            .is_some(),
        "finishing resumed run promotes stored destination"
    );
}

#[test]
fn missing_destination_stops_at_reviewable_status() {
    let mut model = DeployModel::new();
    model.wait_deploy_finished("rUnknown", 0, None);
    assert!(model.requests.is_empty() && model.openings.is_empty());
    assert!(
        model.grid_html.contains("rUnknown") && model.grid_html.contains("review"),
        "missing destination stops at reviewable status"
    );
}
