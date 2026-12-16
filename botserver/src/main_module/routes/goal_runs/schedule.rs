//! Cron schedules and the schedule API (#3225).
//!
//! The parser, the time zone and the DST rules live in
//! `botanalytics::goals::goal_schedule` (I/O-free, tested). This module only
//! turns HTTP input into a validated [`ValidatedSchedule`] and exposes the
//! endpoint that changes the schedule of a run that is not `running`.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use botanalytics::goals::{parse_cron, parse_timezone, Cadence, CronError, ScheduleMode};
use botcore::shared::state::AppState;
use diesel::prelude::*;
use serde::Deserialize;
use serde_json::{json, Value};

use super::types::{api_error, api_error_db, run_json, ApiError, RunRow};

/// A schedule that has passed validation, ready to be stored or executed.
#[derive(Debug, Clone)]
pub(super) struct ValidatedSchedule {
    pub(super) mode: ScheduleMode,
    pub(super) cron: Option<String>,
    pub(super) cron_tz: String,
}

impl ValidatedSchedule {
    pub(super) fn cadence(&self, interval_seconds: u64) -> Result<Cadence, CronError> {
        Cadence::new(
            self.mode,
            interval_seconds,
            self.cron.as_deref(),
            Some(self.cron_tz.as_str()),
        )
    }
}

/// Validates `schedule_mode` + `cron` + `cron_tz`.
///
/// Typed refusals: an unknown mode, a missing or malformed expression, an
/// unknown time zone, an expression that never fires, and a cron + demo
/// combination (a simulated run has no real work to schedule).
pub(super) fn resolve_schedule(
    locale: &botcore::i18n::Locale,
    mode_raw: Option<&str>,
    cron: Option<&str>,
    timezone: Option<&str>,
    demo: bool,
) -> Result<ValidatedSchedule, ApiError> {
    let mode = match mode_raw {
        Some(raw) => ScheduleMode::parse_label(raw).ok_or_else(|| {
            api_error(
                locale,
                StatusCode::BAD_REQUEST,
                "error-goal-run-schedule-mode-invalid",
            )
        })?,
        None => {
            // A cron expression without an explicit mode is cron; without one
            // it stays interval, the #3223 default.
            if cron.is_some_and(|raw| !raw.trim().is_empty()) {
                ScheduleMode::Cron
            } else {
                ScheduleMode::Interval
            }
        }
    };
    match mode {
        ScheduleMode::Interval => {
            if cron.is_some_and(|raw| !raw.trim().is_empty()) {
                return Err(api_error(
                    locale,
                    StatusCode::BAD_REQUEST,
                    "error-goal-run-schedule-conflict",
                ));
            }
            Ok(ValidatedSchedule {
                mode,
                cron: None,
                cron_tz: botanalytics::goals::DEFAULT_TIMEZONE.to_string(),
            })
        }
        ScheduleMode::Cron => {
            if demo {
                return Err(api_error(
                    locale,
                    StatusCode::BAD_REQUEST,
                    "error-goal-run-schedule-conflict",
                ));
            }
            let raw = cron
                .map(str::trim)
                .filter(|raw| !raw.is_empty())
                .ok_or_else(|| {
                    api_error(
                        locale,
                        StatusCode::BAD_REQUEST,
                        "error-goal-run-cron-required",
                    )
                })?;
            let expr = parse_cron(raw).map_err(|error| cron_refusal(locale, error))?;
            let tz = parse_timezone(timezone.unwrap_or(botanalytics::goals::DEFAULT_TIMEZONE))
                .map_err(|error| cron_refusal(locale, error))?;
            if !expr.fires_within_a_year(tz, chrono::Utc::now()) {
                return Err(cron_refusal(locale, CronError::NoOccurrence));
            }
            Ok(ValidatedSchedule {
                mode,
                cron: Some(raw.to_string()),
                cron_tz: tz.name().to_string(),
            })
        }
    }
}

