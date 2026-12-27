//! Unit tests for the scheduled workbook PDF report job contract (#4841).

use super::*;
use botcontracts::jobs::JobRecord;
use botcontracts::roles::ExecutionRole;
use serde_json::json;

fn payload() -> Value {
    json!({
        "kind": "sheet_report",
        "tenant_id": "t1",
        "policy_id": "policy-1",
        "sheet_id": "sheet-1",
        "owner_id": "u-owner",
        "actor_id": "u-owner",
        "actor_name": "Owner",
        "acl": {"u-editor": "editor", "u-viewer": "viewer"},
        "range": "a1:b2",
        "format": "PDF",
        "recipients": ["team@example.com", "Team@Example.com", "manager@example.com"],
        "scheduled_for_ms": 1_700_000_000_000_i64,
        "occurrence_key": "sheet-report:t1:policy-1:1699999980000",
        "idempotency_key": "sheet-report:t1:policy-1:1699999980000",
        "enabled": true
    })
}

fn job_for(payload: &Value) -> JobRecord {
    JobRecord::queued(
        "job-1",
        "t1",
        "scheduler",
        payload["occurrence_key"].as_str().unwrap_or("occ"),
        payload["idempotency_key"].as_str().unwrap_or("idem"),
    )
}

#[test]
fn scheduled_report_job_checks_permissions_and_returns_stable_ref() {
    let body = payload();
    let job = job_for(&body);
    let first = super::super::execute_job(ExecutionRole::Scheduler, &job, &body)
        .unwrap_or_else(|error| panic!("owner job failed: {error}"));
    let second = super::super::execute_job(ExecutionRole::Scheduler, &job, &body)
        .unwrap_or_else(|error| panic!("repeat job failed: {error}"));
    assert_eq!(first, second);
    assert!(first.starts_with("sheet-report://t1/sheet-1/policy-1/"));
    assert!(first.ends_with(".pdf"));

    let mut editor = body.clone();
    editor["actor_id"] = json!("u-editor");
    assert!(super::super::execute_job(ExecutionRole::Scheduler, &job, &editor).is_ok());

    for actor in ["u-viewer", "u-stranger", ""] {
        let mut denied = body.clone();
        denied["actor_id"] = json!(actor);
        let error = match super::super::execute_job(ExecutionRole::Scheduler, &job, &denied) {
            Ok(_) => panic!("actor {actor} must be refused"),
            Err(error) => error,
        };
        assert!(error.starts_with("forbidden:") || error.starts_with("invalid:"));
    }
    let mut disabled = body.clone();
    disabled["enabled"] = json!(false);
    assert!(super::super::execute_job(ExecutionRole::Scheduler, &job, &disabled).is_err());
    let mut export_denied = body;
    export_denied["export_allowed"] = json!(false);
    let error = match super::super::execute_job(ExecutionRole::Scheduler, &job, &export_denied) {
        Ok(_) => panic!("export policy denial must fail"),
        Err(error) => error,
    };
    assert!(error.starts_with("forbidden:"));
}

#[test]
fn scheduled_report_job_rejects_duplicates_and_bad_fields() {
    let body = payload();
    let mut duplicate_job = job_for(&body);
    duplicate_job.occurrence_key = "sheet-report:t1:policy-1:1700000040000".to_string();
    let error = match super::super::execute_job(ExecutionRole::Scheduler, &duplicate_job, &body) {
        Ok(_) => panic!("stale occurrence must fail duplicate protection"),
        Err(error) => error,
    };
    assert!(error.starts_with("conflict:"));

    let mut wrong_idempotency = job_for(&body);
    wrong_idempotency.idempotency_key = "random-key".to_string();
    let error = match super::super::execute_job(ExecutionRole::Scheduler, &wrong_idempotency, &body) {
        Ok(_) => panic!("nondeterministic idempotency must fail"),
        Err(error) => error,
    };
    assert!(error.starts_with("conflict:"));

    let job = job_for(&body);
    for (key, value) in [
        ("range", json!("bad-range")),
        ("range", json!("B2:A1")),
        ("range", json!("A1:A999999999999999999999999999999999999999")),
        ("format", json!("XLSX")),
        ("recipients", json!([])),
        ("recipients", json!(["not-an-email"])),
        ("scheduled_for_ms", json!("soon")),
    ] {
        let mut invalid = body.clone();
        invalid[key] = value;
        assert!(
            super::super::execute_job(ExecutionRole::Scheduler, &job, &invalid).is_err(),
            "{key} should be refused"
        );
    }
}

#[test]
fn generic_scheduler_job_keeps_tick_ref() {
    let job = JobRecord::queued("j-1", "t1", "scheduler", "occ", "idem");
    let output = super::super::execute_job(ExecutionRole::Scheduler, &job, &json!({}))
        .unwrap_or_else(|error| panic!("tick failed: {error}"));
    assert_eq!(output, "scheduler://tick/t1/j-1");
}

#[test]
fn cli_runner_executes_fixture_json() {
    let args = vec!["--sheet-report".to_string(), payload().to_string()];
    let output = run_scheduled_report_cli(&args)
        .unwrap_or_else(|error| panic!("cli failed: {error}"))
        .unwrap_or_else(|| panic!("cli did not detect the flag"));
    assert!(output.starts_with("sheet-report://t1/sheet-1/policy-1/"));
}
