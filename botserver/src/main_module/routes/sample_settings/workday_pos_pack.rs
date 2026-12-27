//! Branch-scoped POS sample catalog sync for the Store group (#4633).
//!
//! Settings → Sample activation of the `store` group also enables the
//! documented `botsampledata` POS pack for the owner's branch so the seeded
//! `gb-sample-*` products appear in `/api/pos/products`. Turning the group
//! off (or all samples off) clears only those registered rows.

use uuid::Uuid;

#[cfg(feature = "sampledata")]
use super::workday_store::owner_scope;

pub(crate) fn store_group_enabled(groups: &[String]) -> bool {
    groups.iter().any(|group| group == "store")
}

#[cfg(feature = "sampledata")]
fn other_active_store_run(
    pool: &botlib::db_pool::DbPool,
    branch_id: Uuid,
    owner_user_id: Uuid,
) -> bool {
    use diesel::prelude::*;
    use diesel::sql_query;
    use diesel::sql_types::{BigInt, Uuid as SqlUuid};
    #[derive(diesel::QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = BigInt)]
        n: i64,
    }
    let Ok(mut conn) = pool.get() else {
        return false;
    };
    let result = sql_query(
        "SELECT count(*)::bigint AS n FROM sample_workday_runs \
         WHERE source_branch_id = $1 AND owner_user_id <> $2 AND status = 'active' \
         AND enabled_groups ? 'store'",
    )
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlUuid, _>(owner_user_id)
    .get_result::<CountRow>(&mut conn);
    result.map(|row| row.n > 0).unwrap_or(false)
}

#[cfg(feature = "sampledata")]
fn sync_conn(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    should_enable: bool,
) -> Result<(), String> {
    let scope = botsampledata::branch::resolve_scope(conn, branch_id)?;
    if should_enable {
        let report =
            botsampledata::branch::enable_module(conn, &scope, "pos", "sample-workday")?;
        if let Some((_, reason)) = report.skipped.into_iter().next() {
            return Err(reason);
        }
        let rows: usize = report.enabled.iter().map(|(_, count)| *count).sum();
        log::debug!("sample-workday: branch POS sample pack enabled ({rows} rows)");
    } else {
        let report =
            botsampledata::branch::disable_module(conn, branch_id, "pos", false, "sample-workday")?;
        if !report.skipped.is_empty() {
            log::debug!(
                "sample-workday: POS sample clear kept {} edited row(s)",
                report.skipped.len()
            );
        }
    }
    Ok(())
}

#[cfg(feature = "sampledata")]
pub(crate) fn sync_store_group(
    pool: &botlib::db_pool::DbPool,
    owner_user_id: Uuid,
    groups: &[String],
) {
    let should_enable = store_group_enabled(groups);
    let (_, branch) = owner_scope(pool, owner_user_id);
    let Some(branch_id) = branch else {
        log::debug!("sample-workday: owner has no branch for the POS sample pack");
        return;
    };
    if !should_enable && other_active_store_run(pool, branch_id, owner_user_id) {
        log::debug!("sample-workday: another active run still needs the branch POS samples");
        return;
    }
    let mut conn = match pool.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::warn!("sample-workday: POS sample pool unavailable: {error}");
            return;
        }
    };
    if let Err(error) = sync_conn(&mut conn, branch_id, should_enable) {
        log::warn!("sample-workday: POS sample catalog sync failed: {error}");
    }
}

#[cfg(not(feature = "sampledata"))]
pub(crate) fn sync_store_group(
    pool: &botlib::db_pool::DbPool,
    owner_user_id: Uuid,
    groups: &[String],
) {
    let _ = (pool, owner_user_id);
    if store_group_enabled(groups) {
        log::debug!("sample-workday: POS sample pack requires the sampledata feature");
    }
}

#[cfg(test)]
mod tests {
    use super::store_group_enabled;

    #[test]
    fn store_group_toggles_branch_pos_pack() {
        assert!(store_group_enabled(&["store".to_string()]));
        assert!(store_group_enabled(&[
            "collaboration".to_string(),
            "store".to_string()
        ]));
        assert!(!store_group_enabled(&[
            "collaboration".to_string(),
            "work".to_string()
        ]));
        assert!(!store_group_enabled(&[]));
    }
}
