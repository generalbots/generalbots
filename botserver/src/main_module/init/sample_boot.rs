//! Optional demo fixtures run only after migrations and the sample-data opt-in.
use botcore::shared::utils::DbPool;
use log::{info, warn};

pub(super) fn seed(pool: &DbPool) {
    // PRODUCTION GUARD: demo data is a debug-build switch only
    // (`GB_ALLOW_SAMPLEDATA=1`); a release build never reads it.
    if botlib::dev_env_present!("GB_ALLOW_SAMPLEDATA") {
        botsampledata::seed_all(pool);

        match with_sample_scope(pool, |conn, sample| {
            crate::apps::integration_catalog::seed_demo_integrations(conn, sample)
                .map_err(|error| error.to_string())
        }) {
            Ok(Some(rows)) => info!("botsampledata: Integrations fixture added {rows} rows"),
            Ok(None) => warn!("botsampledata: Integrations sample scope unavailable"),
            Err(_) => warn!("botsampledata: Integrations sample seed failed"),
        }

        #[cfg(feature = "social")]
        if let Ok(mut conn) = pool.get() {
            match botsocial::seed_sample_social(&mut conn) {
                Ok(Some(rows)) => info!("botsampledata: Social fixture added {rows} rows"),
                Ok(None) => warn!("botsampledata: Social sample scope unavailable"),
                Err(_) => warn!("botsampledata: Social sample seed failed"),
            }
        }

        #[cfg(feature = "settings")]
        match with_sample_scope(pool, |conn, sample| {
            let scope = botsettings::sample_fixture::SampleSettingsScope::for_sample_tenant(
                sample.org_id, sample.branch_id, sample.bot_id, sample.user_id,
            );
            botsettings::sample_fixture::seed_sample_fixture(conn, &scope)
        }) {
            Ok(Some(())) => info!("botsampledata: Settings fixture ready"),
            Ok(None) => warn!("botsampledata: Settings sample scope unavailable"),
            Err(_) => warn!("botsampledata: Settings sample seed failed"),
        }

        #[cfg(feature = "people")]
        match with_sample_scope(pool, |conn, sample| {
            botpeople::seed_people_fixture(
                conn, sample.org_id, sample.bot_id, sample.branch_id, sample.user_id,
            )
        }) {
            Ok(Some(rows)) => info!("botsampledata: People MVP fixture inserted {rows} rows"),
            Ok(None) => warn!("botsampledata: People MVP fixture skipped (sample scope unavailable)"),
            Err(error) => warn!("botsampledata: People MVP fixture failed: {error}"),
        }

        // #4790 — the Workspace MVP fixture lives with the
        // Workspace domain so its schema contract stays close to
        // the handlers. Run it after the common sample seed has
        // established the deterministic tenant rows. Builds that
        // omit the Workspace app retain the common Home/Roadmap
        // seed above and do not pull this domain in.
        #[cfg(feature = "workspaces")]
        if let Ok(mut conn) = pool.get() {
            let sample = botsampledata::sample::SampleScope::build();
            let scope = botworkspaces::WorkspaceSeedScope {
                org_id: sample.org_id,
                branch_id: sample.branch_id,
                bot_id: sample.bot_id,
                user_id: sample.user_id,
            };
            if let Err(e) = botworkspaces::seed_sample_workspace(&mut conn, &scope) {
                warn!("botsampledata: Workspace MVP fixture seeding failed: {e}");
            } else {
                info!("botsampledata: Workspace MVP fixture seeded");
            }
        }

        // #4784 — Vault metadata, shares and audit history belong
        // to the same deterministic sample tenant. Secret values
        // remain in Vault KV and are only written by the explicit
        // admin fixture endpoint.
        if let Ok(mut conn) = pool.get() {
            match crate::vault::fixture::seed_sample_tenant(&mut conn) {
                Ok(Some(outcome)) => info!(
                    "botsampledata: Vault MVP fixture seeded ({} items, {} shares, {} events)",
                    outcome.items_inserted,
                    outcome.shares_inserted,
                    outcome.events_inserted
                ),
                Ok(None) => warn!("botsampledata: Vault MVP fixture skipped (sample tenant unavailable)"),
                Err(e) => warn!("botsampledata: Vault MVP fixture seeding failed: {e}"),
            }
        }
    } else {
        info!("botsampledata: DB demo seeding skipped (GB_ALLOW_SAMPLEDATA not set)");
    }
}

fn with_sample_scope<T>(
    pool: &DbPool,
    seed: impl FnOnce(&mut diesel::PgConnection, &botsampledata::sample::SampleScope) -> Result<T, String>,
) -> Result<Option<T>, String> {
    use diesel::prelude::*;
    use diesel::sql_types::{Bool, Uuid as SqlUuid};

    #[derive(QueryableByName)]
    struct ScopeCheck {
        #[diesel(sql_type = Bool)]
        ready: bool,
    }

    // seed_all logs failures and returns (). Verify the dedicated identities
    // together before writing, even when the common seed only partly ran.
    let sample = botsampledata::sample::SampleScope::build();
    let mut conn = pool.get().map_err(|error| error.to_string())?;
    let check = diesel::sql_query(
        "SELECT EXISTS (
            SELECT 1 FROM organizations o
            JOIN branches b ON b.org_id = o.org_id AND b.tenant_id = o.tenant_id
            JOIN bots t ON t.branch_id = b.id AND t.org_id = o.org_id AND t.tenant_id = o.tenant_id
            JOIN user_organizations m ON m.org_id = o.org_id
            JOIN users u ON u.id = m.user_id
            WHERE o.tenant_id = $1 AND o.org_id = $2 AND b.id = $3 AND t.id = $4 AND u.id = $5
        ) AS ready",
    )
    .bind::<SqlUuid, _>(sample.tenant_id)
    .bind::<SqlUuid, _>(sample.org_id)
    .bind::<SqlUuid, _>(sample.branch_id)
    .bind::<SqlUuid, _>(sample.bot_id)
    .bind::<SqlUuid, _>(sample.user_id)
    .get_result::<ScopeCheck>(&mut conn)
    .map_err(|error| error.to_string())?;
    if !check.ready {
        return Ok(None);
    }
    seed(&mut conn, &sample).map(Some)
}