/// Maps a parser failure to the localized API error. The machine code is in
/// the body (`error::code`); the cause is never echoed to the caller.
pub(super) fn cron_refusal(locale: &botcore::i18n::Locale, error: CronError) -> ApiError {
    let key = if error.is_timezone() {
        "error-goal-run-timezone-invalid"
    } else {
        "error-goal-run-cron-invalid"
    };
    log::debug!("goal run schedule refused: {}", error.code());
    api_error(locale, StatusCode::BAD_REQUEST, key)
}

/// Cadence of a stored run (resume). A row written before #3225 has
/// `schedule_mode = 'interval'`, so it resumes exactly as before.
pub(super) fn resume_cadence(
    locale: &botcore::i18n::Locale,
    mode: &str,
    interval_seconds: u64,
    cron: Option<&str>,
    cron_tz: &str,
) -> Result<Cadence, ApiError> {
    let mode = ScheduleMode::parse_label(mode).ok_or_else(|| {
        api_error(
            locale,
            StatusCode::BAD_REQUEST,
            "error-goal-run-schedule-mode-invalid",
        )
    })?;
    Cadence::new(mode, interval_seconds, cron, Some(cron_tz))
        .map_err(|error| cron_refusal(locale, error))
}

/// True when a store error is the `one active run per key result` index.
pub(super) fn is_unique_violation(error: &diesel::result::Error) -> bool {
    matches!(
        error,
        diesel::result::Error::DatabaseError(diesel::result::DatabaseErrorKind::UniqueViolation, _)
    )
}

#[cfg(test)]
mod tests {
    use super::{resolve_schedule, ScheduleMode};

    fn locale() -> botcore::i18n::Locale {
        botcore::i18n::Locale::default()
    }

    #[test]
    fn persisted_schedule_modes_are_strictly_parsed() {
        assert_eq!(
            ScheduleMode::parse_label("interval"),
            Some(ScheduleMode::Interval)
        );
        assert_eq!(
            ScheduleMode::parse_label(" cron "),
            Some(ScheduleMode::Cron)
        );
        assert_eq!(ScheduleMode::parse_label("future-mode"), None);
        assert_eq!(ScheduleMode::parse_label(""), None);
    }

    #[test]
    fn an_expression_without_a_mode_is_inferred_as_cron() {
        let schedule = resolve_schedule(&locale(), None, Some("*/15 * * * *"), Some("UTC"), false)
            .expect("a valid expression should infer cron mode");

        assert_eq!(schedule.mode, ScheduleMode::Cron);
        assert_eq!(schedule.cron.as_deref(), Some("*/15 * * * *"));
        assert_eq!(schedule.cron_tz, "UTC");
    }

    #[test]
    fn explicit_interval_mode_rejects_a_nonempty_cron_expression() {
        assert!(resolve_schedule(
            &locale(),
            Some(" interval "),
            Some("0 * * * *"),
            Some("UTC"),
            false,
        )
        .is_err());
    }

    #[test]
    fn explicit_cron_mode_requires_an_expression_and_is_not_allowed_for_demo() {
        assert!(resolve_schedule(&locale(), Some("cron"), None, Some("UTC"), false).is_err());
        assert!(resolve_schedule(
            &locale(),
            Some("cron"),
            Some("* * * * *"),
            Some("UTC"),
            true,
        )
        .is_err());
    }
}

#[derive(Debug, Deserialize)]
pub(super) struct ScheduleBody {
    #[serde(default)]
    pub(super) schedule_mode: Option<String>,
    #[serde(default)]
    pub(super) cron: Option<String>,
    #[serde(default)]
    pub(super) cron_tz: Option<String>,
    #[serde(default)]
    pub(super) max_failures: Option<u32>,
    #[serde(default)]
    pub(super) interval_seconds: Option<u64>,
}

