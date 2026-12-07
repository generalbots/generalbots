//! The scope, the gate and the store every Settings panel shares (#3237, #3236,
//! epic #3233).
//!
//! Four rules were written once per panel and drifted; they live here now:
//!
//! 1. **The gate** — admin, super-admin or the single desktop-local owner.
//! 2. **The bot** — resolved under the caller's verified branch claim. A bot
//!    outside that branch is a 404, never a cross-tenant read.
//! 3. **The read** — only what Settings has stored for that bot
//!    ([`ConfigManager::get_stored_settings`]), so a variable left in a unit
//!    file cannot shadow or invent a value.
//! 4. **The write** — under the bot's own branch, the same branch the read
//!    prefers, so a panel cannot save a value the runtime then ignores.
//!
//! Validation is not here: a panel decides what it accepts and returns a
//! [`Refused`] for a value the runtime would silently replace. This module only
//! turns that into the `422 {error, field}` body every screen sends.

use std::collections::HashMap;
use std::sync::Arc;

use axum::{
    http::{HeaderMap, StatusCode},
    response::Json,
};
use botcore::config::ConfigManager;
use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;
use diesel::prelude::*;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

/// Every panel handler answers either the panel body or a typed error.
pub type ApiResult = Result<Json<Value>, (StatusCode, Json<Value>)>;

/// The error body shape all Settings panels share: a stable code, nothing else
/// (no database text, no path).
pub fn api_error(status: StatusCode, code: &str) -> (StatusCode, Json<Value>) {
    (status, Json(json!({ "error": code })))
}

/// Same gate as every other Settings panel: admin, super-admin, or the single
/// desktop-local owner.
pub fn require_admin(user: &AuthenticatedUser) -> Result<(), (StatusCode, Json<Value>)> {
    let local_owner = user.metadata.contains_key("desktop_local");
    if user.is_admin() || user.is_super_admin() || local_owner {
        return Ok(());
    }
    Err(api_error(StatusCode::FORBIDDEN, "admin_required"))
}

/// A request field a panel refuses, with the code the UI turns into a hint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    /// Wire name of the field (`cache_threshold`, `temperature`, …).
    pub field: &'static str,
    /// Stable error code (`invalid_cache_threshold`, …).
    pub code: &'static str,
}

impl Refused {
    pub fn new(field: &'static str, code: &'static str) -> Self {
        Self { field, code }
    }

    /// `422 {error, field}`: the value is well-formed but the runtime would not
    /// honour it, so storing it would be a silent lie.
    pub fn response(self) -> (StatusCode, Json<Value>) {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "error": self.code, "field": self.field })),
        )
    }
}

/// The optional `?bot_id=` of a panel request.
#[derive(Debug, Deserialize)]
pub struct BotQuery {
    pub bot_id: Option<Uuid>,
}

/// The bot a panel edits and the branch its rows belong to.
pub struct Target {
    pub bot_id: Uuid,
    /// Verified workspace branch; `None` is the global (super-admin) scope.
    pub branch_id: Option<Uuid>,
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
pub fn resolve_target(
    state: &Arc<AppState>,
    headers: &HeaderMap,
    requested: Option<Uuid>,
) -> Result<Target, (StatusCode, Json<Value>)> {
    let claimed = botsecurity::tenant::branch_from_claims(headers);
    let branch = claimed.filter(|value| !value.is_nil());
    let mut conn = state.conn.get().map_err(|err| {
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

/// The rows Settings has stored for the bot, and nothing else.
pub fn stored_rows(state: &Arc<AppState>, target: &Target) -> HashMap<String, String> {
    ConfigManager::new(state.conn.clone()).get_stored_settings(&target.bot_id)
}

/// Write the panel's rows under the bot's own branch so the read finds them.
pub fn write_rows(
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

/// Which of `keys` the operator has actually stored, so a panel can mark a
/// field as inherited rather than set.
pub fn stored_flags(stored: &HashMap<String, String>, keys: &[&str]) -> HashMap<String, bool> {
    keys.iter()
        .map(|key| ((*key).to_string(), stored.contains_key(*key)))
        .collect()
}
