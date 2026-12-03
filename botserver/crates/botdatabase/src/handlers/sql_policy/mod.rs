//! Statement policy for the generic database SQL runner (#3171).
//!
//! `POST /api/database/query` is advertised as a read-only runner, but it used
//! to classify a statement by its first whitespace-delimited token and its
//! "read" branch accepted any `WITH`, any `EXPLAIN`, any `SELECT` and any
//! `pg_*` function. A data-modifying CTE (`WITH x AS (DELETE ...) SELECT ...`),
//! `EXPLAIN ANALYZE <dml>`, `SELECT ... INTO`, `COPY` or `SELECT
//! pg_read_file('/etc/passwd')` therefore executed as a read against a
//! superuser connection.
//!
//! This module classifies the whole statement from a real token stream:
//!
//! * one statement only (a `;` inside a literal, comment or dollar-quoted body
//!   is not a separator);
//! * the leading verb must be a read verb or one of the supported DML verbs, so
//!   DDL, DCL, `COPY` and transaction control are refused before anything runs;
//! * nested DML (`WITH x AS (DELETE ...)`, `EXPLAIN ANALYZE <dml>`,
//!   `SELECT ... FOR UPDATE`), `SELECT ... INTO` and `EXPLAIN ANALYZE` are
//!   refused anywhere in the statement;
//! * no denied catalog function (`pg_read_file`, `pg_write_file`, `pg_ls_dir`,
//!   `pg_execute_server_program`, `lo_export`, `dblink`, `query_to_xml`, ...)
//!   may be called, including through `pg_catalog."quoted_name"`, and the
//!   cluster credential catalogues (`pg_authid`, `pg_shadow`) may not be read.
//!
//! The policy is enforced twice: here, and by PostgreSQL — every read runs
//! inside `BEGIN TRANSACTION READ ONLY` (see
//! `super::postgres_pool_stash::execute_via_postgres_sync`), so a
//! classification miss still cannot commit a write.

mod keywords;
mod tokenizer;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

use keywords::{
    executes_via_explain_analyze, is_denied_function, DENIED_RELATIONS, MUTATION_FORBIDDEN,
    MUTATION_VERBS, READ_FORBIDDEN, READ_VERBS,
};
use tokenizer::{tokenize, LexError, Token};

/// How the runner will execute a classified statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StatementKind {
    /// A single statement that PostgreSQL will run in a read-only transaction.
    Read,
    /// A single plain DML statement, run by the administrator-only DML path.
    Mutation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum SqlPolicyError {
    Empty,
    Lex(LexError),
    MultipleStatements,
    UnsupportedStatement(String),
    ForbiddenKeyword(String),
    ForbiddenFunction(String),
    ForbiddenRelation(String),
    /// A supported write statement reached the read-only path.
    NotRead,
}

impl SqlPolicyError {
    /// The message returned to the caller. It names the offending keyword or
    /// function, never the query, so an error cannot echo a secret back.
    pub(super) fn message(&self) -> String {
        match self {
            Self::Empty => "Query cannot be empty".to_string(),
            Self::Lex(error) => format!("Invalid SQL: {}", error.message()),
            Self::MultipleStatements => "Multiple statements not allowed".to_string(),
            Self::UnsupportedStatement(verb) => format!(
                "Statement '{verb}' is not allowed: only SELECT, WITH, VALUES, EXPLAIN, SHOW and plain DML are accepted"
            ),
            Self::ForbiddenKeyword(keyword) => format!(
                "'{keyword}' is not allowed: the SQL runner cannot run DDL, DCL, nested DML or transaction control"
            ),
            Self::ForbiddenFunction(function) => {
                format!("Server function '{function}' is not allowed")
            }
            Self::ForbiddenRelation(relation) => {
                format!("Cluster catalogue '{relation}' is not allowed")
            }
            Self::NotRead => "Only read statements can run on the read-only path".to_string(),
        }
    }
}

/// Classifies a user-supplied SQL string, or explains why it must not run.
pub(super) fn classify(sql: &str) -> Result<StatementKind, SqlPolicyError> {
    let tokens = tokenize(sql).map_err(SqlPolicyError::Lex)?;
    let statements = split_statements(&tokens);
    match statements.len() {
        0 => Err(SqlPolicyError::Empty),
        1 => classify_statement(statements[0]),
        _ => Err(SqlPolicyError::MultipleStatements),
    }
}

/// Whether `sql` is a single statement that may run in the read-only path.
pub(super) fn classify_read(sql: &str) -> Result<(), SqlPolicyError> {
    match classify(sql)? {
        StatementKind::Read => Ok(()),
        StatementKind::Mutation => Err(SqlPolicyError::NotRead),
    }
}

/// Splits on real statement separators only. Empty statements (`;;`, a lone
/// trailing `;`) are ignored; two non-empty statements are refused by the
/// caller.
fn split_statements(tokens: &[Token]) -> Vec<&[Token]> {
    let mut statements = Vec::new();
    let mut start = 0usize;
    for (index, token) in tokens.iter().enumerate() {
        if matches!(token, Token::Semicolon) {
            if index > start {
                statements.push(&tokens[start..index]);
            }
            start = index + 1;
        }
    }
    if start < tokens.len() {
        statements.push(&tokens[start..]);
    }
    statements
}

fn classify_statement(tokens: &[Token]) -> Result<StatementKind, SqlPolicyError> {
    let leading = tokens
        .iter()
        .find_map(|token| match token {
            Token::Word(word) => Some(word.as_str()),
            _ => None,
        })
        .ok_or_else(|| SqlPolicyError::UnsupportedStatement("unknown".to_string()))?;

    let kind = if READ_VERBS.contains(&leading) {
        StatementKind::Read
    } else if MUTATION_VERBS.contains(&leading) {
        StatementKind::Mutation
    } else {
        return Err(SqlPolicyError::UnsupportedStatement(leading.to_string()));
    };

    let forbidden = match kind {
        StatementKind::Read => READ_FORBIDDEN,
        StatementKind::Mutation => MUTATION_FORBIDDEN,
    };

    for (index, token) in tokens.iter().enumerate() {
        let name = match token {
            Token::Word(word) => word,
            Token::QuotedIdent(ident) => {
                // Quoted identifiers are not keywords, but `"pg_read_file"(...)`
                // is still a call to that function and `"pg_shadow"` is still
                // the cluster catalogue.
                if calls_function(tokens, index, ident) {
                    return Err(SqlPolicyError::ForbiddenFunction(ident.clone()));
                }
                if DENIED_RELATIONS.contains(&ident.as_str()) {
                    return Err(SqlPolicyError::ForbiddenRelation(ident.clone()));
                }
                continue;
            }
            Token::Literal | Token::Symbol(_) | Token::Semicolon => continue,
        };

        if calls_function(tokens, index, name) {
            return Err(SqlPolicyError::ForbiddenFunction(name.clone()));
        }
        if DENIED_RELATIONS.contains(&name.as_str()) {
            return Err(SqlPolicyError::ForbiddenRelation(name.clone()));
        }
        if forbidden.contains(&name.as_str()) || executes_via_explain_analyze(leading, name) {
            return Err(SqlPolicyError::ForbiddenKeyword(name.clone()));
        }
    }

    Ok(kind)
}

/// Whether the token at `index` is a function name followed by an argument
/// list, and belongs to a denied family.
fn calls_function(tokens: &[Token], index: usize, name: &str) -> bool {
    matches!(tokens.get(index + 1), Some(Token::Symbol('('))) && is_denied_function(name)
}
