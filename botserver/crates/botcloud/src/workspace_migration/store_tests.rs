//! Run with a disposable PostgreSQL database and --ignored.
use super::{store, tests_support};
use diesel::{connection::SimpleConnection, r2d2::ConnectionManager};

#[test]
#[ignore = "requires MIGRATION_TEST_DATABASE_URL pointing to disposable PostgreSQL"]
fn stale_actions_cannot_overwrite_a_pause_or_recreate_a_removed_job() {
    let url = std::env::var("MIGRATION_TEST_DATABASE_URL").expect("disposable PostgreSQL URL");
    let pool = crate::DbPool::builder()
        .max_size(1)
        .build(ConnectionManager::new(url))
        .expect("test pool");
    pool.get()
        .expect("test connection")
        .batch_execute(
            "SET search_path = pg_temp, pg_catalog;
             CREATE TEMP TABLE cloud_workspace_migrations
               (id uuid PRIMARY KEY, org_id uuid, branch_id uuid, workspace_id uuid,
                plan_revision text, phase text, paused boolean, payload jsonb,
                created_at timestamptz, updated_at timestamptz);
             CREATE TEMP TABLE cloud_workspace_migration_events
               (id uuid PRIMARY KEY, job_id uuid, actor_id uuid, action text,
                payload jsonb, created_at timestamptz);
             CREATE TEMP TABLE cloud_workspace_migration_manifests
               (job_id uuid, sha256 text, manifest jsonb, created_at timestamptz,
                PRIMARY KEY(job_id, sha256));",
        )
        .expect("temporary tables");
    let original = tests_support::make_job(tests_support::source().seller_id);
    let scope = &original.source;
    let load = || {
        store::load_job(
            &pool,
            scope.org_id,
            scope.branch_id,
            scope.workspace_id,
            original.id,
        )
        .expect("load")
    };
    assert!(store::save_job(&pool, &original, None).expect("create"));
    let mut first = load().expect("first reader");
    let stale = load().expect("second reader");
    let prior = serde_json::to_value(&stale).expect("snapshot");
    first
        .pause(tests_support::owner(), tests_support::t0())
        .expect("pause");
    assert!(store::save_job(&pool, &first, Some(&prior)).expect("record pause"));
    assert!(!store::save_job(&pool, &stale, Some(&prior)).expect("stale action"));
    assert!(!store::save_job(&pool, &original, None).expect("duplicate creation"));
    assert!(load().expect("paused job").paused);
    assert_eq!(
        store::load_audit_events(&pool, original.id)
            .expect("audit")
            .len(),
        first.audit.len()
    );
    pool.get()
        .expect("connection")
        .batch_execute("DELETE FROM pg_temp.cloud_workspace_migrations")
        .expect("remove fixture");
    assert!(!store::save_job(&pool, &stale, Some(&prior)).expect("removed job"));
    assert!(load().is_none());
}
