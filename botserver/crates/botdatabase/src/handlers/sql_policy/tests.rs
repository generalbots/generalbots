//! Adversarial regression corpus for the read-only SQL runner (#3171).
//!
//! Every case below either reached production as a "read" or is a variant of
//! one that did. The policy is lexical, so each test pins both the verdict and
//! the reason, and the accept cases pin that ordinary reads still work.

use super::{classify, classify_read, SqlPolicyError, StatementKind};

fn rejection(query: &str) -> SqlPolicyError {
    match classify(query) {
        Ok(kind) => panic!("expected rejection, got {kind:?} for: {query}"),
        Err(error) => error,
    }
}

#[test]
fn rejects_data_modifying_common_table_expressions() {
    for query in [
        "WITH x AS (DELETE FROM users RETURNING *) SELECT * FROM x",
        "WITH x AS (UPDATE users SET a = 1 RETURNING *) SELECT * FROM x",
        "WITH x AS (INSERT INTO t VALUES (1) RETURNING *) SELECT * FROM x",
        "WITH RECURSIVE x AS (DELETE FROM t RETURNING id) SELECT * FROM x",
        "/* leading */ WITH x AS (DELETE FROM t RETURNING *) SELECT * FROM x",
        "-- leading\nWITH x AS (DELETE FROM t RETURNING *) SELECT * FROM x",
        "WITH x AS (WITH y AS (DELETE FROM t RETURNING *) SELECT * FROM y) SELECT * FROM x",
    ] {
        assert!(
            matches!(rejection(query), SqlPolicyError::ForbiddenKeyword(_)),
            "must be a forbidden keyword: {query}"
        );
    }
}

#[test]
fn rejects_explain_analyze_and_explained_writes() {
    for query in [
        "EXPLAIN ANALYZE DELETE FROM users",
        "EXPLAIN (ANALYZE, BUFFERS) UPDATE users SET a = 1",
        "EXPLAIN ANALYZE VERBOSE INSERT INTO t VALUES (1)",
        "EXPLAIN DELETE FROM users",
        "EXPLAIN (FORMAT JSON) DELETE FROM users",
    ] {
        assert!(classify(query).is_err(), "must be rejected: {query}");
    }
}

#[test]
fn rejects_select_into() {
    for query in [
        "SELECT * INTO evil FROM users",
        "SELECT id INTO TEMP evil FROM users",
        "SELECT * INTO UNLOGGED evil FROM users",
    ] {
        assert_eq!(
            rejection(query),
            SqlPolicyError::ForbiddenKeyword("into".to_string()),
            "must reject SELECT INTO: {query}"
        );
    }
}

#[test]
fn rejects_superuser_catalog_functions() {
    for (query, function) in [
        ("SELECT pg_read_file('/etc/passwd')", "pg_read_file"),
        (
            "SELECT pg_read_binary_file('/etc/passwd')",
            "pg_read_binary_file",
        ),
        ("SELECT pg_write_file('/tmp/pwn', 'x')", "pg_write_file"),
        ("SELECT pg_ls_dir('/')", "pg_ls_dir"),
        ("SELECT pg_ls_waldir()", "pg_ls_waldir"),
        (
            "SELECT pg_execute_server_program('id', false)",
            "pg_execute_server_program",
        ),
        ("SELECT pg_terminate_backend(1234)", "pg_terminate_backend"),
        ("SELECT pg_sleep(10)", "pg_sleep"),
        ("SELECT pg_advisory_lock(1)", "pg_advisory_lock"),
        ("SELECT pg_stat_file('/etc/passwd')", "pg_stat_file"),
        ("SELECT pg_current_logfile()", "pg_current_logfile"),
        ("SELECT lo_export(1, '/tmp/x')", "lo_export"),
        ("SELECT nextval('users_id_seq')", "nextval"),
        (
            "SELECT set_config('search_path', 'evil', false)",
            "set_config",
        ),
        (
            "SELECT dblink_exec('dbname=x', 'DELETE FROM t')",
            "dblink_exec",
        ),
        (
            "SELECT query_to_xml('DELETE FROM t', true, true, '')",
            "query_to_xml",
        ),
    ] {
        assert_eq!(
            rejection(query),
            SqlPolicyError::ForbiddenFunction(function.to_string()),
            "must reject function call: {query}"
        );
    }
}

