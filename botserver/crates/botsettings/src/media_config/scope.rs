//! The bot a Settings → Media request edits, and the store it reads/writes.
//!
//! Mirrors the resolver the Knowledge/Limits panels use (#3237): the requested
//! bot must belong to the caller's verified workspace branch, and the write
//! goes to that bot's own branch so the generation-time reader finds it again.
//! Without `?bot_id=` the panel edits one active bot of the branch — the media
//! keys the retired `config.csv` carried were per bot, so there is no
//! stack-wide value to edit.

use super::*;
use axum::http::HeaderMap;
use botcore::config::ConfigManager;
use diesel::prelude::*;

/// The bot a panel edits and the branch its rows belong to.
pub(super) struct Target {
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
pub(super) fn resolve(
    state: &Arc<AppState>,
    headers: &HeaderMap,
    requested: Option<Uuid>,
) -> Result<Target, (StatusCode, Json<Value>)> {
    let branch = botsecurity::tenant::branch_from_claims(headers).filter(|value| !value.is_nil());
    let mut conn = state.conn.get().map_err(|err| {
        log::error!("media settings: database unavailable: {err}");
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
        log::error!("media settings: bot lookup failed: {err}");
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

/// The rows **Settings** has stored for the bot, plus the stack defaults it
/// inherits — the same view the generation-time reader gets.
pub(super) fn stored(state: &Arc<AppState>, target: &Target) -> std::collections::HashMap<String, String> {
    ConfigManager::new(state.conn.clone()).get_stored_settings(&target.bot_id)
}

/// Write the panel's rows under the bot's own branch so the read finds them.
pub(super) fn write_rows(
    state: &Arc<AppState>,
    target: &Target,
    rows: &[(&'static str, String)],
) -> Result<(), (StatusCode, Json<Value>)> {
    let cfg = ConfigManager::new(state.conn.clone());
    for (key, value) in rows {
        cfg.set_config_with_branch(&target.bot_id, key, value, target.branch_id)
            .map_err(|err| {
                log::error!("media settings: writing '{key}' failed: {err}");
                api_error(StatusCode::INTERNAL_SERVER_ERROR, "settings_write_failed")
            })?;
    }
    Ok(())
}
