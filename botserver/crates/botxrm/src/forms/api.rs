//! HTTP surface for deterministic form scan/map, human handoff, confirmed
//! tricks, the task queue and the hunt dry-run/apply pair.
//!
//! Every write is branch/org scoped through the shared `branch_ctx` resolver.
//! No route submits a form; `confirm` only records a human-confirmed outcome.

use std::sync::Arc;

use axum::{
    http::{HeaderMap, StatusCode},
    routing::{get, post, put},
    Router,
};
use diesel::prelude::*;
use uuid::Uuid;

use crate::CrateState;

use super::api_autopilot::{loop_tasks, step_task, tick_task};
use super::api_fill::{execute_run, fill_plan};
use super::api_forms::{confirm_run, handoff_form, map_form, scan_form};
use super::api_harvest::harvest_page;
use super::api_hunt::{
    active_prompt, get_harvest_run, hunt_apply, hunt_dry_run, list_harvest_runs, prompt_versions,
    save_prompt,
};
use super::api_profile::{get_profile, put_profile};
use super::api_tasks::{block_task, claim_task, done_task, list_tasks};
use super::api_tricks::list_tricks;

pub fn routes() -> Router<Arc<CrateState>> {
    Router::new()
        .route("/api/xrm/forms/scan", post(scan_form))
        .route("/api/xrm/forms/map", post(map_form))
        .route("/api/xrm/forms/handoff", post(handoff_form))
        .route("/api/xrm/forms/runs/:id/confirm", post(confirm_run))
        .route("/api/xrm/forms/runs/:id/fill-plan", get(fill_plan))
        .route("/api/xrm/forms/runs/:id/execute", post(execute_run))
        .route("/api/xrm/forms/tricks", get(list_tricks))
        .route("/api/xrm/tasks", get(list_tasks))
        .route("/api/xrm/tasks/:id/claim", post(claim_task))
        .route("/api/xrm/tasks/:id/done", post(done_task))
        .route("/api/xrm/tasks/:id/block", post(block_task))
        .route("/api/xrm/profile", get(get_profile).put(put_profile))
        .route("/api/xrm/autopilot/tick", post(tick_task))
        .route("/api/xrm/autopilot/step", post(step_task))
        .route("/api/xrm/autopilot/loop", post(loop_tasks))
        .route("/api/xrm/harvest", post(harvest_page))
        .route("/api/xrm/harvest/runs", get(list_harvest_runs))
        .route("/api/xrm/harvest/runs/:id", get(get_harvest_run))
        .route("/api/xrm/hunt/dry-run", post(hunt_dry_run))
        .route("/api/xrm/hunt/apply", post(hunt_apply))
        .route("/api/xrm/prompts/:slug", get(active_prompt).put(save_prompt))
        .route("/api/xrm/prompts/:slug/versions", get(prompt_versions))
}

pub(super) fn db_err<E: std::fmt::Display>(error: E) -> (StatusCode, String) {
    log::error!("XRM forms database error: {error}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "database error".to_string(),
    )
}

pub(super) fn not_found(what: &str) -> (StatusCode, String) {
    (StatusCode::NOT_FOUND, format!("{what} not found"))
}

pub(super) fn bad_request(message: &str) -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, message.to_string())
}

pub(super) fn org_for_branch(conn: &mut PgConnection, branch_id: Uuid) -> Uuid {
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        org_id: Uuid,
    }
    diesel::sql_query("SELECT org_id FROM branches WHERE id = $1 LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .get_result::<Row>(conn)
        .map(|row| row.org_id)
        .unwrap_or(Uuid::nil())
}

fn default_branch(conn: &mut PgConnection) -> Uuid {
    use crate::schema::bots::dsl::{
        bots as bots_table, branch_id as bot_branch, is_default_for_branch,
    };
    match bots_table
        .filter(is_default_for_branch.eq(true))
        .select(bot_branch)
        .first::<Uuid>(conn)
        .optional()
    {
        Ok(Some(value)) => value,
        _ => Uuid::nil(),
    }
}

pub(super) fn bot_for_branch(conn: &mut PgConnection, branch_id: Uuid) -> Uuid {
    use crate::schema::bots::dsl::{
        bots as bots_table, branch_id as bot_branch, id as bot_id, is_active, is_default_for_branch,
    };
    match bots_table
        .filter(bot_branch.eq(branch_id))
        .filter(is_active.eq(true))
        .order(is_default_for_branch.desc())
        .select(bot_id)
        .first::<Uuid>(conn)
        .optional()
    {
        Ok(Some(value)) => value,
        _ => Uuid::nil(),
    }
}

pub(super) fn scope(headers: &HeaderMap, conn: &mut PgConnection) -> (Uuid, Uuid) {
    let branch_id =
        crate::scope::branch_from_jwt(headers, conn).unwrap_or_else(|| default_branch(conn));
    let org_id = org_for_branch(conn, branch_id);
    (org_id, branch_id)
}
