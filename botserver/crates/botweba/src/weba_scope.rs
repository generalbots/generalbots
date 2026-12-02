//! Branch ownership and snapshot adoption for the WebA store (#3078).
//!
//! The published site, its pages and its captured leads belong to exactly one
//! tenant. This module resolves that tenant once at boot and moves a legacy
//! unscoped snapshot into it, so a restart neither loses the site nor lets a
//! form submission land in the nil branch.

use super::*;

/// Branch that owns this deployment's WebA snapshot.
///
/// `WEBA_BRANCH_ID` is never set by any launcher, so the previous default of
/// `Uuid::nil()` made every published form unownable (#3078). Fall back to the
/// branch of the default bot — the same lookup the rest of the suite uses — so
/// a form submission lands in the tenant that owns the page.
pub(crate) fn resolve_branch_from_db() -> Option<Uuid> {
    use diesel::prelude::*;
    #[derive(diesel::QueryableByName)]
    struct BranchRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        branch_id: Uuid,
    }
    let pool = botcore::shared::utils::pool().ok()?;
    let mut conn = pool.get().ok()?;
    diesel::sql_query(
        "SELECT branch_id FROM bots WHERE is_default_for_branch = TRUE \
         ORDER BY created_at ASC LIMIT 1",
    )
    .get_result::<BranchRow>(&mut conn)
    .optional()
    .ok()
    .flatten()
    .map(|row| row.branch_id)
    .filter(|branch| !branch.is_nil())
}

/// Moves a snapshot written under the old nil branch to the resolved owner.
///
/// Sites created before this fix live in the nil row. Without this, resolving
/// the real branch would make them vanish — the very symptom the fix targets.
pub(crate) fn adopt_unscoped_snapshot(store: &dyn WebaStore, branch_id: Uuid) {
    if branch_id.is_nil() {
        return;
    }
    match store.load(branch_id) {
        Ok(Some(_)) => return,
        Ok(None) => {}
        Err(error) => {
            log::error!("WEBA adoption skipped, cannot read branch snapshot: {error}");
            return;
        }
    }
    match store.load(Uuid::nil()) {
        Ok(Some(snapshot)) => {
            if let Err(error) = store.save(branch_id, &snapshot) {
                log::error!("WEBA adoption failed for branch {branch_id}: {error}");
                return;
            }
            log::info!(
                "WEBA adopted the unscoped site snapshot into branch {branch_id} \
                 ({} app(s), {} submission(s))",
                snapshot.apps.len(),
                snapshot.submissions.len()
            );
        }
        Ok(None) => {}
        Err(error) => log::error!("WEBA adoption skipped, cannot read nil snapshot: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn adopts_a_snapshot_written_under_the_nil_branch() {
        let directory = std::env::temp_dir().join(format!("weba-test-{}", Uuid::new_v4()));
        let unscoped = WebaState::with_file_store(&directory, Uuid::nil());
        let app_id = Uuid::new_v4();
        let now = chrono::Utc::now();
        unscoped.apps.write().await.insert(
            app_id,
            WebApp {
                id: app_id,
                name: "Legacy".to_string(),
                slug: "legacy".to_string(),
                description: None,
                template: WebAppTemplate::Blank,
                status: WebAppStatus::Published,
                config: WebAppConfig::default(),
                created_at: now,
                updated_at: now,
            },
        );
        unscoped.persist().await;

        let branch = Uuid::new_v4();
        let store = crate::persistence::FileStore::new(&directory);
        adopt_unscoped_snapshot(&store, branch);

        let adopted = WebaState::with_file_store(&directory, branch);
        assert!(adopted.apps.read().await.contains_key(&app_id));
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn a_nil_branch_never_reads_another_snapshot() {
        let store = crate::persistence::MemoryStore::default();
        adopt_unscoped_snapshot(&store, Uuid::nil());
        assert!(store.load(Uuid::nil()).ok().flatten().is_none());
    }
}
