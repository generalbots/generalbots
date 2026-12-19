//! Additive PostgreSQL schema constants for scale coordination tables (#4559-#4572).
//!
//! The SQL file lives in `botserver/migrations/6.10.12-scale-coordination/`.
//! Keeping the statement list here lets an offline test assert the migration
//! is additive and uses idempotent DDL without touching a live database.

pub const MIGRATION_NAME: &str = "6.10.12-scale-coordination";

pub const HYPERSCALE_MIGRATION_NAME: &str = "6.10.14-hyperscale-cells";

pub const HYPERSCALE_TABLES: &[&str] = &[
    "scale_cells",
    "scale_cell_tenant_assignments",
    "scale_cell_revocation_epochs",
    "scale_partition_sequences",
    "scale_partitioned_event_log",
];

/// #4617 cell/partitioned-outbox migration must also stay additive so N/N-1
/// replicas can read the schema during rollout.
pub fn validate_hyperscale_up_sql(sql: &str) -> Result<(), String> {
    validate_additive_up_sql(sql)?;
    for table in HYPERSCALE_TABLES {
        if !sql.contains(&format!("CREATE TABLE IF NOT EXISTS {table}")) {
            return Err(format!("hyperscale migration is missing additive table {table}"));
        }
    }
    Ok(())
}

pub const SCALE_TABLES: &[&str] = &[
    "scale_event_log",
    "scale_sessions",
    "scale_revocations",
    "scale_csrf_tokens",
    "scale_rate_limits",
    "scale_subscriptions",
    "scale_jobs",
    "scale_job_attempts",
    "scale_vm_placements",
    "scale_hosts",
    "scale_runs",
    "scale_run_events",
    "scale_terminal_chunks",
    "scale_machines",
    "scale_assignments",
    "scale_audit_log",
];

/// Return `Err` when an additive migration contains destructive DDL. The
/// expand–migrate–contract rule keeps old replicas readable during upgrades.
pub fn validate_additive_up_sql(sql: &str) -> Result<(), String> {
    let upper = sql.to_ascii_uppercase();
    for forbidden in ["DROP TABLE", "DROP COLUMN", "TRUNCATE ", "DELETE FROM"] {
        if upper.contains(forbidden) {
            return Err(format!("destructive statement not allowed in additive up migration: {forbidden}"));
        }
    }
    if !upper.contains("CREATE TABLE IF NOT EXISTS") {
        return Err("additive migration must create tables idempotently".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_list_is_unique_and_additive_guard_rejects_drops() {
        let mut sorted = SCALE_TABLES.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), SCALE_TABLES.len());
        assert!(validate_additive_up_sql("CREATE TABLE IF NOT EXISTS x (id TEXT);").is_ok());
        assert!(validate_additive_up_sql("DROP TABLE x;").is_err());
    }

    #[test]
    fn hyperscale_migration_is_additive_and_complete() {
        let sql = include_str!("../../../migrations/6.10.14-hyperscale-cells/up.sql");
        assert!(validate_hyperscale_up_sql(sql).is_ok());
        let down = include_str!("../../../migrations/6.10.14-hyperscale-cells/down.sql");
        for table in HYPERSCALE_TABLES {
            assert!(down.contains(&format!("DROP TABLE IF EXISTS {table};")));
        }
        assert_eq!(HYPERSCALE_MIGRATION_NAME, "6.10.14-hyperscale-cells");
    }
}
