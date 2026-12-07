//! **Settings → Knowledge** and **Settings → Limits** (#3237, epic #3233).
//!
//! The two screens own the retrieval knobs, the crawler budgets and the per-run
//! caps. Before this module they were `config.csv` rows with no UI, read through
//! a helper that also consulted the process environment; the pipeline now
//! resolves them with [`botcore::kb::settings`], and this module is the only
//! writer.
//!
//! ```text
//! GET  /api/ui/settings/knowledge?bot_id=<uuid>   → resolved values + defaults
//! PUT  /api/ui/settings/knowledge?bot_id=<uuid>   → store the sent fields
//! GET  /api/ui/settings/limits?bot_id=<uuid>
//! PUT  /api/ui/settings/limits?bot_id=<uuid>
//! ```
//!
//! `bot_id` is optional: without it the panel edits the active bot of the
//! caller's workspace branch. A bot outside that branch is refused, so the panel
//! cannot write another tenant's settings.

use axum::{
    extract::{Extension, Query, State},
    http::{HeaderMap, StatusCode},
    response::Json,
    routing::get,
    Router,
};
use botcore::config::ConfigManager;
use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;
use diesel::prelude::*;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

mod panel;

type ApiResult = Result<Json<Value>, (StatusCode, Json<Value>)>;

fn api_error(status: StatusCode, code: &str) -> (StatusCode, Json<Value>) {
    (status, Json(json!({ "error": code })))
}

/// Same gate as the other Settings panels: admin, super-admin, or the single
/// desktop-local owner.
fn require_admin(user: &AuthenticatedUser) -> Result<(), (StatusCode, Json<Value>)> {
    let local_owner = user.metadata.contains_key("desktop_local");
    if user.is_admin() || user.is_super_admin() || local_owner {
        return Ok(());
    }
    Err(api_error(StatusCode::FORBIDDEN, "admin_required"))
}

/// The optional `?bot_id=` of a panel request.
#[derive(Debug, Deserialize)]
struct BotQuery {
    bot_id: Option<Uuid>,
}

/// The bot a panel edits and the branch its rows belong to.
struct Target {
    bot_id: Uuid,
    /// Verified workspace branch; `None` is the global (super-admin) scope.
    branch_id: Option<Uuid>,
}

#[derive(Debug, diesel::QueryableByName)]
struct BotRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    branch_id: Option<Uuid>,
}

/// Resolve the bot under the caller's verified branch claim. A requested bot
/// outside the branch is a 404, not a cross-tenant read.
fn resolve_target(
    state: &Arc<AppState>,
    headers: &HeaderMap,
    requested: Option<Uuid>,
) -> Result<Target, (StatusCode, Json<Value>)> {
    let claimed = botsecurity::tenant::branch_from_claims(headers);
    let branch = claimed.filter(|value| !value.is_nil());
    let mut conn = state
        .conn
        .get()
        .map_err(|err| {
            log::error!("settings: database unavailable: {err}");
            api_error(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
        })?;

    // The branch is bound twice so one statement serves both scopes: a null
    // claim means every branch is addressable (super admin, legacy token).
    let row: Option<BotRow> = match requested {
        Some(bot_id) => diesel::sql_query(
            "SELECT id, branch_id FROM bots \
             WHERE id = $1 AND is_active = true \
               AND ($2::uuid IS NULL OR branch_id = $2)",
        )
        .bind::<diesel::sql_types::Uuid, _>(bot_id)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(branch)
        .get_result(&mut conn)
        .optional(),
        None => diesel::sql_query(
            "SELECT id, branch_id FROM bots \
             WHERE is_active = true \
               AND ($1::uuid IS NULL OR branch_id = $1) \
             ORDER BY created_at ASC LIMIT 1",
        )
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(branch)
        .get_result(&mut conn)
        .optional(),
    }
    .map_err(|err| {
        log::error!("settings: bot lookup failed: {err}");
        api_error(StatusCode::INTERNAL_SERVER_ERROR, "bot_lookup_failed")
    })?;

    match row {
        Some(row) => Ok(Target {
            bot_id: row.id,
            branch_id: row.branch_id.or(branch),
        }),
        None => Err(api_error(StatusCode::NOT_FOUND, "bot_not_found")),
    }
}

/// The rows **Settings** has stored for the bot, and nothing else.
fn stored_rows(state: &Arc<AppState>, target: &Target) -> std::collections::HashMap<String, String> {
    ConfigManager::new(state.conn.clone()).get_stored_settings(&target.bot_id)
}

/// Write the panel's rows under the bot's own branch so the read finds them.
fn write_rows(
    state: &Arc<AppState>,
    target: &Target,
    rows: &[(&'static str, String)],
) -> Result<(), (StatusCode, Json<Value>)> {
    let cfg = ConfigManager::new(state.conn.clone());
    for (key, value) in rows {
        cfg.set_config_with_branch(&target.bot_id, key, value, target.branch_id)
            .map_err(|err| {
                log::error!("settings: writing '{key}' failed: {err}");
                api_error(StatusCode::INTERNAL_SERVER_ERROR, "settings_write_failed")
            })?;
    }
    Ok(())
}

async fn get_knowledge(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Query(query): Query<BotQuery>,
) -> ApiResult {
    require_admin(&user)?;
    let target = resolve_target(&state, &headers, query.bot_id)?;
    let stored = stored_rows(&state, &target);
    Ok(Json(panel::knowledge_payload(target.bot_id, &stored)))
}

async fn put_knowledge(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Query(query): Query<BotQuery>,
    Json(update): Json<panel::KnowledgeUpdate>,
) -> ApiResult {
    require_admin(&user)?;
    let target = resolve_target(&state, &headers, query.bot_id)?;
    // Validate before the first write: a panel that saves five fields and
    // refuses the sixth leaves the operator with a half-applied form.
    let rows = update.rows().map_err(|refused| {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "error": refused.code, "field": refused.field })),
        )
    })?;
    write_rows(&state, &target, &rows)?;
    let stored = stored_rows(&state, &target);
    Ok(Json(panel::knowledge_payload(target.bot_id, &stored)))
}

async fn get_limits(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Query(query): Query<BotQuery>,
) -> ApiResult {
    require_admin(&user)?;
    let target = resolve_target(&state, &headers, query.bot_id)?;
    let stored = stored_rows(&state, &target);
    Ok(Json(panel::limits_payload(target.bot_id, &stored)))
}

async fn put_limits(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Query(query): Query<BotQuery>,
    Json(update): Json<panel::LimitsUpdate>,
) -> ApiResult {
    require_admin(&user)?;
    let target = resolve_target(&state, &headers, query.bot_id)?;
    write_rows(&state, &target, &update.rows())?;
    let stored = stored_rows(&state, &target);
    Ok(Json(panel::limits_payload(target.bot_id, &stored)))
}

/// The two screens this module serves.
pub fn configure_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route(
            "/api/ui/settings/knowledge",
            get(get_knowledge).put(put_knowledge),
        )
        .route("/api/ui/settings/limits", get(get_limits).put(put_limits))
}
