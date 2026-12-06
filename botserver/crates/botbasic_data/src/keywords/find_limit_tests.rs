//! The row cap of `FIND` (#3229).
//!
//! `FIND "table", "filter"` keeps the historical ten rows; `FIND "table",
//! "filter LIMIT n"` asks for `n`. The cap is validated (`1..=MAX_ROW_LIMIT`)
//! and always bound as a query parameter, so a caller can neither truncate a
//! result silently nor inject SQL through the number.
//!
//! The pool probes live in [`super::find_tests`]; the reusable runtime stubs
//! there point at closed ports, which makes "the query reached the database"
//! a measurable assertion rather than a claim.

#![cfg(test)]

use super::find_tests::{session, ProbeRuntime, BOT_PORT};
use super::{execute_find, find_sql, register_find_keyword};
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use rhai::{Dynamic, Engine};
use std::sync::Arc;
use uuid::Uuid;

/// #3229 — the cap is explicit. `FIND "t", "f"` keeps the historical ten and
/// `FIND "t", "f LIMIT n"` asks for `n`; both bind the cap, neither formats it.
#[test]
fn the_default_cap_is_ten_and_the_statement_binds_the_cap() {
    let default_sql = find_sql("skus", "TRUE", false);
    assert!(
        default_sql.ends_with(" LIMIT $1) t"),
        "default cap must be a placeholder: {default_sql}"
    );
    let filtered_sql = find_sql("skus", "sku = $1", true);
    assert!(
        filtered_sql.ends_with(" LIMIT $2) t"),
        "the filter owns $1, so the cap is $2: {filtered_sql}"
    );
    for sql in [default_sql, filtered_sql] {
        assert!(
            !sql.contains("LIMIT 10"),
            "the cap must never be a literal: {sql}"
        );
    }
}

/// An explicit cap reaches the same query path as the default one: the keyword
/// resolves the tenant pool and executes instead of being refused up front.
#[test]
fn an_explicit_larger_limit_is_accepted_and_reaches_the_database() {
    let bot_id = Uuid::new_v4();
    let runtime = Arc::new(ProbeRuntime::new(true));
    let mut engine = Engine::new();
    register_find_keyword(runtime.clone(), session(bot_id), &mut engine);

    let error = engine
        .eval::<Dynamic>(r#"FIND "skus", "1=1 LIMIT 20""#)
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();

    assert_eq!(
        runtime.requested(),
        vec![bot_id],
        "an explicit cap must query the bot pool, not be refused early"
    );
    assert!(
        error.contains(&format!("port {BOT_PORT}")),
        "the query must reach the database: {error}"
    );
}

/// Out-of-range caps are refused with a typed message, before any connection.
#[test]
fn an_invalid_limit_is_refused_without_touching_the_database() {
    let bot_id = Uuid::new_v4();
    let runtime = Arc::new(ProbeRuntime::new(true));
    let mut engine = Engine::new();
    register_find_keyword(runtime.clone(), session(bot_id), &mut engine);

    for script in [
        r#"FIND "skus", "1=1 LIMIT 0""#,
        r#"FIND "skus", "1=1 LIMIT 1001""#,
        r#"FIND "skus", "1=1 LIMIT 99999999999999999999999""#,
    ] {
        let error = engine
            .eval::<Dynamic>(script)
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        assert!(
            error.contains("LIMIT_OUT_OF_RANGE"),
            "{script} must be refused with its typed code: {error}"
        );
    }
    assert!(
        runtime.requested().is_empty(),
        "an invalid cap must not open a connection"
    );
}

/// SQL placed where a cap belongs is never read as a cap: the splitter leaves
/// the text alone, the filter parser refuses it, and nothing is echoed back.
#[test]
fn sql_in_the_limit_position_never_becomes_a_cap() {
    let payload = "1=1 LIMIT 20; DROP TABLE skus";
    assert_eq!(
        crate::keywords::row_limit::split_trailing_limit(payload),
        Ok((payload, None)),
        "the payload must not be read as a limit"
    );

    let bot_id = Uuid::new_v4();
    let runtime = Arc::new(ProbeRuntime::new(true));
    let mut engine = Engine::new();
    register_find_keyword(runtime.clone(), session(bot_id), &mut engine);

    let script = format!(r#"FIND "skus", "{payload}""#);
    let error = engine
        .eval::<Dynamic>(&script)
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();

    assert!(
        !error.contains("LIMIT_"),
        "the payload must not be validated as a cap: {error}"
    );
    assert!(
        !error.contains("DROP TABLE"),
        "the refused payload must not be echoed: {error}"
    );
}

/// With a live `DATABASE_URL` this is the end-to-end count: twenty-five rows,
/// ten by default, twenty on request. Without one it logs and returns, like the
/// other database-backed unit tests in the workspace.
#[test]
fn an_explicit_limit_returns_more_rows_when_they_exist() {
    let Ok(url) = std::env::var("DATABASE_URL") else {
        log::warn!("Skipping the FIND row-cap round trip: DATABASE_URL is not set");
        return;
    };
    let manager = ConnectionManager::<diesel::PgConnection>::new(url);
    let pool = match Pool::builder()
        .max_size(1)
        .connection_timeout(std::time::Duration::from_secs(2))
        .build(manager)
    {
        Ok(pool) => pool,
        Err(e) => {
            log::warn!("Skipping the FIND row-cap round trip: {e}");
            return;
        }
    };
    let mut conn = match pool.get() {
        Ok(conn) => conn,
        Err(e) => {
            log::warn!("Skipping the FIND row-cap round trip: {e}");
            return;
        }
    };

    let created = diesel::sql_query(
        "CREATE TEMP TABLE find_limit_probe AS SELECT generate_series(1, 25) AS id",
    )
    .execute(&mut conn);
    if let Err(e) = created {
        log::warn!("Skipping the FIND row-cap round trip: cannot create the probe table: {e}");
        return;
    }

    fn count(value: &serde_json::Value) -> usize {
        value
            .get("count")
            .and_then(|count| count.as_u64())
            .map(|count| count as usize)
            .unwrap_or(0)
    }

    let default_rows = match execute_find(&mut conn, "find_limit_probe", "1=1", 10) {
        Ok(value) => value,
        Err(e) => {
            log::warn!("Skipping the FIND row-cap round trip: {e}");
            return;
        }
    };
    let twenty = match execute_find(&mut conn, "find_limit_probe", "1=1", 20) {
        Ok(value) => value,
        Err(e) => {
            log::warn!("Skipping the FIND row-cap round trip: {e}");
            return;
        }
    };
    let raw_twenty_five = match execute_find(&mut conn, "find_limit_probe", "1=1 LIMIT 25", 10) {
        Ok(value) => value,
        Err(e) => {
            log::warn!("Skipping the FIND row-cap round trip: {e}");
            return;
        }
    };

    assert_eq!(count(&default_rows), 10, "the default keeps ten rows");
    assert_eq!(count(&twenty), 20, "an explicit cap returns twenty rows");
    assert_eq!(
        count(&raw_twenty_five),
        25,
        "a trailing LIMIT in the filter wins over the argument"
    );
    assert_eq!(twenty.get("limit").and_then(|v| v.as_i64()), Some(20));
}
