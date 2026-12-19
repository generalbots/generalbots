use crate::apps_ui::batch_21::batch_common::common::{read_rel, require};
use super::{plan, task, ExecOptions, Harness};
use regex::Regex;

fn require_contains(haystack: &[String], needle: &str, message: &str) -> Result<(), String> {
    require(haystack.iter().any(|url| url.contains(needle)), message)
}

#[test]
fn manual_confirmation_fills_and_clicks_page_submit() -> Result<(), String> {
    let mut harness = Harness::new(plan(), true);
    require(
        task().id == "task-1"
            && !harness.plan.auto_submit
            && harness.plan.submit.requires_confirmation
            && harness.plan.submit.mode == "confirmed",
        "plan and task fixture fields",
    )?;
    let result = harness.execute_run(&task(), &ExecOptions { submit: true, ..ExecOptions::default() })?;
    require(result.submitted, "run reported submitted")?;
    let urls: Vec<String> = harness.calls.iter().map(|c| c.url.clone()).collect();
    let fill_at = urls.iter().position(|u| u == "/api/browser/session/session-1/fill").ok_or("fill missing")?;
    let click_at = urls.iter().position(|u| u == "/api/browser/session/session-1/click").ok_or("click missing")?;
    let confirm_at = urls.iter().position(|u| u == "/api/xrm/forms/runs/run-1/confirm").ok_or("confirm missing")?;
    require(fill_at > 0, "fill runs before click")?;
    require(click_at > fill_at, "submit click follows fill")?;
    require(confirm_at > click_at, "outcome recorded after click")?;
    let click = harness
        .calls
        .iter()
        .find(|c| c.url.contains("/click"))
        .ok_or("click call missing")?;
    require(
        click.method == "POST"
            && click.body.as_ref().and_then(|b| b["selector"].as_str()) == Some("#send"),
        "explicit submit selector used",
    )?;
    require_contains(&urls, "confirm-dialog", "confirmation asked")?;
    Ok(())
}

#[test]
fn without_submit_only_fill_runs() -> Result<(), String> {
    let mut harness = Harness::new(plan(), true);
    let result = harness.execute_run(&task(), &ExecOptions { submit: false, ..ExecOptions::default() })?;
    require(!result.submitted, "nothing submitted")?;
    let urls: Vec<String> = harness.calls.iter().map(|c| c.url.clone()).collect();
    require_contains(&urls, "/fill", "fill ran")?;
    require(!urls.iter().any(|u| u.contains("/click")), "no click sent")?;
    require(!urls.iter().any(|u| u.contains("/confirm")), "no outcome recorded")?;
    Ok(())
}

#[test]
fn blocked_run_refuses_to_submit() -> Result<(), String> {
    let mut blocked = plan();
    blocked.submit.allowed = false;
    blocked.submit.reasons = vec!["missing facts: tax_id".to_string()];
    let mut harness = Harness::new(blocked, true);
    let result = harness.execute_run(&task(), &ExecOptions { submit: true, ..ExecOptions::default() });
    let error = match result {
        Ok(_) => return Err("blocked run must reject".to_string()),
        Err(error) => error,
    };
    require(
        Regex::new("tax_id").map_err(|e| e.to_string())?.is_match(&error),
        "blocker reported",
    )?;
    let urls: Vec<String> = harness.calls.iter().map(|c| c.url.clone()).collect();
    require(!urls.iter().any(|u| u.contains("/click")), "no click sent")?;
    require(!urls.iter().any(|u| u.contains("/confirm")), "no outcome recorded")?;
    Ok(())
}

#[test]
fn cancelling_confirmation_stops_before_submit() -> Result<(), String> {
    let mut harness = Harness::new(plan(), false);
    let result = harness.execute_run(&task(), &ExecOptions { submit: true, ..ExecOptions::default() })?;
    require(!result.submitted && result.cancelled, "run cancelled")?;
    let urls: Vec<String> = harness.calls.iter().map(|c| c.url.clone()).collect();
    require(!urls.iter().any(|u| u.contains("/click")), "no click sent")?;
    Ok(())
}

#[test]
fn stored_browser_capability_accompanies_fill_and_click() -> Result<(), String> {
    let mut harness = Harness::new(plan(), true);
    harness
        .session
        .insert("xrm-browser-capability:session-1".to_string(), "cap-1".to_string());
    let result = harness.submit_run(&task())?;
    require(result.submitted, "run submitted")?;
    let fill = harness.calls.iter().find(|c| c.url.contains("/fill")).ok_or("fill missing")?;
    let click = harness.calls.iter().find(|c| c.url.contains("/click")).ok_or("click missing")?;
    require(
        fill.headers.get("X-Browser-Capability").map(String::as_str) == Some("cap-1"),
        "fill carries capability",
    )?;
    require(
        click.headers.get("X-Browser-Capability").map(String::as_str) == Some("cap-1"),
        "click carries capability",
    )?;
    Ok(())
}

#[test]
fn legacy_manual_confirmation_still_records_outcome() -> Result<(), String> {
    let mut harness = Harness::new(plan(), true);
    let result = harness.confirm_run(&task(), true)?;
    let result = result.ok_or("manual record reached API")?;
    require(result["submitted"].as_bool() == Some(true), "manual record reached API")?;
    let confirm = harness
        .calls
        .iter()
        .find(|c| c.url.contains("/api/xrm/forms/runs/run-1/confirm"))
        .ok_or("confirm call missing")?;
    require(
        confirm.body.as_ref().and_then(|b| b["submitted"].as_bool()) == Some(true),
        "submitted=true sent",
    )?;
    Ok(())
}

#[test]
fn task_without_run_cannot_execute() -> Result<(), String> {
    let mut harness = Harness::new(plan(), true);
    let mut missing = task();
    missing.payload.run_id = String::new();
    let result = harness.execute_run(&missing, &ExecOptions::default());
    let error = match result {
        Ok(_) => return Err("task without run must reject".to_string()),
        Err(error) => error,
    };
    require(
        Regex::new("(?i)fill run").map_err(|e| e.to_string())?.is_match(&error),
        "missing run reported",
    )?;
    Ok(())
}

#[test]
fn shipped_xrm_source_keeps_executor_contract() -> Result<(), String> {
    let source = read_rel("botui/ui/suite/xrm/xrm-forms.js")?;
    require(source.contains("window.xrmExecuteRun"), "executor export exists")?;
    require(source.contains("window.xrmSubmitRun"), "submit run export exists")?;
    require(source.contains("window.xrmConfirmRun"), "legacy confirm export exists")?;
    require(source.contains("/api/xrm/forms/runs/"), "run routes exist")?;
    require(source.contains("X-Browser-Capability"), "capability header exists")?;
    Ok(())
}
