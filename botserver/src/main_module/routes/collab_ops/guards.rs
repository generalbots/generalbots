//! Static guards for the shared operation log (#3716).
//!
//! The durable-revision fix is mostly SQL: an advisory lock, a monotonic upsert
//! and an idempotency column. Those cannot be exercised without a database, so
//! these tests pin the statements that carry the contract and fail when a later
//! edit drops one. The behavioural tests live in `durable_revision_tests`.

use crate::main_module::routes::collab_routes::grants_collab_access;

/// Two-tenant fixture for the pure predicate shared by every ops handler. The
/// role is resolved from verified claims; a foreign tenant has no grant on the
/// id and therefore resolves to `None`.
#[test]
fn ops_access_denies_foreign_and_unknown_roles() {
    let grants = [
        (("tenant-a", "doc-a"), "owner"),
        (("tenant-a", "doc-shared"), "editor"),
        (("tenant-b", "doc-b"), "owner"),
    ];
    let role_for = |tenant: &str, doc: &str| {
        grants
            .iter()
            .find(|((t, d), _)| *t == tenant && *d == doc)
            .map(|(_, role)| *role)
    };
    assert!(grants_collab_access(role_for("tenant-a", "doc-a")));
    assert!(grants_collab_access(role_for("tenant-a", "doc-shared")));
    assert!(!grants_collab_access(role_for("tenant-a", "doc-b")));
    assert!(!grants_collab_access(role_for("tenant-b", "doc-a")));
    assert!(!grants_collab_access(None));
    assert!(!grants_collab_access(Some("administrator")));
}

/// Static guard: every ops handler must gate on `has_collab_access` inside its
/// own body, so a handler copied without the guard fails this test.
#[test]
fn every_ops_handler_is_access_checked() {
    for (src, name) in [
        (include_str!("submit.rs"), "submit_op"),
        (include_str!("sync.rs"), "list_ops"),
        (include_str!("sync.rs"), "sync_ops"),
        (include_str!("list_conflicts.rs"), "list_conflicts"),
        (include_str!("list_conflicts.rs"), "resolve_conflict"),
        (include_str!("list_conflicts.rs"), "list_actors"),
        (include_str!("list_conflicts.rs"), "ops_state"),
    ] {
        let marker = format!("pub async fn {name}(");
        assert!(src.contains(&marker), "{name} handler missing");
        let from = src.find(&marker).unwrap_or(0);
        let tail = &src[from..];
        let next = tail[marker.len()..]
            .find("pub async fn")
            .map(|offset| marker.len() + offset)
            .unwrap_or(tail.len());
        assert!(
            tail[..next].contains("has_collab_access("),
            "{name} is missing the access guard"
        );
    }
}

/// The append must be serialised on the resource and must not lower the
/// converged revision. Both are SQL statements, so the guard reads them.
#[test]
fn durable_sequence_is_serialised_and_monotonic() {
    let helpers = include_str!("read_current_version.rs");
    assert!(
        helpers.contains("pg_advisory_xact_lock(hashtextextended($1, 0))"),
        "the resource lock is gone: two replicas can share a revision again"
    );
    assert!(
        helpers.contains("GREATEST(collab_resource_state.current_version, $3)"),
        "the state upsert can move the durable revision backwards"
    );
    assert!(
        helpers.contains("COALESCE(MAX(lamport_ts), 0)"),
        "the stamp no longer clears the log, so two conflicts can share a stamp"
    );
    let submit = include_str!("submit.rs");
    assert!(submit.contains("lock_resource(tx"), "submit is unlocked");
    assert!(
        submit.contains("find_stored_op("),
        "a retried submission is appended a second time"
    );
}

/// A reconnect must be able to ask whether its cursor is still replayable.
#[test]
fn reconnect_endpoint_is_registered() {
    assert!(
        include_str!("list_conflicts.rs")
            .contains(".route(\"/api/collab/ops/sync\", get(sync_ops))"),
        "the sync route is not registered"
    );
    let sync = include_str!("sync.rs");
    assert!(sync.contains("\"resync_required\""));
    assert!(sync.contains("has_more"));
}

/// The idempotency key exists in storage, not only in the handler.
#[test]
fn migration_declares_the_idempotency_key() {
    let sql = include_str!("../../../../migrations/6.9.99-collab-durable-revision/up.sql");
    assert!(sql.contains("client_op_id"));
    assert!(sql.contains("uq_collab_ops_client_op"));
    assert!(sql.contains("idx_collab_ops_replay"));
}

/// A snapshot taken from an old revision must not become the newest snapshot.
#[test]
fn snapshot_commit_is_conditional() {
    let versions = include_str!("../collab_routes/snapshot.rs");
    assert!(
        versions.contains("SnapshotError::Stale"),
        "the snapshot commit ignores the caller's base version"
    );
    assert!(versions.contains("lock_resource(tx"), "snapshot commit is unlocked");
}

/// `sync_ops` must read its revision and log bounds from one MVCC snapshot, so
/// a concurrent submit cannot answer with a mixed page.
#[test]
fn sync_reads_state_in_one_repeatable_read_transaction() {
    let sync = include_str!("sync.rs");
    assert!(sync.contains("fn read_sync_snapshot("));
    assert!(
        sync.contains("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ"),
        "sync reads are no longer pinned to one snapshot"
    );
    let helper_start = sync.find("fn read_sync_snapshot(").unwrap_or(0);
    let helper_end = sync.find("\n/// `GET /api/collab/ops?").unwrap_or(sync.len());
    let helper = &sync[helper_start..helper_end];
    for call in [
        "read_current_version(",
        "read_max_lamport(",
        "read_oldest_lamport(",
        "cursor_is_shared(",
        "load_ops(",
    ] {
        assert!(
            helper.contains(call),
            "read_sync_snapshot no longer reads {call} inside the transaction"
        );
    }
    let handler_start = sync.find("pub async fn sync_ops(").unwrap_or(0);
    let handler = &sync[handler_start..];
    assert!(
        handler.contains("read_sync_snapshot("),
        "sync_ops bypasses the single-snapshot reader"
    );
}

/// Snapshot rows must persist the durable revision they were committed at.
#[test]
fn snapshots_record_the_durable_revision() {
    let migration =
        include_str!("../../../../migrations/7.0.9-collab-version-revision/up.sql");
    assert!(migration.contains("ADD COLUMN IF NOT EXISTS revision BIGINT"));
    assert!(migration.contains("idx_collab_versions_revision"));
    let down = include_str!("../../../../migrations/7.0.9-collab-version-revision/down.sql");
    assert!(down.contains("DROP COLUMN IF EXISTS revision"));
    let snapshot = include_str!("../collab_routes/snapshot.rs");
    assert!(snapshot.contains("content_hash, name, revision"));
    assert!(snapshot.contains(".bind::<BigInt, _>(version)"));
    let versions = include_str!("../collab_routes/versions.rs");
    assert!(versions.contains("content_hash, name, revision, created_at"));
    assert!(versions.contains("revision: Some(revision)"));
    assert!(versions.contains("pub revision: Option<i64>"));
    assert!(versions.contains("pub(crate) revision: Option<i64>"));
}
