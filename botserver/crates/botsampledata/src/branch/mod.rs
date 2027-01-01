//! Branch-scoped, reversible sample data (#3382).
//!
//! `botsampledata` already seeds a dedicated demo tenant on boot. This module
//! adds the explicit operator workflow the issue asks for: pick a branch,
//! preview the packs, enable them and later purge exactly what was created.
//!
//! Every row is deterministic (UUID v5 from branch + module + key), so
//! re-running `enable` is idempotent, and every row is registered in
//! `sample_data_objects` with a content hash. `disable` never scans a business
//! table for names: it deletes only registered row ids, reports rows edited
//! after the seed, and leaves referenced rows in place.
//!
//! Packs that would create outbound effects or real money (mail sends,
//! campaigns and checkout/payment surfaces) are deliberately refused. The
//! Automations fixture is supported only as inactive metadata (paused
//! schedules, skipped outcomes and one simulated local webhook outcome); no
//! trigger, send or paid call runs.

pub mod cli;
mod common;
pub(crate) mod learn;
mod layers;
mod overlays;
mod pos_pack;
mod seed;
mod store;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
mod overlay_tests;

#[cfg(test)]
mod collab_fixture_tests;

use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::Uuid as SqlUuid;
use diesel::OptionalExtension;
use uuid::Uuid;

use crate::sample::{
    ensure_sample_scope, SAMPLE_BOT_ID, SAMPLE_BRANCH_ID, SAMPLE_ORG_ID, SAMPLE_USER_ID,
};

/// Stable marker written to every run and ledger row. Cleanup keys on this.
pub const MARKER: &str = "gb-sample";

/// Text shown by the CLI and stored on the run row.
pub const BANNER: &str =
    "DEMO DATA: rows are tagged gb-sample; disable removes only registered sample rows.";

mod inventory;
pub use inventory::{module_for, AppPack, ModuleSpec, PackStatus, APP_INVENTORY, MODULES};
pub use layers::{classification_for, AppClassification, PackLayer, APP_LAYERS};
pub use overlays::{
    disable_overlay, enable_overlay, is_overlay_module, overlay_for, overlay_names, LocalizedLabel,
    OverlaySpec, OVERLAYS,
};
pub use pos_pack::{disable_module, enable_module};
pub use seed::EnableReport;
pub use store::PurgeReport;

/// The operator-selected branch resolved to the scope columns the packs need.
#[derive(Debug, Clone)]
pub struct PackScope {
    pub branch_id: Uuid,
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub user_id: Uuid,
    pub org_str: String,
    pub bot_str: String,
    pub user_str: String,
}

/// Resolve the branch to an org/bot/user scope. The sample branch is created
/// on demand; a real branch must already exist. A branch without a bot is an
/// operator error, not a reason to fall back to another tenant.
pub fn resolve_scope(conn: &mut PgConnection, branch_id: Uuid) -> Result<PackScope, String> {
    if branch_id == SAMPLE_BRANCH_ID {
        let sample = ensure_sample_scope(conn)?;
        return Ok(PackScope {
            branch_id: sample.branch_id,
            org_id: sample.org_id,
            bot_id: sample.bot_id,
            user_id: sample.user_id,
            org_str: sample.org_id.to_string(),
            bot_str: sample.bot_id.to_string(),
            user_str: sample.user_id.to_string(),
        });
    }
    real_scope(conn, branch_id)
}

/// Read-only scope resolution for `preview`: the sample branch is not created
/// just to print a zero count.
pub fn preview_scope(conn: &mut PgConnection, branch_id: Uuid) -> Result<PackScope, String> {
    if branch_id == SAMPLE_BRANCH_ID {
        return Ok(PackScope {
            branch_id: SAMPLE_BRANCH_ID,
            org_id: SAMPLE_ORG_ID,
            bot_id: SAMPLE_BOT_ID,
            user_id: SAMPLE_USER_ID,
            org_str: SAMPLE_ORG_ID.to_string(),
            bot_str: SAMPLE_BOT_ID.to_string(),
            user_str: SAMPLE_USER_ID.to_string(),
        });
    }
    real_scope(conn, branch_id)
}

