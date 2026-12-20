use super::support::{count_matches, ordered, read, require_text, span};

const DB_READ: &str = "botserver/crates/botcore/src/error_budget/db_read.rs";
const BUDGET_MOD: &str = "botserver/crates/botcore/src/error_budget/mod.rs";
const KB_MOD: &str = "botserver/crates/botcore/src/kb/mod.rs";
const FRONT_PAGE: &str = "botserver/src/core/bot/pipeline/front_page.rs";

const PIPELINE: &[(&str, &[&str])] = &[
    (
        "botserver/src/core/bot/pipeline/front_page.rs",
        &[
            "log::warn!(\"front page: browser session close failed: {e}\");",
            "log::warn!(\"front page: response frame not delivered: {e}\");",
        ],
    ),
    (
        "botserver/src/core/bot/pipeline/history.rs",
        &["log::warn!(\"history: stream-start marker not delivered: {e}\");"],
    ),
    (
        "botserver/src/core/bot/pipeline/start_bas.rs",
        &[
            "log::warn!(\"start.bas: drained response not delivered: {e}\");",
            "log::warn!(\"start.bas: suggestions frame not delivered: {e}\");",
        ],
    ),
    (
        "botserver/src/core/bot/pipeline/web_context.rs",
        &["log::warn!(\"web context: reasoning frame not delivered: {e}\");"],
    ),
];

#[test]
fn db_read_distinguishes_failed_from_empty_and_maps_results() {
    let src = read(DB_READ);
    let module = read(BUDGET_MOD);

    assert!(
        src.chars().count() > 1200,
        "DbRead helper source must be non-trivial"
    );
    require_text(
        &src,
        "//! Typed outcome for DB reads under the issue #2543 error-budget ratchet.",
        "helper names #2543",
    );
    require_text(&module, "mod db_read;", "helper module is declared");
    require_text(
        &module,
        "pub use db_read::DbRead;",
        "helper is re-exported from error_budget",
    );
    require_text(&src, "pub enum DbRead<T> {", "typed outcome enum ships");

    let enum_body = span(
        &src,
        "pub enum DbRead<T> {",
        "impl<T> DbRead<T> {",
        "DbRead enum body",
    );
    require_text(enum_body, "Rows(Vec<T>)", "Rows variant ships");
    require_text(enum_body, "Empty,", "Empty variant ships");
    require_text(enum_body, "Failed,", "Failed variant ships");
    require_text(
        enum_body,
        "Never collapse this into [`DbRead::Empty`].",
        "enum documents that Failed is never collapsed into Empty",
    );

    let mapping = span(
        &src,
        "pub fn from_result<E>(result: Result<Vec<T>, E>) -> Self {",
        "/// Whether the read failed",
        "from_result mapping",
    );
    require_text(
        mapping,
        "Ok(rows) if rows.is_empty() => DbRead::Empty,",
        "Ok([]) maps to Empty",
    );
    require_text(mapping, "Ok(rows) => DbRead::Rows(rows),", "Ok(rows) maps to Rows");
    require_text(mapping, "Err(_) => DbRead::Failed,", "Err maps to Failed");
    ordered(
        mapping,
        "Ok(rows) if rows.is_empty() => DbRead::Empty,",
        "Err(_) => DbRead::Failed,",
        "the failure arm must be present after the empty arm",
    );

    require_text(
        &src,
        "fn error_is_failed_and_distinct_from_empty()",
        "failure-vs-empty test ships",
    );
    require_text(&src, "fn ok_empty_is_empty()", "Ok([]) test ships");
    require_text(&src, "fn ok_rows_are_returned()", "Ok(rows) test ships");

    let failure_test = span(
        &src,
        "fn error_is_failed_and_distinct_from_empty()",
        "#[test]\n    fn ok_empty_is_empty()",
        "failure-vs-empty test",
    );
    require_text(
        failure_test,
        "DbRead::<u8>::from_result(Err(\"connection refused\"))",
        "test feeds a real Err into from_result",
    );
    require_text(
        failure_test,
        "assert_eq!(failed, DbRead::Failed);",
        "test asserts Err->Failed",
    );
    require_text(
        failure_test,
        "DbRead::<u8>::from_result::<&str>(Ok(Vec::new()))",
        "test feeds an empty Ok into from_result",
    );
    require_text(
        failure_test,
        "assert_eq!(empty, DbRead::Empty);",
        "test asserts Ok([])->Empty",
    );
    require_text(
        failure_test,
        "failed != empty,",
        "test explicitly asserts a failure is distinguishable from an empty table",
    );
    ordered(
        failure_test,
        "assert_eq!(failed, DbRead::Failed);",
        "failed != empty,",
        "the inequality assertion must follow the two mapping assertions",
    );
}

