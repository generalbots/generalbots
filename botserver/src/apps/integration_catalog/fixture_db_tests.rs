//! Run with a migrated test database. Every fixture table is shadowed by a
//! temporary copy before any writes, and the entire transaction rolls back.
use super::*;
use botsampledata::sample::{SAMPLE_BOT_ID, SAMPLE_BRANCH_ID, SAMPLE_ORG_ID, SAMPLE_USER_ID};
use diesel::connection::SimpleConnection;

#[test]
#[ignore = "requires INTEGRATIONS_TEST_DATABASE_URL"]
fn sample_is_inert_repeatable_and_local() -> Result<(), Box<dyn std::error::Error>> {
    let url = std::env::var("INTEGRATIONS_TEST_DATABASE_URL")?;
    let mut conn = PgConnection::establish(&url)?;
    let scope = ConnectionScope {
        user_id: SAMPLE_USER_ID,
        org_id: SAMPLE_ORG_ID,
        branch_id: SAMPLE_BRANCH_ID,
        bot_id: SAMPLE_BOT_ID,
    };
    assert!(sample_scope(&scope));
    assert!(!sample_scope(&ConnectionScope {
        branch_id: Uuid::nil(),
        ..scope.clone()
    }));

    conn.test_transaction::<_, diesel::result::Error, _>(|conn| {
        conn.batch_execute(
            "CREATE TEMP TABLE integration_connections (LIKE public.integration_connections INCLUDING ALL);
             CREATE TEMP TABLE connectors (LIKE public.connectors INCLUDING ALL);
             CREATE TEMP TABLE etl_jobs (LIKE public.etl_jobs INCLUDING ALL);
             CREATE TEMP TABLE api_keys (LIKE public.api_keys INCLUDING ALL);
             CREATE TEMP TABLE webhooks (LIKE public.webhooks INCLUDING ALL);
             CREATE TEMP TABLE webhook_deliveries (LIKE public.webhook_deliveries INCLUDING ALL);
             SET LOCAL search_path TO pg_temp, pg_catalog;",
        )?;
        let mut sample = botsampledata::sample::SampleScope::build();
        sample.branch_id = Uuid::nil();
        assert!(seed_demo_integrations(conn, &sample).is_err());
        sample.branch_id = SAMPLE_BRANCH_ID;
        assert_eq!(seed_demo_integrations(conn, &sample)?, 9);
        assert_eq!(seed_demo_integrations(conn, &sample)?, 0);
        assert_eq!(seed_rows(conn, &scope)?.total(), 0);
        let source = shared_id(&scope, "connector-source");
        let job = shared_id(&scope, "etl-job");
        assert_eq!(preview_sample(conn, &scope, Uuid::nil(), false)?, 0);
        assert_eq!(preview_sample(conn, &scope, source, false)?, 1);
        assert_eq!(preview_sample(conn, &scope, job, true)?, 1);
        conn.batch_execute(
            "DO $$ BEGIN
                IF EXISTS (SELECT FROM connectors WHERE is_active OR schedule <> 'manual')
                   OR EXISTS (SELECT FROM integration_connections WHERE status <> 'revoked')
                   OR EXISTS (SELECT FROM api_keys WHERE is_active)
                   OR EXISTS (SELECT FROM webhooks WHERE is_active)
                   OR (SELECT count(*) FROM webhook_deliveries WHERE response_code IN (200, 502)) <> 2
                   OR (SELECT count(*) FROM connectors WHERE endpoints #>> '{0,sample_row,sku}' = 'GB-4746') <> 2
                THEN RAISE EXCEPTION 'Unexpected Integrations sample state';
                END IF;
            END $$;",
        )?;
        Ok(())
    });
    Ok(())
}
