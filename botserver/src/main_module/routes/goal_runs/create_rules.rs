//! POST-time rules for a goal run (#3223/#3225), kept out of the handler so
//! `handlers.rs` stays inside the file-size limit.

use std::sync::Arc;

use axum::http::StatusCode;
use botautotask::program::lookup::{resolve_name, ProgramLookup, SourceOpsReader};
use botautotask::program::ProgramName;
use botcore::i18n::Locale;
use botcore::shared::state::AppState;
use diesel::prelude::*;
use uuid::Uuid;

use crate::main_module::git_bot_monitor::GitBotSourceOps;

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
            ((values.target_value - values.start_value) / 10.0)
                .abs()
                .max(0.01)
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

/// Bot that owns the goals rows a run writes. Both `okr_objectives` and
/// `okr_key_results` carry `bot_id`; the key result wins when the run names
/// one, because its program must come from that bot's repository.
pub(super) fn goal_bot_id(
    conn: &mut diesel::PgConnection,
    objective_id: Uuid,
    key_result_id: Option<Uuid>,
    locale: &Locale,
) -> Result<Uuid, ApiError> {
    #[derive(diesel::QueryableByName)]
    struct BotRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        bot_id: Uuid,
    }
    let (query, id) = match key_result_id {
        Some(id) => ("SELECT bot_id FROM okr_key_results WHERE id = $1", id),
        None => (
            "SELECT bot_id FROM okr_objectives WHERE id = $1",
            objective_id,
        ),
    };
    diesel::sql_query(query)
        .bind::<diesel::sql_types::Uuid, _>(id)
        .get_result::<BotRow>(conn)
        .optional()
        .map_err(|error| api_error_db(locale, StatusCode::INTERNAL_SERVER_ERROR, error))?
        .map(|row| row.bot_id)
        .ok_or_else(|| api_error(locale, StatusCode::BAD_REQUEST, "error-goal-run-not-found"))
}

/// Fingerprint a real run is bound to (#3229). It is the committed source of
/// `tool:<name>` in the bot's git-owned `.gbdialog`; storing it at creation
/// time is what keeps the executor from failing closed with `program_stale`
/// on every checkpoint. A program that is not in the repository is refused
/// here, before a run row exists.
pub(super) async fn bind_program_hash(
    state: &Arc<AppState>,
    bot_id: Uuid,
    program_name: &str,
) -> Result<String, &'static str> {
    let sources = GitBotSourceOps::new(state.conn.clone());
    let raw = format!("tool:{program_name}");
    let lookup = tokio::task::spawn_blocking(move || match ProgramName::parse(&raw) {
        Ok(name) => resolve_name(&SourceOpsReader::new(&sources, bot_id), &name),
        Err(_) => ProgramLookup::InvalidRef { detail: raw },
    })
    .await;
    match lookup {
        Ok(ProgramLookup::InRepo(program)) => Ok(program.content_hash),
        Ok(ProgramLookup::NotInRepo { .. } | ProgramLookup::InvalidRef { .. }) => {
            Err("error-goal-run-program-invalid")
        }
        Ok(ProgramLookup::Missing { .. }) | Err(_) => Err("error-goal-run-program-missing"),
    }
}
