//! Runtime resolution of per-run caps (#1696).
//!
//! The arithmetic lives in the dependency-free `caps` module (unit-tested
//! standalone). This module owns the lookup order that both streaming paths
//! must share:
//!
//! 1. the platform default, no cap;
//! 2. the bot's stored settings `run-max-tokens` / `run-max-seconds`
//!    (**Settings → Limits**, [`botcore::kb::settings::run_limits`]);
//! 3. the most restrictive non-zero policy across the user's RBAC groups.
//!
//! There is no deployment-wide environment override: the old `GB_RUN_MAX_*`
//! variables are gone (#3237). Group policies can only tighten, never raise, so
//! a tenant admin cannot bypass a workspace limit through a bot override.

use std::sync::Arc;

use botcore::shared::state::AppState;
use diesel::prelude::*;
use uuid::Uuid;

use super::caps::RunCaps;

#[derive(Debug, diesel::QueryableByName)]
struct PolicyRow {
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::BigInt>)]
    max_tokens: Option<i64>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::BigInt>)]
    max_seconds: Option<i64>,
}

fn group_policy(state: &Arc<AppState>, user_id: Uuid) -> Option<PolicyRow> {
    let mut conn = state.conn.get().ok()?;
    diesel::sql_query(
        "SELECT min(NULLIF(p.max_tokens, 0))::bigint AS max_tokens, \
                min(NULLIF(p.max_seconds, 0))::bigint AS max_seconds \
         FROM group_cap_policies p \
         JOIN rbac_groups g ON g.name = p.group_name \
         JOIN rbac_user_groups ug ON ug.group_id = g.id \
         WHERE ug.user_id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .get_result::<PolicyRow>(&mut conn)
    .ok()
}

/// Resolves the effective caps for one chat run.
#[must_use]
pub fn resolve_for_run(state: &Arc<AppState>, bot_uuid: Uuid, user_id: Uuid) -> RunCaps {
    let policy = group_policy(state, user_id);
    let platform = RunCaps::platform_default().restrict_to(
        policy
            .as_ref()
            .and_then(|row| row.max_tokens)
            .and_then(|value| u64::try_from(value).ok()),
        policy
            .as_ref()
            .and_then(|row| row.max_seconds)
            .and_then(|value| u64::try_from(value).ok()),
    );
    // Settings → Limits: the stored cap, else the platform default. The retired
    // file and the environment are not consulted (#3237).
    let limits = botcore::kb::settings::run_limits(bot_uuid, &state.conn);
    let caps = RunCaps::from_settings(limits, platform);
    log::info!(
        "run caps resolved: max_tokens={} max_seconds={} (bot {}, group t={} s={})",
        caps.max_tokens,
        caps.max_seconds,
        bot_uuid,
        platform.max_tokens,
        platform.max_seconds
    );
    caps
}
