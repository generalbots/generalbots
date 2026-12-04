//! Non-superuser role for the read-only SQL runner (#3171).
//!
//! The runner inherits the bootstrap `DATABASE_URL`, which is normally the
//! cluster superuser. A "read-only" statement executed by that role can still
//! read server files (`pg_read_file`), every other tenant's catalogs
//! (`pg_authid`, `pg_stat_activity`) and anything else the superuser may touch.
//! The statement policy already refuses those functions and catalogues; this
//! module removes the privilege itself: reads execute as a dedicated NOLOGIN
//! role that only has `USAGE` on `public` and `SELECT` on its tables.
//!
//! Ordering matters and is deliberate:
//!
//! 1. the setup statements are DDL/DCL (`CREATE ROLE`, `GRANT`,
//!    `ALTER DEFAULT PRIVILEGES`) and PostgreSQL refuses them inside a
//!    read-only transaction, so they run **before** `BEGIN TRANSACTION READ
//!    ONLY` in their own implicit transaction;
//! 2. `SET LOCAL ROLE gb_sql_reader` runs inside the read-only transaction
//!    (`SET` is allowed there) and is reverted by the `ROLLBACK` that always
//!    closes it, so a pooled connection never returns with the restricted role
//!    active.
//!
//! A setup failure or a failed role switch aborts the read: the runner never
//! falls back to executing the statement as the bootstrap superuser.

/// The role reads execute as. `NOLOGIN`: it can never open its own session.
pub(super) const READER_ROLE: &str = "gb_sql_reader";

/// Creates the role only when it is absent, so the batch is idempotent. A
/// pre-existing role is clamped back to the same non-privileged attributes: a
/// role that already exists with LOGIN, SUPERUSER, CREATEDB, CREATEROLE or
/// BYPASSRLS must never be the identity a read runs as.
const CREATE_ROLE_SQL: &str = "\
DO $gb_sql_reader$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_catalog.pg_roles WHERE rolname = 'gb_sql_reader') THEN
        CREATE ROLE gb_sql_reader NOLOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS;
    ELSIF EXISTS (
        SELECT 1 FROM pg_catalog.pg_roles
        WHERE rolname = 'gb_sql_reader'
          AND (rolsuper OR rolcreatedb OR rolcreaterole OR rolbypassrls OR rolcanlogin)
    ) THEN
        ALTER ROLE gb_sql_reader NOLOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS;
    END IF;
END
$gb_sql_reader$";

/// `USAGE` on the tenant schema, so `SELECT` on its tables is reachable.
const SCHEMA_USAGE_SQL: &str = "GRANT USAGE ON SCHEMA public TO gb_sql_reader";

/// `SELECT` on every existing table and view of the tenant schema.
const TABLE_SELECT_SQL: &str = "GRANT SELECT ON ALL TABLES IN SCHEMA public TO gb_sql_reader";

/// `SELECT` on tables the bootstrap role creates later (bot tables are created
/// by the same `DATABASE_URL` role, so this keeps the grant current without
/// re-running the setup on every read).
const DEFAULT_SELECT_SQL: &str =
    "ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT SELECT ON TABLES TO gb_sql_reader";

/// Switches the current transaction to the restricted reader role.
pub(super) const SET_READER_ROLE_SQL: &str = "SET LOCAL ROLE gb_sql_reader";

/// The setup statements, in execution order. Pure data: no connection and no
/// environment, so a test can assert the exact privilege surface.
pub(super) fn setup_statements() -> [&'static str; 4] {
    [
        CREATE_ROLE_SQL,
        SCHEMA_USAGE_SQL,
        TABLE_SELECT_SQL,
        DEFAULT_SELECT_SQL,
    ]
}

/// The setup statements as one `batch_execute` string (executed before the
/// read-only transaction starts).
pub(super) fn setup_batch() -> String {
    let mut batch = setup_statements().join(";\n");
    batch.push(';');
    batch
}

/// Databases whose role setup already succeeded in this process. Keyed by the
/// resolved per-bot URL (memory only); a failure is never cached, so the next
/// read retries.
fn setup_cache() -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

fn setup_done(db_url: &str) -> bool {
    setup_cache()
        .lock()
        .map(|cache| cache.contains(db_url))
        .unwrap_or(false)
}

fn mark_setup_done(db_url: &str) {
    if let Ok(mut cache) = setup_cache().lock() {
        cache.insert(db_url.to_string());
    }
}

/// Drops the cached success for a database (the role was dropped, a grant was
/// revoked, or `SET LOCAL ROLE` failed), so the next read re-runs the setup.
pub(super) fn invalidate_setup(db_url: &str) {
    if let Ok(mut cache) = setup_cache().lock() {
        cache.remove(db_url);
    }
}

