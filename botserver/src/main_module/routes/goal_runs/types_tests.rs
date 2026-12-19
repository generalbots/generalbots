//! Header/cookie credential selection for the goal-runs handlers (#3222).

use axum::http::{HeaderMap, HeaderValue};

use super::{auth_token, run_json, RunRow, ACCESS_TOKEN_COOKIE};

fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
    let mut map = HeaderMap::new();
    for (name, value) in pairs {
        if let (Ok(name), Ok(value)) = (
            axum::http::HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_bytes(value.as_bytes()),
        ) {
            map.append(name, value);
        }
    }
    map
}

#[test]
fn a_bearer_header_stays_canonical() {
    let map = headers(&[("authorization", "Bearer bearer-token")]);
    assert_eq!(auth_token(&map), Some("bearer-token"));
}

#[test]
fn a_cookie_only_session_is_accepted() {
    let cookie = format!("theme=dark; {ACCESS_TOKEN_COOKIE}=cookie-token; other=1");
    let map = headers(&[("cookie", &cookie)]);
    assert_eq!(auth_token(&map), Some("cookie-token"));
}

#[test]
fn the_header_wins_over_the_cookie() {
    let cookie = format!("{ACCESS_TOKEN_COOKIE}=cookie-token");
    let map = headers(&[
        ("authorization", "Bearer header-token"),
        ("cookie", &cookie),
    ]);
    assert_eq!(auth_token(&map), Some("header-token"));
}

#[test]
fn missing_empty_or_foreign_cookies_yield_no_token() {
    assert_eq!(auth_token(&headers(&[])), None);
    let empty = format!("{ACCESS_TOKEN_COOKIE}=");
    assert_eq!(auth_token(&headers(&[("cookie", &empty)])), None);
    assert_eq!(
        auth_token(&headers(&[("cookie", "theme=dark; other=1")])),
        None
    );
    assert_eq!(
        auth_token(&headers(&[("authorization", "Basic abc")])),
        None
    );
}

fn run_row(
    status: &str,
    scoring_type: &str,
    start_value: Option<f64>,
    target_value: Option<f64>,
    last_value: Option<f64>,
) -> RunRow {
    RunRow {
        id: "run-1".to_string(),
        status: status.to_string(),
        mode: "real".to_string(),
        key_result_id: None,
        program_ref: None,
        auto_check_in: false,
        checkpoints: 1,
        interval_seconds: 60,
        timeout_seconds: 120,
        step_value: 1.0,
        last_value,
        target_value,
        start_value,
        scoring_type: Some(scoring_type.to_string()),
        reason: None,
        last_output: None,
        last_slot: None,
        last_run_at: None,
        next_checkpoint_at: None,
        owner_name: None,
        schedule_mode: "interval".to_string(),
        cron: None,
        cron_tz: "UTC".to_string(),
        failure_count: 0,
        max_failures: 3,
    }
}

#[test]
fn a_reduction_run_reports_direction_aware_progress_and_unrounded_review() {
    let near = run_json(&run_row(
        "completed",
        "inverse",
        Some(60.0),
        Some(30.0),
        Some(30.001),
    ));
    assert_eq!(near["progress_percent"], 100);
    assert_eq!(near["suspect_completion"], true);
    assert_eq!(near["review_required"], true);
    assert_eq!(near["review_reason"], "suspect_completion");

    let done = run_json(&run_row(
        "completed",
        "inverse",
        Some(60.0),
        Some(30.0),
        Some(25.0),
    ));
    assert_eq!(done["progress_percent"], 100);
    assert_eq!(done["suspect_completion"], false);
    assert!(done["review_reason"].is_null());

    let halfway = run_json(&run_row(
        "running",
        "inverse",
        Some(60.0),
        Some(30.0),
        Some(45.0),
    ));
    assert_eq!(halfway["progress_percent"], 50);
    assert_eq!(halfway["suspect_completion"], false);
}

#[test]
fn completed_runs_without_measured_evidence_need_review() {
    let missing_value = run_json(&run_row(
        "completed",
        "linear",
        Some(0.0),
        Some(100.0),
        None,
    ));
    assert_eq!(missing_value["suspect_completion"], true);
    assert_eq!(missing_value["review_required"], true);

    let non_finite = run_json(&run_row(
        "completed",
        "linear",
        Some(0.0),
        Some(100.0),
        Some(f64::NAN),
    ));
    assert_eq!(non_finite["suspect_completion"], true);
}
