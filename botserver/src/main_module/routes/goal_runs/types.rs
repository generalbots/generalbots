use axum::http::header::{AUTHORIZATION, COOKIE};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use botanalytics::goals::{
    completion_is_suspect, key_result_progress_percent, ScoringType, REVIEW_REASON_SUSPECT_COMPLETION,
};

/// Cookie the suite/cloud SSO hop sets `HttpOnly` (#3222). The auth middleware
/// already accepts it; these handlers previously re-read only the header, so a
/// cookie-only browser session saw 401 on every Runs call while Goals itself
/// answered 200.
const ACCESS_TOKEN_COOKIE: &str = "gb-access-token";

pub(super) type ApiError = (StatusCode, Json<Value>);

/// Localized API error (#2094) — `code` stays machine-readable.
pub(super) fn api_error(locale: &botcore::i18n::Locale, status: StatusCode, key: &str) -> ApiError {
    (status, Json(botcore::i18n::error_body(locale, key)))
}

/// Internal failure: the cause is logged, the client gets a generic localized
/// message — no internal error strings leak to the caller.
pub(super) fn api_error_db<E: std::fmt::Display>(
    locale: &botcore::i18n::Locale,
    status: StatusCode,
    error: E,
) -> ApiError {
    log::warn!(
        "api error ({}) at {}: {error}",
        status.as_u16(),
        module_path!()
    );
    (
        status,
        Json(botcore::i18n::error_body(locale, "error-db-unavailable")),
    )
}

/// Bearer first (canonical), then the `gb-access-token` cookie set by the SSO
/// hop. Never accepts a credential from anywhere else.
fn auth_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .filter(|token| !token.is_empty())
        .or_else(|| cookie_token(headers))
}

fn cookie_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|raw| raw.split(';'))
        .filter_map(|part| {
            part.trim()
                .strip_prefix(ACCESS_TOKEN_COOKIE)
                .and_then(|rest| rest.strip_prefix('='))
        })
        .map(|value| value.trim().trim_matches('"'))
        .find(|value| !value.is_empty())
}

pub(super) fn user_from_headers(headers: &HeaderMap) -> Result<Uuid, ApiError> {
    let locale = botcore::i18n::locale_from_headers(headers);
    let token = auth_token(headers).ok_or_else(|| {
        api_error(
            &locale,
            StatusCode::UNAUTHORIZED,
            "error-auth-token-missing",
        )
    })?;
    let (claims_user, _roles) =
        crate::main_module::routes::anonymous_auth::resolve_token_user(token).ok_or_else(|| {
            api_error(
                &locale,
                StatusCode::UNAUTHORIZED,
                "error-auth-token-invalid",
            )
        })?;
    Ok(crate::security::user_role::derive_stable_user_uuid(
        &claims_user,
    ))
}

#[derive(Debug, Deserialize)]
pub(super) struct CreateBody {
    pub(super) objective_id: Uuid,
    #[serde(default)]
    pub(super) key_result_id: Option<Uuid>,
    #[serde(default)]
    pub(super) interval_seconds: Option<u64>,
    /// Demo-only fixed step. Ignored by a real run.
    #[serde(default)]
    pub(super) step_value: Option<f64>,
    /// Demo-only agent instruction (#1706). Ignored by a real run.
    #[serde(default)]
    pub(super) instruction: Option<String>,
    /// `tool:<name>` — a program in the bot's git-owned `.gbdialog`.
    #[serde(default)]
    pub(super) program_ref: Option<String>,
    /// Write a `source=auto` check-in when the program reports a value.
    #[serde(default)]
    pub(super) auto_check_in: Option<bool>,
    /// Simulated progress. Refused unless `GB_GOALS_DEMO` is on.
    #[serde(default)]
    pub(super) demo: Option<bool>,
    #[serde(default)]
    pub(super) timeout_seconds: Option<u64>,
    /// #3225: `interval` (default) or `cron`.
    #[serde(default)]
    pub(super) schedule_mode: Option<String>,
    /// Five-field cron expression; required (and only allowed) in cron mode.
    #[serde(default)]
    pub(super) cron: Option<String>,
    /// IANA time zone the expression is evaluated in. Defaults to UTC.
    #[serde(default)]
    pub(super) cron_tz: Option<String>,
    /// Consecutive failures before the run pauses (1..=100, default 3).
    #[serde(default)]
    pub(super) max_failures: Option<u32>,
}

#[derive(Debug, diesel::QueryableByName)]
pub(super) struct RunRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub(super) id: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub(super) status: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub(super) mode: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub(super) key_result_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub(super) program_ref: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    pub(super) auto_check_in: bool,
    #[diesel(sql_type = diesel::sql_types::Integer)]
    pub(super) checkpoints: i32,
    #[diesel(sql_type = diesel::sql_types::Integer)]
    pub(super) interval_seconds: i32,
    #[diesel(sql_type = diesel::sql_types::Integer)]
    pub(super) timeout_seconds: i32,
    #[diesel(sql_type = diesel::sql_types::Double)]
    pub(super) step_value: f64,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Double>)]
    pub(super) last_value: Option<f64>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Double>)]
    pub(super) target_value: Option<f64>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Double>)]
    pub(super) start_value: Option<f64>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub(super) scoring_type: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub(super) reason: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub(super) last_output: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::BigInt>)]
    pub(super) last_slot: Option<i64>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    pub(super) last_run_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    pub(super) next_checkpoint_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub(super) owner_name: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub(super) schedule_mode: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub(super) cron: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub(super) cron_tz: String,
    #[diesel(sql_type = diesel::sql_types::Integer)]
    pub(super) failure_count: i32,
    #[diesel(sql_type = diesel::sql_types::Integer)]
    pub(super) max_failures: i32,
}