fn real_scope(conn: &mut PgConnection, branch_id: Uuid) -> Result<PackScope, String> {
    let org_id = first_uuid(
        conn,
        "SELECT org_id AS id FROM branches WHERE id = $1",
        branch_id,
    )?
    .ok_or_else(|| format!("branch {branch_id} does not exist"))?;
    let bot_id = first_uuid(
        conn,
        "SELECT id FROM bots WHERE branch_id = $1 ORDER BY is_default_for_branch DESC, created_at ASC LIMIT 1",
        branch_id,
    )?
    .ok_or_else(|| format!("branch {branch_id} has no bot; create a bot before seeding"))?;
    let user_id = first_uuid(
        conn,
        "SELECT user_id AS id FROM user_organizations WHERE org_id = $1 ORDER BY joined_at ASC LIMIT 1",
        org_id,
    )?
    .unwrap_or(Uuid::nil());

    Ok(PackScope {
        branch_id,
        org_id,
        bot_id,
        user_id,
        org_str: org_id.to_string(),
        bot_str: bot_id.to_string(),
        user_str: user_id.to_string(),
    })
}

/// Boot hook for the dedicated demo tenant. Unlike explicit CLI enable,
/// startup must never reactivate a run disabled by the operator.
pub(crate) fn seed_sample_lists(
    conn: &mut PgConnection,
    demo: &crate::db::Scopes,
) -> Result<(), String> {
    use diesel::sql_types::Text;

    if demo.branch_id != SAMPLE_BRANCH_ID
        || demo.bot_id != SAMPLE_BOT_ID
        || demo.org_id != SAMPLE_ORG_ID
    {
        return Err("refusing Lists startup seed outside the sample tenant".to_string());
    }
    let scope = preview_scope(conn, SAMPLE_BRANCH_ID)?;
    common::atomic(conn, |conn| {
        sql_query(
            "INSERT INTO sample_data_runs (id, marker, branch_id, banner, enabled_by) \
             VALUES ($1, $2, $3, $4, 'lists-startup') \
             ON CONFLICT (marker, branch_id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(run_id(scope.branch_id))
        .bind::<Text, _>(MARKER)
        .bind::<SqlUuid, _>(scope.branch_id)
        .bind::<Text, _>(BANNER)
        .execute(conn)
        .map_err(|error| format!("lists startup run: {error}"))?;
        let run = first_uuid(
            conn,
            "SELECT id FROM sample_data_runs WHERE branch_id = $1 \
             AND marker = 'gb-sample' AND status = 'enabled' FOR UPDATE",
            scope.branch_id,
        )?;
        match run {
            Some(id) => common::seed(conn, &scope, id, "lists"),
            None => Ok(0),
        }
    })
    .map(|_| ())
}

/// Deterministic run id: one run per branch, so repeated toggles reuse it.
pub fn run_id(branch_id: Uuid) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("{MARKER}:run:{branch_id}").as_bytes(),
    )
}

/// Deterministic row id: re-seeding the same branch never duplicates a row.
pub fn row_id(branch_id: Uuid, module: &str, key: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("{MARKER}:{branch_id}:{module}:{key}").as_bytes(),
    )
}

/// Short branch suffix for visible sample identifiers.
pub fn branch_suffix(branch_id: Uuid) -> String {
    branch_id.simple().to_string()[..8].to_string()
}

fn first_uuid(conn: &mut PgConnection, sql: &str, branch_id: Uuid) -> Result<Option<Uuid>, String> {
    use diesel::sql_types::Nullable;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = Nullable<SqlUuid>)]
        id: Option<Uuid>,
    }
    let row: Option<Row> = sql_query(sql)
        .bind::<SqlUuid, _>(branch_id)
        .get_result(conn)
        .optional()
        .map_err(|e| e.to_string())?;
    Ok(row.and_then(|row| row.id))
}

#[cfg(test)]
mod kyc_pg;
#[cfg(test)]
mod recovery_tests;
