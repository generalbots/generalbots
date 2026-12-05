//! POST-time rules for a goal run (#3223/#3225), kept out of the handler so
//! `handlers.rs` stays inside the file-size limit.

use axum::http::StatusCode;
use botcore::i18n::Locale;
use diesel::prelude::*;
use uuid::Uuid;

use super::types::{api_error, api_error_db, ApiError, CreateBody, KrValues};

/// Refuses a second `running` run for the same key result with 409. The
/// partial unique index repeats this check in the database, so the error is
/// also produced when two requests race past this read.
pub(super) fn ensure_no_active_run(
    conn: &mut diesel::PgConnection,
    key_result: Option<Uuid>,
    locale: &Locale,
) -> Result<(), ApiError> {
    let Some(key_result) = key_result else {
        return Ok(());
    };
    let active = botanalytics::goals::running_run_for_key_result(conn, key_result)
        .map_err(|error| api_error_db(locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    match active {
        Some(_) => Err(api_error(
            locale,
            StatusCode::CONFLICT,
            "error-goal-run-already-active",
        )),
        None => Ok(()),
    }
}

/// True when the key result already carries a metric source (#3216).
pub(super) fn key_result_has_source(
    conn: &mut diesel::PgConnection,
    key_result: Uuid,
    locale: &Locale,
) -> Result<bool, ApiError> {
    let scope = botanalytics::goals::key_result_tenancy(conn, key_result)
        .map_err(|error| api_error_db(locale, StatusCode::INTERNAL_SERVER_ERROR, error))?
        .ok_or_else(|| {
            api_error(
                locale,
                StatusCode::BAD_REQUEST,
                "error-goal-run-key-result-required",
            )
        })?;
    Ok(botanalytics::goals::key_result_has_source(
        conn,
        scope.org_id,
        scope.branch_id,
        key_result,
    ))
}

/// Default demo step: a tenth of the distance so a demo still terminates.
pub(super) fn demo_step(conn: &mut diesel::PgConnection, body: &CreateBody) -> f64 {
    if let Some(step) = body.step_value {
        if step > 0.0 {
            return step;
        }
    }
    let values = diesel::sql_query(
        "SELECT start_value::double precision AS start_value, \
                target_value::double precision AS target_value \
           FROM okr_key_results WHERE id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(body.key_result_id.unwrap_or_else(Uuid::nil))
    .get_result::<KrValues>(conn)
    .map_err(|error| log::debug!("key result lookup failed: {error}"))
    .ok();
    match values {
        Some(values) if values.target_value != values.start_value => {
            ((values.target_value - values.start_value) / 10.0).abs().max(0.01)
        }
        _ => 1.0,
    }
}

/// An instruction only ever reaches a demo run: a real run chooses nothing.
pub(super) fn demo_instruction(body: &CreateBody, demo: bool) -> Option<String> {
    if !demo {
        return None;
    }
    body.instruction
        .clone()
        .filter(|value| !value.trim().is_empty())
}