// Columns and FROM are kept apart so callers can add joins/where clauses.
pub(super) const RUN_COLUMNS: &str =
    "SELECT r.id::text AS id, r.status, r.mode, r.key_result_id, r.program_ref, r.auto_check_in, r.checkpoints, \
     r.interval_seconds, r.timeout_seconds, \
     r.step_value::double precision AS step_value, r.last_value::double precision AS last_value, \
     r.reason, r.last_output, r.last_slot, r.last_run_at, r.next_checkpoint_at, \
     COALESCE(NULLIF(u.username, ''), u.email) AS owner_name, \
     r.schedule_mode, r.cron, r.cron_tz, r.failure_count, r.max_failures, \
     k.start_value::double precision AS start_value, \
     k.target_value::double precision AS target_value, k.scoring_type";
pub(super) const RUN_FROM: &str =
    " FROM goal_runs r JOIN okr_objectives o ON o.id = r.objective_id \
      LEFT JOIN okr_key_results k ON k.id = r.key_result_id \
      LEFT JOIN users u ON u.id = r.user_id ";

#[derive(Debug, diesel::QueryableByName)]
pub(super) struct ResumeRow {
    #[diesel(sql_type = diesel::sql_types::Integer)]
    pub(super) interval_seconds: i32,
    #[diesel(sql_type = diesel::sql_types::Integer)]
    pub(super) checkpoints: i32,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub(super) instruction: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub(super) mode: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub(super) program_ref: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub(super) schedule_mode: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub(super) cron: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub(super) cron_tz: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub(super) key_result_id: Option<Uuid>,
}

#[derive(Debug, diesel::QueryableByName)]
pub(super) struct AgentContextRow {
    #[diesel(sql_type = diesel::sql_types::Double)]
    pub(super) current: f64,
    #[diesel(sql_type = diesel::sql_types::Double)]
    pub(super) target: f64,
}

#[derive(Debug, diesel::QueryableByName)]
pub(super) struct KrValues {
    #[diesel(sql_type = diesel::sql_types::Double)]
    pub(super) start_value: f64,
    #[diesel(sql_type = diesel::sql_types::Double)]
    pub(super) target_value: f64,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub(super) scoring_type: String,
}

pub(super) fn run_json(run: &RunRow) -> Value {
    let scoring_type = run
        .scoring_type
        .as_deref()
        .map(ScoringType::from_label)
        .unwrap_or(ScoringType::Linear);
    let baseline = run.start_value.or(run.target_value).unwrap_or(0.0);
    let percent = match (run.target_value, run.last_value) {
        (Some(target), Some(value)) => {
            key_result_progress_percent(scoring_type, baseline, target, value)
        }
        _ => 0,
    };
    let suspect_completion = completion_is_suspect(
        &run.status,
        scoring_type,
        baseline,
        run.target_value,
        run.last_value,
    );
    let budget = botanalytics::goals::retry_budget(
        u32::try_from(run.failure_count.max(0)).unwrap_or(0),
        u32::try_from(run.max_failures.max(0)).unwrap_or(0),
    );
    // #3222 — the engine pauses at the failure limit (no retry), but the
    // product must show the ⚠ failing state. `status` keeps the pause
    // semantics (resume/actions); `autopilot_state` is the derived badge state.
    let failure_limit = run.status == "paused" && run.reason.as_deref() == Some("failure_limit");
    let autopilot_state = if failure_limit {
        "failed"
    } else {
        run.status.as_str()
    };
    json!({
        "id": run.id,
        "status": run.status,
        "engine_status": run.status,
        "autopilot_state": autopilot_state,
        "failure_limit": failure_limit,
        "mode": run.mode,
        "key_result_id": run.key_result_id,
        "program_ref": run.program_ref,
        "auto_check_in": run.auto_check_in,
        "checkpoints": run.checkpoints,
        "interval_seconds": run.interval_seconds,
        "timeout_seconds": run.timeout_seconds,
        "step_value": run.step_value,
        "last_value": run.last_value,
        "start_value": run.start_value,
        "target_value": run.target_value,
        "scoring_type": scoring_type.as_str(),
        "progress_percent": percent,
        "suspect_completion": suspect_completion,
        "review_required": suspect_completion,
        "review_reason": if suspect_completion {
            Some(REVIEW_REASON_SUSPECT_COMPLETION)
        } else {
            None
        },
        "reason": run.reason,
        "last_output": run.last_output,
        "last_slot": run.last_slot,
        "last_run_at": run.last_run_at,
        "next_checkpoint_at": run.next_checkpoint_at,
        "owner_name": run.owner_name,
        "schedule_mode": run.schedule_mode,
        "cron": run.cron,
        "cron_tz": run.cron_tz,
        "failure_count": run.failure_count,
        "max_failures": run.max_failures,
        "retries_remaining": budget.retries_remaining(),
        "failure_budget_exhausted": budget.exhausted(),
        // The demo flag is process-wide; surfacing it here is how an operator
        // sees that a run can simulate and that everyone else cannot.
        "demo_enabled": botanalytics::goals::demo_enabled(),
    })
}

#[cfg(test)]
#[path = "types_tests.rs"]
mod types_tests;
