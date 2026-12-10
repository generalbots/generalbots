//! Execution of a checked metric expression (#3216).
//!
//! The database, not the parser, is the last line of defence: the expression
//! runs inside `SET TRANSACTION READ ONLY`, with `statement_timeout` and
//! `lock_timeout`, and the result is capped to one row and
//! [`MAX_SOURCE_COLUMNS`] columns. A source can therefore never write to the
//! bot's data, hold a lock for long, or stream a table into the process.

use super::metric_source::{
    parse_scalar_text, validate_sql_expression, MetricSource, SourceError, SourceKind,
    MAX_SOURCE_COLUMNS,
};
use super::*;
use diesel::sql_types::{Int8, Nullable, Text};

/// Rows a source may return. A metric is a scalar, so this is one.
pub(crate) const MAX_SOURCE_ROWS: i64 = 1;
/// Server-side ceiling for the read-only source query.
pub(crate) const SOURCE_STATEMENT_TIMEOUT: &str = "2500ms";
/// Ceiling for waiting on a lock held by another session.
pub(crate) const SOURCE_LOCK_TIMEOUT: &str = "500ms";

/// Wrap the checked expression so PostgreSQL hands back the first column of the
/// first row, plus how wide that row is. `LIMIT` is applied outside the
/// caller's query, so a `SELECT *` cannot stream a table into the process.
pub(crate) fn wrap_scalar_query(validated: &str) -> String {
    format!(
        "SELECT \
           (SELECT count(*) FROM json_each(row_to_json(gb_src))) AS column_count, \
           (SELECT first_col.value FROM json_each_text(row_to_json(gb_src)) AS first_col LIMIT 1) AS value \
         FROM ({validated}) AS gb_src \
         LIMIT {MAX_SOURCE_ROWS}"
    )
}

/// Relations the expression reads at the top level (`FROM`/`JOIN` outside
/// parentheses). Nested subqueries and set-returning functions are skipped:
/// the read-only transaction, not this list, is what forbids writes.
pub(crate) fn relation_names(sql: &str) -> Vec<String> {
    const STOP_WORDS: &[&str] = &["select", "lateral"];
    let characters: Vec<char> = sql.chars().collect();
    let mut relations: Vec<String> = Vec::new();
    let mut depth: i32 = 0;
    let mut index = 0;
    let mut after_relation_keyword = false;
    while index < characters.len() {
        let character = characters[index];
        if character == '(' {
            depth += 1;
            index += 1;
            continue;
        }
        if character == ')' {
            depth -= 1;
            index += 1;
            continue;
        }
        if !character.is_ascii_alphanumeric() && character != '_' {
            index += 1;
            continue;
        }
        let start = index;
        while index < characters.len()
            && (characters[index].is_ascii_alphanumeric() || characters[index] == '_')
        {
            index += 1;
        }
        let word: String = characters[start..index].iter().collect();
        let lowered = word.to_ascii_lowercase();
        if !after_relation_keyword {
            if depth == 0 && (lowered == "from" || lowered == "join") {
                after_relation_keyword = true;
            }
            continue;
        }
        if depth != 0 || STOP_WORDS.contains(&lowered.as_str()) {
            after_relation_keyword = false;
            continue;
        }
        if lowered == "only" {
            continue;
        }
        // `FROM generate_series(...)` is a call, not a relation.
        let mut ahead = index;
        while ahead < characters.len() && characters[ahead].is_whitespace() {
            ahead += 1;
        }
        if ahead < characters.len() && characters[ahead] == '(' {
            after_relation_keyword = false;
            continue;
        }
        // `FROM public.messages` — check the relation, not its schema.
        if ahead < characters.len() && characters[ahead] == '.' {
            after_relation_keyword = true;
            index = ahead + 1;
            continue;
        }
        relations.push(lowered);
        after_relation_keyword = false;
    }
    relations
}

/// Every top-level relation must exist and pass the shared `sql_guard`
/// identifier rules before an expression is stored (#3216).
pub(crate) fn validate_source_relations(
    conn: &mut PgConnection,
    source: &MetricSource,
) -> Result<(), SourceError> {
    if source.kind != SourceKind::Sql {
        return Ok(());
    }
    let Some(expression) = source.expression.as_deref() else {
        return Ok(());
    };
    for relation in relation_names(expression) {
        botsecurity_core::sql_guard::validate_dynamic_table_name(&relation)
            .map_err(|_| SourceError::ForbiddenTable)?;
        if !botsecurity_core::sql_guard::table_exists_in_database(&mut *conn, &relation) {
            return Err(SourceError::ForbiddenTable);
        }
    }
    Ok(())
}

#[derive(Debug, QueryableByName)]
struct ScalarRow {
    #[diesel(sql_type = Int8)]
    column_count: i64,
    #[diesel(sql_type = Nullable<Text>)]
    value: Option<String>,
}

/// Run a checked source inside a read-only transaction with hard limits.
pub(crate) fn resolve_source(
    conn: &mut PgConnection,
    source: &MetricSource,
) -> Result<f64, SourceError> {
    match source.kind {
        SourceKind::Sql => {
            let expression = source
                .expression
                .as_deref()
                .ok_or(SourceError::ExpressionEmpty)?;
            resolve_sql(conn, expression)
        }
        SourceKind::Manual | SourceKind::Sheet | SourceKind::ApiCommand => {
            // Live kinds need Drive / the command catalog and run through
            // `metric_source_live::resolve_live_source`, never this SQL path.
            Err(SourceError::UnsupportedKind)
        }
    }
}

fn resolve_sql(conn: &mut PgConnection, expression: &str) -> Result<f64, SourceError> {
    let validated = validate_sql_expression(expression)?;
    let wrapped = wrap_scalar_query(&validated);
    let read = conn.transaction::<ScalarRow, diesel::result::Error, _>(|conn| {
        // Read-only is enforced by PostgreSQL, so a write the checker missed
        // aborts here instead of reaching the bot's data.
        diesel::sql_query("SET TRANSACTION READ ONLY").execute(conn)?;
        diesel::sql_query(format!(
            "SET LOCAL statement_timeout = '{SOURCE_STATEMENT_TIMEOUT}'"
        ))
        .execute(conn)?;
        diesel::sql_query(format!("SET LOCAL lock_timeout = '{SOURCE_LOCK_TIMEOUT}'"))
            .execute(conn)?;
        diesel::sql_query(wrapped).get_result::<ScalarRow>(conn)
    });
    let row = match read {
        Ok(row) => row,
        Err(error) => {
            // Logged in full, returned as a code: no SQL, no table names.
            log::warn!("key result metric source query failed: {error}");
            return Err(SourceError::QueryFailed);
        }
    };
    if row.column_count > MAX_SOURCE_COLUMNS as i64 {
        return Err(SourceError::TooManyColumns);
    }
    parse_scalar_text(row.value.as_deref())
}