#[test]
fn kb_count_query_uses_db_read_and_logs_error_on_failure() {
    let src = read(KB_MOD);

    assert!(
        src.chars().count() > 6000,
        "KB manager source must be non-trivial"
    );
    require_text(
        &src,
        "use crate::error_budget::DbRead;",
        "KB imports the typed read helper",
    );
    require_text(
        &src,
        "pub async fn handle_gbkb_change(",
        "KB change handler ships",
    );
    require_text(&src, "struct KbDocCount {", "count-query row type ships");

    let query = span(
        &src,
        "let existing = DbRead::<KbDocCount>::from_result(",
        "if let Some(row) = row {",
        "KB count query",
    );
    require_text(
        query,
        "SELECT document_count FROM kb_collections WHERE bot_id = $1 AND name = $2",
        "the real count-query SQL ships",
    );
    require_text(
        query,
        ".load(&mut conn),",
        "the fallible load feeds from_result",
    );
    require_text(
        query,
        "let failed = existing.is_failed();",
        "failure flag is read from the outcome",
    );
    require_text(
        query,
        "DbRead::Rows(rows) => rows.into_iter().next(),",
        "Rows arm is matched",
    );
    require_text(
        query,
        "DbRead::Empty | DbRead::Failed => None,",
        "Empty and Failed both fall through to re-index",
    );
    require_text(query, "if failed {", "failure branch ships");
    require_text(
        query,
        "error!(\"KB count query failed for bot",
        "failure is logged with error! on the real call site",
    );
    ordered(
        query,
        "let existing = DbRead::<KbDocCount>::from_result(",
        "error!(\"KB count query failed for bot",
        "the query must run before the failure is logged",
    );
    ordered(
        query,
        "let failed = existing.is_failed();",
        "error!(\"KB count query failed for bot",
        "the failure flag must be read before the failure is logged",
    );

    assert!(
        !query.contains(".ok()"),
        "silent .ok() discard must be gone from the count query"
    );
    assert!(
        !query.contains("unwrap_or_default"),
        "unwrap_or_default discard must be gone from the count query"
    );
}

#[test]
fn pipeline_sites_use_if_let_err_log_warn_and_no_let_underscore() {
    let mut total_if_let = 0;
    let mut total_warn = 0;

    for &(path, warns) in PIPELINE {
        let src = read(path);
        assert!(
            src.chars().count() > 900,
            "non-vacuity: {path} must be non-trivial"
        );
        let if_lets = count_matches(&src, "if let Err(e) =");
        assert!(
            if_lets >= 1,
            "non-vacuity: {path} must use if let Err(e) ="
        );
        let warn_count = count_matches(&src, "log::warn!");
        assert!(
            warn_count >= 1,
            "non-vacuity: {path} must call log::warn!"
        );
        assert!(
            !src.contains("let _ ="),
            "discarded Result must be gone in {path}"
        );

        for &warn in warns {
            require_text(
                &src,
                warn,
                &format!("log message must ship in {path}"),
            );
        }
        total_if_let += if_lets;
        total_warn += warn_count;
    }

    assert!(
        total_if_let >= 6,
        "non-vacuity: the four pipeline files must show at least 6 if let Err(e) sites, got {total_if_let}"
    );
    assert!(
        total_warn >= 6,
        "non-vacuity: the four pipeline files must show at least 6 log::warn! calls, got {total_warn}"
    );

    let front = read(FRONT_PAGE);
    ordered(
        &front,
        "if let Err(e) = session.close().await {",
        "log::warn!(\"front page: browser session close failed: {e}\");",
        "front page close must log its error rather than discard it",
    );
    ordered(
        &front,
        "if let Err(e) = sink.send_bot_response(&response).await {",
        "log::warn!(\"front page: response frame not delivered: {e}\");",
        "front page response frame must log its error rather than discard it",
    );
}