#[test]
fn rejects_qualified_and_quoted_function_names() {
    for query in [
        "SELECT pg_catalog.pg_read_file('/etc/passwd')",
        "SELECT \"pg_read_file\"('/etc/passwd')",
        "SELECT pg_catalog.\"pg_read_file\"('/etc/passwd')",
        "SELECT PG_READ_FILE('/etc/passwd')",
        "SELECT pg_catalog.pg_ls_dir ('/')",
        "SELECT coalesce(pg_read_file('/etc/passwd'), '')",
    ] {
        assert!(
            matches!(rejection(query), SqlPolicyError::ForbiddenFunction(_)),
            "must reject qualified or quoted call: {query}"
        );
    }
}

#[test]
fn rejects_cluster_credential_catalogues() {
    for (query, relation) in [
        ("SELECT rolpassword FROM pg_authid", "pg_authid"),
        ("SELECT * FROM pg_shadow", "pg_shadow"),
        ("SELECT * FROM pg_catalog.pg_authid", "pg_authid"),
        ("SELECT * FROM pg_catalog.\"pg_shadow\"", "pg_shadow"),
    ] {
        assert_eq!(
            rejection(query),
            SqlPolicyError::ForbiddenRelation(relation.to_string()),
            "must reject cluster credential catalogue: {query}"
        );
    }
}

#[test]
fn rejects_ddl_dcl_copy_and_transaction_control() {
    for query in [
        "DROP TABLE users",
        "ALTER TABLE users ADD COLUMN x INT",
        "CREATE TABLE x (id INT)",
        "TRUNCATE users",
        "GRANT ALL ON users TO public",
        "REVOKE ALL ON users FROM public",
        "COPY users TO '/tmp/x'",
        "COPY (SELECT 1) TO '/tmp/x'",
        "VACUUM FULL users",
        "ANALYZE users",
        "COMMENT ON TABLE users IS 'x'",
        "SET search_path = public",
        "BEGIN",
        "COMMIT",
        "DO $$ BEGIN DELETE FROM t; END $$",
        "CALL some_procedure()",
        "PREPARE p AS SELECT 1",
        "SECURITY LABEL ON TABLE users IS 'x'",
    ] {
        assert!(classify(query).is_err(), "must be rejected: {query}");
    }
}

#[test]
fn rejects_stacked_statements() {
    for query in [
        "SELECT 1; DROP TABLE users",
        "SELECT 1; SELECT 2",
        "SELECT 1;; DELETE FROM users",
        "SELECT 1; -- trailing comment\nDELETE FROM users",
        "SELECT ';'; DELETE FROM users",
    ] {
        assert_eq!(
            rejection(query),
            SqlPolicyError::MultipleStatements,
            "must reject stacked statements: {query}"
        );
    }
}

#[test]
fn rejects_locking_reads() {
    for query in [
        "SELECT * FROM users FOR UPDATE",
        "SELECT * FROM users FOR NO KEY UPDATE",
        "SELECT * FROM users FOR KEY UPDATE",
    ] {
        assert!(classify(query).is_err(), "must be rejected: {query}");
    }
}

#[test]
fn accepts_plain_reads() {
    for query in [
        "SELECT 1",
        "SELECT id, email FROM users LIMIT 5",
        "SELECT 1;",
        "SELECT * FROM users; -- ok",
        "WITH x AS (SELECT 1) SELECT * FROM x",
        "WITH RECURSIVE x AS (SELECT 1) SELECT * FROM x",
        "VALUES (1), (2)",
        "TABLE users",
        "EXPLAIN SELECT 1",
        "EXPLAIN (FORMAT JSON) SELECT * FROM users",
        "SHOW search_path",
        "(SELECT 1) UNION (SELECT 2)",
        "SELECT * FROM users WHERE name = 'delete from users'",
        "SELECT * FROM users WHERE name = E'it\\'s'",
        "SELECT * FROM users WHERE id = $1",
        "SELECT $tag$ delete from users; drop table x; $tag$",
        "SELECT 1 /* drop table users */",
        "/* DELETE FROM users */ SELECT 1",
        "-- DROP TABLE users\nSELECT 1",
        "SELECT count(*) FROM pg_catalog.pg_tables",
        "SELECT * FROM users WHERE note = 'a;b'",
        "SELECT pg_backend_pid()",
        "SELECT pg_size_pretty(pg_total_relation_size('users'))",
    ] {
        assert_eq!(
            classify(query),
            Ok(StatementKind::Read),
            "must stay a read: {query}"
        );
        assert!(classify_read(query).is_ok(), "must run as read: {query}");
    }
}

