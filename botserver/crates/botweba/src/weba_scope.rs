//! Branch ownership and snapshot adoption for the WebA store (#3078).
//!
//! The published site, its pages and its captured leads belong to exactly one
//! tenant. The site row itself records that tenant ([`SiteOwner`]): a caller's
//! verified branch must agree with it, and the anonymous public form writes to
//! the site's branch — never to a process-wide "oldest default bot" branch.

use super::*;

/// Tenant that owns one site. `branch_id` scopes every CRM write and campaign
/// attribution made on behalf of the site; `org_id` is the owning
/// organization, resolved from the branch when the site was created.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SiteOwner {
    pub branch_id: Uuid,
    pub org_id: Uuid,
}

/// Resolves the tenant a site belongs to from the site row itself (#3078).
///
/// `app_*` is the mutable site row, `site_*` the published snapshot frozen at
/// publish time (used when a legacy row has no owner), and `process_branch`
/// the store's own branch — the last resort for sites created before the site
/// row carried an owner.
pub(crate) fn resolve_site_owner(
    app_branch: Uuid,
    app_org: Uuid,
    site_branch: Uuid,
    site_org: Uuid,
    process_branch: Uuid,
) -> SiteOwner {
    let branch_id = [app_branch, site_branch, process_branch]
        .into_iter()
        .find(|branch| !branch.is_nil())
        .unwrap_or(Uuid::nil());
    let org_id = if app_org.is_nil() { site_org } else { app_org };
    SiteOwner { branch_id, org_id }
}

/// Branch that owns this deployment's WebA snapshot store.
///
/// `WEBA_BRANCH_ID` is never set by any launcher, so the previous default of
/// `Uuid::nil()` made every published form unownable (#3078). Fall back to the
/// branch of the default bot — the same lookup the rest of the suite uses — so
/// a form always has a non-nil fallback instead of answering 409.
///
/// This is the *store* branch (which snapshot a single process loads). It is
/// **not** the owner of a site: every site row carries its own `branch_id`
/// (see [`SiteOwner`]), because one process serves all tenants.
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

/// Owning organization of a branch (#3078). Stamped on a new site row so the
/// owner is readable without another lookup; the branch stays the scope used
/// for every write.
pub(crate) fn owner_org_from_db(branch_id: Uuid) -> Option<Uuid> {
    if branch_id.is_nil() {
        return None;
    }
    use diesel::prelude::*;
    #[derive(diesel::QueryableByName)]
    struct OrgRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        org_id: Uuid,
    }
    let pool = botcore::shared::utils::pool().ok()?;
    let mut conn = pool.get().ok()?;
    diesel::sql_query("SELECT org_id FROM branches WHERE id = $1 LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .get_result::<OrgRow>(&mut conn)
        .optional()
        .ok()
        .flatten()
        .map(|row| row.org_id)
        .filter(|org| !org.is_nil())
}

/// Branch of the caller of a handler (#3078): the verified JWT claim first,
/// then the authenticated identity's user/CRM binding. `None` for an anonymous
/// request, which is expected for the public form path.
pub(crate) fn requester_branch(headers: &axum::http::HeaderMap) -> Option<Uuid> {
    botsecurity_core::scope::branch_from_claim(headers).or_else(|| {
        let pool = botcore::shared::utils::pool().ok()?;
        botsecurity_core::scope::branch_from_jwt_pool(headers, pool)
    })
}

/// Tenant that owns a site a caller is creating (#3078): the caller's verified
/// branch and organization, with the organization resolved from the branch
/// when the credential carries no `org_id` (opaque suite tokens).
pub(crate) fn requester_owner(headers: &axum::http::HeaderMap) -> SiteOwner {
    let branch_id = requester_branch(headers).unwrap_or_else(Uuid::nil);
    let org_id = botsecurity_core::tenant::org_from_claims(headers)
        .filter(|org| !org.is_nil())
        .or_else(|| owner_org_from_db(branch_id))
        .unwrap_or_else(Uuid::nil);
    SiteOwner { branch_id, org_id }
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
                branch_id: Uuid::nil(),
                org_id: Uuid::nil(),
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

    /// #3078 — two branches with sites must never share an owner: each site
    /// row resolves to its own branch, so its CRM records land there.
    #[test]
    fn two_sites_resolve_their_own_tenant() {
        let process = Uuid::new_v4();
        let first_branch = Uuid::new_v4();
        let first_org = Uuid::new_v4();
        let second_branch = Uuid::new_v4();
        let second_org = Uuid::new_v4();

        let first = resolve_site_owner(first_branch, first_org, Uuid::nil(), Uuid::nil(), process);
        let second =
            resolve_site_owner(second_branch, second_org, Uuid::nil(), Uuid::nil(), process);

        assert_eq!(
            first,
            SiteOwner {
                branch_id: first_branch,
                org_id: first_org
            }
        );
        assert_eq!(
            second,
            SiteOwner {
                branch_id: second_branch,
                org_id: second_org
            }
        );
        assert_ne!(first.branch_id, second.branch_id);
        assert_ne!(first.branch_id, process);
        assert_ne!(second.branch_id, process);
    }

    /// A site created before the owner column existed has no branch: the
    /// published snapshot is consulted next, and only then the process branch.
    #[test]
    fn a_legacy_site_falls_back_to_its_snapshot_then_the_store() {
        let process = Uuid::new_v4();
        let snapshot_branch = Uuid::new_v4();
        let snapshot_org = Uuid::new_v4();

        let from_snapshot = resolve_site_owner(
            Uuid::nil(),
            Uuid::nil(),
            snapshot_branch,
            snapshot_org,
            process,
        );
        assert_eq!(from_snapshot.branch_id, snapshot_branch);
        assert_eq!(from_snapshot.org_id, snapshot_org);

        let unscoped =
            resolve_site_owner(Uuid::nil(), Uuid::nil(), Uuid::nil(), Uuid::nil(), process);
        assert_eq!(unscoped.branch_id, process);
        assert!(unscoped.org_id.is_nil());
    }
}
