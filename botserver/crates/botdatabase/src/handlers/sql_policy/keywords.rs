//! Keyword and catalog-function policy for the database SQL runner (#3171).
//!
//! The keyword lists are deliberately narrow. A statement runs only when its
//! leading verb is on [`READ_VERBS`] or [`MUTATION_VERBS`], and PostgreSQL does
//! not allow DDL/DCL inside a subquery, so "starts with SELECT but turns into
//! DDL" cannot exist in a single statement. What *can* hide inside a read is:
//!
//! * nested DML — a data-modifying CTE or an explained write (`DELETE`,
//!   `UPDATE`, `INSERT`, `MERGE`);
//! * `SELECT ... INTO`, which creates a table;
//! * `EXPLAIN ANALYZE`, which executes the explained statement;
//! * catalog functions with filesystem, process or dynamic-SQL powers.
//!
//! Denying only those keeps ordinary identifiers usable: a column called
//! `start`, `close`, `comment`, `copy` or `security` is a read, not a command.
//! Together with the `BEGIN TRANSACTION READ ONLY` transaction this is what
//! PostgreSQL will also refuse, so a policy miss cannot commit a write.

/// Statement verbs the runner executes as a read.
pub(super) const READ_VERBS: &[&str] = &[
    "select", "with", "values", "explain", "show", "fetch", "table",
];

/// Plain DML verbs the Database app may run intentionally. They remain
/// administrator-only and are re-checked against [`MUTATION_FORBIDDEN`].
pub(super) const MUTATION_VERBS: &[&str] = &["insert", "update", "delete"];

/// Keywords that may never appear anywhere inside a read statement.
pub(super) const READ_FORBIDDEN: &[&str] = &[
    // Nested DML: `WITH x AS (DELETE ...)`, `WITH x AS (UPDATE ...)`,
    // `EXPLAIN ANALYZE DELETE ...`, `SELECT ... FOR UPDATE`.
    "insert", "update", "delete", "merge", // `SELECT ... INTO new_table` is DDL.
    "into",
];

/// Keywords forbidden inside an intentional DML statement. Only reserved words
/// that can never be a column name are listed: the statement already reached
/// this path with a plain `INSERT`/`UPDATE`/`DELETE` verb, one statement only,
/// and every denied catalog function is refused separately.
pub(super) const MUTATION_FORBIDDEN: &[&str] = &[
    "alter", "create", "drop", "truncate", "grant", "revoke", "merge",
];

/// `EXPLAIN ANALYZE` executes the statement it explains, so `ANALYZE` is
/// refused inside an `EXPLAIN` statement. Outside `EXPLAIN` the word can only
/// be an identifier (a column or table called `analyze`).

/// Catalog functions that must not be reachable from the runner, matched
/// exactly (case-insensitively through the lexer).
pub(super) const DENIED_FUNCTIONS: &[&str] = &[
    // Large objects are read/written on the server filesystem.
    "lo_import",
    "lo_export",
    "lo_unlink",
    "lo_creat",
    "lo_create",
    "lo_from_bytea",
    "lo_put",
    // Sequence and GUC mutation.
    "set_config",
    "nextval",
    "setval",
    // Dynamic SQL: the argument is executed by the server.
    "query_to_xml",
    "query_to_xmlschema",
    "query_to_xml_and_xmlschema",
    "cursor_to_xml",
    "cursor_to_xmlschema",
    // Server filesystem metadata.
    "pg_stat_file",
    "pg_current_logfile",
    "pg_stat_statements_reset",
    "postgres_fdw_disconnect",
    "postgres_fdw_disconnect_all",
];

/// Prefixes of `pg_*` families that only make sense for a superuser: file
/// access, process control, WAL/replication and background-worker orchestration.
pub(super) const DENIED_FUNCTION_PREFIXES: &[&str] = &[
    "pg_read_",
    "pg_write_",
    "pg_ls_",
    "pg_file_",
    "pg_execute_",
    "pg_terminate_",
    "pg_cancel_",
    "pg_reload_",
    "pg_rotate_",
    "pg_promote",
    "pg_switch_",
    "pg_wal_replay",
    "pg_create_",
    "pg_drop_",
    "pg_copy_",
    "pg_export_",
    "pg_import_",
    "pg_restore_",
    "pg_backup_",
    "pg_start_backup",
    "pg_stop_backup",
    "pg_replication_origin_",
    "pg_logical_emit_",
    "pg_advisory_",
    "pg_stat_reset",
    "pg_sleep",
    "postgres_fdw_",
    "dblink",
];

/// Whether (`leading_verb`, `word`) is the `EXPLAIN ANALYZE` execution form.
pub(super) fn executes_via_explain_analyze(leading_verb: &str, word: &str) -> bool {
    leading_verb == "explain" && word == "analyze"
}

/// Cluster catalogs that expose credentials (password verifiers) to the
/// superuser connection the runner inherits. These are denied by name while the
/// endpoint still shares `DATABASE_URL` credentials; a restricted role per
/// tenant database is the durable fix.
pub(super) const DENIED_RELATIONS: &[&str] = &["pg_authid", "pg_shadow"];

/// Whether a function name is in the denied set. Both the exact list and the
/// prefixes are checked, so a newly installed overload of the same family
/// stays blocked.
pub(super) fn is_denied_function(name: &str) -> bool {
    DENIED_FUNCTIONS.contains(&name)
        || DENIED_FUNCTION_PREFIXES
            .iter()
            .any(|prefix| name.starts_with(prefix))
}