#[test]
fn rejects_with_wrapped_dml_even_when_the_top_level_is_dml() {
    // `WITH ... INSERT/UPDATE/DELETE` is a data-modifying CTE: the issue's
    // rule is to reject `WITH` unless every CTE body is provably a SELECT.
    for (query, keyword) in [
        (
            "with src as (select 1 as value) insert into t(value) select value from src",
            "insert",
        ),
        ("WITH src AS (SELECT 1) UPDATE t SET value = 1", "update"),
    ] {
        assert_eq!(
            rejection(query),
            SqlPolicyError::ForbiddenKeyword(keyword.to_string()),
            "must reject WITH-wrapped DML: {query}"
        );
    }
}

#[test]
fn accepts_plain_dml_as_mutation() {
    for query in [
        "UPDATE users SET name = 'x' WHERE id = 1",
        "DELETE FROM users WHERE id = 1",
        "DELETE FROM users USING other WHERE other.id = users.id",
        "INSERT INTO users (name) VALUES ('x')",
        "INSERT INTO users (name) SELECT name FROM other",
        "INSERT INTO users (id, name) VALUES (1, 'x') ON CONFLICT (id) DO UPDATE SET name = EXCLUDED.name",
        "UPDATE users SET name = 'x' WHERE id IN (SELECT id FROM other)",
    ] {
        assert_eq!(
            classify(query),
            Ok(StatementKind::Mutation),
            "must classify as intentional DML: {query}"
        );
        assert!(
            classify_read(query).is_err(),
            "must never run on the read path: {query}"
        );
    }
}

#[test]
fn read_path_refuses_intentional_dml_with_a_typed_error() {
    assert_eq!(
        classify_read("DELETE FROM users WHERE id = 1"),
        Err(SqlPolicyError::NotRead)
    );
    assert_eq!(
        classify_read("UPDATE users SET name = 'x'"),
        Err(SqlPolicyError::NotRead)
    );
}

#[test]
fn rejects_dml_embedded_in_a_mutation() {
    for query in [
        "DELETE FROM users WHERE id = 1; DROP TABLE users",
        "INSERT INTO t VALUES (1); SELECT 1",
        "UPDATE users SET name = pg_read_file('/etc/passwd')",
        "UPDATE users SET name = 'x' WHERE id = 1 AND (SELECT 1 FROM pg_read_file('/etc/passwd') AS f)",
    ] {
        assert!(classify(query).is_err(), "must be rejected: {query}");
    }
}

#[test]
fn rejects_malformed_input() {
    assert_eq!(rejection(""), SqlPolicyError::Empty);
    assert_eq!(
        rejection("SELECT 'unterminated"),
        SqlPolicyError::Lex(super::LexError::UnterminatedString)
    );
    assert_eq!(
        rejection("SELECT 1 /* unterminated"),
        SqlPolicyError::Lex(super::LexError::UnterminatedComment)
    );
    assert_eq!(
        rejection("SELECT 1 AS \"unterminated"),
        SqlPolicyError::Lex(super::LexError::UnterminatedIdentifier)
    );
    assert_eq!(
        rejection("SELECT $tag$ unterminated"),
        SqlPolicyError::Lex(super::LexError::UnterminatedDollarQuote)
    );
    assert!(matches!(
        rejection("SELEC 1"),
        SqlPolicyError::UnsupportedStatement(_)
    ));
}

#[test]
fn identifier_like_words_are_not_commands() {
    // The policy denies nested DML, `INTO`, `ANALYZE` inside `EXPLAIN` and
    // catalog functions — not every word that can also start an unrelated
    // statement. Columns called `start`, `comment` or `copy` stay queryable,
    // and quoting a keyword makes it an identifier.
    for query in [
        "SELECT start, close, comment, copy, security, load, lock, release FROM events",
        "SELECT id, \"delete\", \"into\", \"analyze\" FROM events",
        "SELECT count, total FROM events WHERE status = 'set'",
        "SELECT analyze FROM events",
        "SELECT * FROM analyze",
    ] {
        assert_eq!(
            classify(query),
            Ok(StatementKind::Read),
            "must stay a read: {query}"
        );
    }
}

#[test]
fn keywords_inside_literals_and_comments_are_not_commands() {
    // A single statement whose fake separator sits inside a literal.
    assert_eq!(
        classify("SELECT 'x; DELETE FROM users'"),
        Ok(StatementKind::Read)
    );
    assert_eq!(
        classify("SELECT 1 /* ; DROP TABLE users */"),
        Ok(StatementKind::Read)
    );
    assert_eq!(
        classify("SELECT 1 -- ; DROP TABLE users\n"),
        Ok(StatementKind::Read)
    );
}
