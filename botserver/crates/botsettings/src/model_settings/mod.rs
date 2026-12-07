//! **Settings → Model** beyond the model choice: sampling temperature, the
//! response cache and the read-only engine values (#3236, epic #3233).
//!
//! ```text
//! GET  /api/ui/settings/model?bot_id=<uuid>   → resolved values, defaults, ranges
//! PUT  /api/ui/settings/model?bot_id=<uuid>   → store the sent fields
//! ```
//!
//! The gate, the verified branch claim and the settings store are
//! [`crate::settings_scope`], shared with **Settings → Knowledge/Limits**
//! (#3237): the same admin gate, the same 404 for a bot outside the caller's
//! branch, and the same `422 {error, field}` for a value the runtime would
//! silently replace.
//!
//! The model/provider/endpoint/API-key fields stay on `/api/llm/config`
//! (#2561): the key lives in Vault, and a second writer would let this panel
//! store a selection the provider never reads.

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

use crate::on_device_ai::launch_plan;
use crate::settings_scope::{
    require_admin, resolve_target, stored_rows, write_rows, ApiResult, BotQuery,
};

mod panel;

async fn get_model(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Query(query): Query<BotQuery>,
) -> ApiResult {
    require_admin(&user)?;
    let target = resolve_target(&state, &headers, query.bot_id)?;
    let stored = stored_rows(&state, &target);
    let stack = botcore::shared::utils::get_stack_path();
    let launch = launch_plan::last_launch();
    Ok(Json(panel::payload(
        target.bot_id,
        &stored,
        &panel::derived_values(&stack, launch.as_ref()),
    )))
}

async fn put_model(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Query(query): Query<BotQuery>,
    Json(update): Json<panel::ModelUpdate>,
) -> ApiResult {
    require_admin(&user)?;
    let target = resolve_target(&state, &headers, query.bot_id)?;
    // Validate before the first write: a form that saves four fields and
    // refuses the fifth leaves half of it applied.
    let rows = update.rows().map_err(|refused| refused.response())?;
    write_rows(&state, &target, &rows)?;
    let stored = stored_rows(&state, &target);
    let stack = botcore::shared::utils::get_stack_path();
    let launch = launch_plan::last_launch();
    Ok(Json(panel::payload(
        target.bot_id,
        &stored,
        &panel::derived_values(&stack, launch.as_ref()),
    )))
}

/// The screen this module serves.
pub fn configure_routes() -> Router<Arc<AppState>> {
    Router::new().route("/api/ui/settings/model", get(get_model).put(put_model))
}