/// Serialises the first-time setup for a database. Two concurrent first reads
/// would both see the role missing and race on `CREATE ROLE`; the loser would
/// fail that read for no reason. Cached databases never wait on this gate.
fn setup_gate() -> &'static std::sync::Mutex<()> {
    static GATE: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
    GATE.get_or_init(|| std::sync::Mutex::new(()))
}

/// Ensures [`READER_ROLE`] exists with read access to the tenant schema.
///
/// The connection must still be the bootstrap role here: role creation and
/// grants need the privileges of that role. Any failure is returned, never
/// swallowed — the caller must abort the read instead of running it with the
/// bootstrap privileges.
pub(super) fn ensure_reader_role(
    client: &mut postgres::Client,
    db_url: &str,
) -> Result<(), String> {
    if setup_done(db_url) {
        return Ok(());
    }

    let _gate = match setup_gate().lock() {
        Ok(gate) => gate,
        // A previous setup panicked while holding the gate; the mutex state is
        // still usable and the setup below is idempotent.
        Err(poisoned) => poisoned.into_inner(),
    };

    if setup_done(db_url) {
        return Ok(());
    }

    client.batch_execute(&setup_batch()).map_err(|error| {
        log::warn!("database sql runner: could not prepare role {READER_ROLE}: {error}");
        format!("Could not prepare the read-only database role: {error}")
    })?;

    mark_setup_done(db_url);
    log::debug!("database sql runner: role {READER_ROLE} has SELECT on schema public");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_is_a_four_statement_list_without_terminators() {
        let statements = setup_statements();
        assert_eq!(statements.len(), 4);
        for statement in statements {
            let trimmed = statement.trim();
            assert!(!trimmed.is_empty(), "setup statement must not be empty");
            assert!(
                !trimmed.ends_with(';'),
                "statement must not carry its own terminator: {trimmed}"
            );
        }
    }

    #[test]
    fn setup_batch_terminates_every_statement() {
        let batch = setup_batch();
        assert!(batch.trim_end().ends_with(';'), "batch must be terminated");
        for statement in setup_statements() {
            assert!(
                batch.contains(statement),
                "batch is missing a setup statement: {statement}"
            );
        }
    }

    #[test]
    fn role_creation_is_idempotent_and_never_a_login_role() {
        let create = setup_statements()[0];
        assert!(create.contains("IF NOT EXISTS"));
        assert!(create.contains("pg_catalog.pg_roles"));
        assert!(create.contains("rolname = 'gb_sql_reader'"));
        assert!(create.contains("CREATE ROLE gb_sql_reader NOLOGIN"));
        assert!(create.contains("ALTER ROLE gb_sql_reader NOLOGIN"));
        // The clamp covers a role that already exists with elevated attributes.
        for attribute in ["NOSUPERUSER", "NOCREATEDB", "NOCREATEROLE", "NOBYPASSRLS"] {
            assert!(
                create.contains(attribute),
                "role creation must set {attribute}"
            );
        }
    }

    #[test]
    fn grants_are_read_only_on_the_tenant_schema() {
        let batch = setup_batch();
        for statement in [
            "GRANT USAGE ON SCHEMA public TO gb_sql_reader",
            "GRANT SELECT ON ALL TABLES IN SCHEMA public TO gb_sql_reader",
            "ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT SELECT ON TABLES TO gb_sql_reader",
        ] {
            assert!(batch.contains(statement), "missing grant: {statement}");
        }

        // No write grant and no grant option may ever appear here. (The role
        // attributes NOSUPERUSER/NOCREATEDB/... are asserted above and are the
        // opposite of an escalation.)
        for forbidden in [
            "GRANT ALL",
            "ALL PRIVILEGES",
            "GRANT INSERT",
            "GRANT UPDATE",
            "GRANT DELETE",
            "GRANT TRUNCATE",
            "WITH GRANT OPTION",
        ] {
            assert!(
                !batch.to_uppercase().contains(forbidden),
                "setup must not grant {forbidden}"
            );
        }
    }

    #[test]
    fn every_setup_statement_names_the_reader_role() {
        for statement in setup_statements() {
            assert!(
                statement.contains(READER_ROLE),
                "statement does not name {READER_ROLE}: {statement}"
            );
        }
        assert!(SET_READER_ROLE_SQL.contains(READER_ROLE));
    }

    #[test]
    fn the_role_switch_is_transaction_local() {
        assert_eq!(SET_READER_ROLE_SQL, "SET LOCAL ROLE gb_sql_reader");
        assert!(SET_READER_ROLE_SQL.starts_with("SET LOCAL ROLE "));
        // `SET ROLE` without LOCAL would leak the restricted role into the
        // pooled connection's next request.
        assert!(!SET_READER_ROLE_SQL
            .to_uppercase()
            .contains("SESSION AUTHORIZATION"));
    }

    #[test]
    fn setup_batch_has_no_session_authorization_escape() {
        assert!(!setup_batch()
            .to_uppercase()
            .contains("SESSION AUTHORIZATION"));
    }
}