/// PATCH /api/goals/runs/:id/schedule
///
/// Only a run that is not `running` may be rescheduled: its background task
/// already holds the old cadence, and the operator resumes it afterwards.
pub(super) async fn set_schedule(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<ScheduleBody>,
) -> Result<Json<Value>, ApiError> {
    let locale = botcore::i18n::locale_from_headers(&headers);
    let mut conn = state
        .conn
        .get()
        .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    // #3632 — rebinding a schedule changes what runs in another tenant's name,
    // so the run must belong to the caller before it is even read.
    super::authz::authorize_run(&mut conn, &headers, &id, &locale)?;
    let current = super::advance::load_run(&mut conn, &id)
        .map_err(|_| api_error(&locale, StatusCode::NOT_FOUND, "error-goal-run-not-found"))?;
    if current.status == "running" {
        return Err(api_error(
            &locale,
            StatusCode::BAD_REQUEST,
            "error-goal-run-schedule-locked",
        ));
    }
    let mode_raw = body.schedule_mode.clone().or_else(|| {
        if body.cron.is_some() {
            Some(ScheduleMode::Cron.as_str().to_string())
        } else {
            None
        }
    });
    let wants_cron = match mode_raw.as_deref() {
        Some(raw) => ScheduleMode::parse_label(raw) == Some(ScheduleMode::Cron),
        None => current.schedule_mode == ScheduleMode::Cron.as_str(),
    };
    // A field the request does not mention keeps its stored value; switching to
    // interval explicitly requires dropping the expression (a conflict).
    let cron_input = if wants_cron {
        body.cron.clone().or_else(|| current.cron.clone())
    } else {
        body.cron.clone()
    };
    let tz_input = if wants_cron {
        body.cron_tz
            .clone()
            .or_else(|| Some(current.cron_tz.clone()))
    } else {
        body.cron_tz.clone()
    };
    let mode_arg = mode_raw.as_deref().or(Some(current.schedule_mode.as_str()));
    let schedule = resolve_schedule(
        &locale,
        mode_arg,
        cron_input.as_deref(),
        tz_input.as_deref(),
        current.mode == botanalytics::goals::RunMode::Demo.as_str(),
    )?;
    let interval = body
        .interval_seconds
        .map(botanalytics::goals::clamp_interval)
        .unwrap_or_else(|| {
            u64::try_from(current.interval_seconds)
                .unwrap_or(botanalytics::goals::MIN_INTERVAL_SECS)
        });
    let max_failures =
        botanalytics::goals::clamp_max_failures(body.max_failures.unwrap_or_else(|| {
            u32::try_from(current.max_failures).unwrap_or(botanalytics::goals::DEFAULT_MAX_FAILURES)
        }));
    let cron = schedule.cron.clone();
    let updated = diesel::sql_query(
        "UPDATE goal_runs \
            SET schedule_mode = $2, cron = $3, cron_tz = $4, interval_seconds = $5, \
                max_failures = $6, updated_at = NOW() \
          WHERE id = $1::uuid AND status <> 'running'",
    )
    .bind::<diesel::sql_types::Text, _>(&id)
    .bind::<diesel::sql_types::Text, _>(schedule.mode.as_str())
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(cron)
    .bind::<diesel::sql_types::Text, _>(&schedule.cron_tz)
    .bind::<diesel::sql_types::Integer, _>(i32::try_from(interval).unwrap_or(i32::MAX))
    .bind::<diesel::sql_types::Integer, _>(i32::try_from(max_failures).unwrap_or(i32::MAX))
    .execute(&mut conn)
    .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    if updated == 0 {
        return Err(api_error(
            &locale,
            StatusCode::BAD_REQUEST,
            "error-goal-run-schedule-locked",
        ));
    }
    let run: RunRow = diesel::sql_query(format!(
        "{}{} WHERE r.id = $1::uuid",
        super::types::RUN_COLUMNS,
        super::types::RUN_FROM
    ))
    .bind::<diesel::sql_types::Text, _>(&id)
    .get_result::<RunRow>(&mut conn)
    .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    Ok(Json(json!({ "run": run_json(&run) })))
}
