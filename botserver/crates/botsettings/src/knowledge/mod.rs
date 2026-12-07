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
//! caller's workspace branch. The gate, the branch claim and the store are
//! [`crate::settings_scope`], shared with every other Settings panel.

use axum::{
    extract::{Extension, Query, State},
    http::HeaderMap,
    response::Json,
    routing::get,
    Router,
};
use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;
use std::sync::Arc;

use crate::settings_scope::{
    require_admin, resolve_target, stored_rows, write_rows, ApiResult, BotQuery,
};

mod panel;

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
    let rows = update.rows().map_err(|refused| refused.response())?;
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
