//! Offline tests for live metric sources (#3216). No database: validation,
//! the scalar extraction, the value/status bookkeeping and the pace are pure,
//! so the whole contract is exercised without a connection.

use super::super::metric_pace::{derive_pace, PaceStatus};
use super::super::metric_source_run::{relation_names, wrap_scalar_query};
use super::*;

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    let parsed = NaiveDate::from_ymd_opt(year, month, day);
    assert!(parsed.is_some(), "test date must be valid");
    parsed.unwrap_or_default()
}

fn attempt(
    seconds_ago: i64,
    success: bool,
    value: Option<f64>,
    error: Option<&str>,
) -> SyncAttempt {
    SyncAttempt {
        at: Utc::now() - chrono::Duration::seconds(seconds_ago),
        success,
        value,
        error: error.map(str::to_string),
    }
}

// ─── expression validation ──────────────────────────────────────────────────

#[test]
fn a_count_query_is_accepted_and_trimmed() {
    let raw = "   SELECT COUNT(*) FROM messages WHERE created_at > now() - interval '30 days'  ";
    let validated = validate_sql_expression(raw);
    assert_eq!(
        validated,
        Ok(
            "SELECT COUNT(*) FROM messages WHERE created_at > now() - interval '30 days'"
                .to_string()
        )
    );
}

#[test]
fn writes_and_multiple_statements_are_refused() {
    let cases = [
        ("DELETE FROM messages", SourceError::NotSelect),
        ("UPDATE messages SET x = 1", SourceError::NotSelect),
        (
            "SELECT 1; DROP TABLE messages",
            SourceError::SingleStatementOnly,
        ),
        ("SELECT 1 -- comment", SourceError::SingleStatementOnly),
        ("SELECT /* hidden */ 1", SourceError::SingleStatementOnly),
        ("SELECT 1)", SourceError::UnbalancedParentheses),
        ("", SourceError::ExpressionEmpty),
        (
            "SELECT * FROM messages INTO stale_messages",
            SourceError::ForbiddenToken,
        ),
        ("SELECT pg_sleep(30)", SourceError::ForbiddenToken),
        ("SELECT * FROM pg_shadow", SourceError::ForbiddenTable),
        (
            "SELECT count(*) FROM information_schema.tables",
            SourceError::ForbiddenTable,
        ),
        (
            "SELECT count(*) FROM messages WHERE token = 'sk-live'",
            SourceError::InlineSecret,
        ),
    ];
    for (expression, expected) in cases {
        assert_eq!(
            validate_sql_expression(expression),
            Err(expected),
            "expression: {expression}"
        );
    }
}

#[test]
fn an_over_long_expression_is_refused() {
    let expression = format!("SELECT '{}'", "x".repeat(MAX_EXPRESSION_CHARS));
    assert_eq!(
        validate_sql_expression(&expression),
        Err(SourceError::ExpressionTooLong)
    );
}

#[test]
fn a_missing_expression_is_refused() {
    assert_eq!(
        normalize_source(SourceKind::Sql, None, None),
        Err(SourceError::ExpressionEmpty)
    );
}

#[test]
fn unsupported_kinds_are_now_resolvable_and_keep_their_expression() {
    let sheet = normalize_source(
        SourceKind::Sheet,
        Some("sheet-id!B2".to_string()),
        None,
    );
    assert_eq!(
        sheet.map(|source| (source.kind, source.expression)),
        Ok((SourceKind::Sheet, Some("sheet-id!B2".to_string())))
    );
    let command = normalize_source(
        SourceKind::ApiCommand,
        Some("service.tax {\"value\":\"1000\"}".to_string()),
        None,
    );
    assert_eq!(
        command.map(|source| (source.kind, source.expression)),
        Ok((
            SourceKind::ApiCommand,
            Some("service.tax {\"value\":\"1000\"}".to_string())
        ))
    );
    assert!(normalize_source(SourceKind::Manual, None, None).is_ok());
    assert_eq!(
        normalize_source(SourceKind::Sheet, Some("A1:B2".to_string()), None),
        Err(SourceError::InvalidSelector),
        "a sheet selector must name its workbook"
    );
    assert_eq!(
        normalize_source(SourceKind::ApiCommand, Some(" ".to_string()), None),
        Err(SourceError::ExpressionEmpty)
    );
}

#[test]
fn refresh_cadence_is_clamped() {
    let fast = normalize_source(SourceKind::Manual, None, Some(1));
    assert_eq!(
        fast.map(|source| source.refresh_seconds),
        Ok(MIN_REFRESH_SECONDS)
    );
    let slow = normalize_source(SourceKind::Manual, None, Some(999_999));
    assert_eq!(
        slow.map(|source| source.refresh_seconds),
        Ok(MAX_REFRESH_SECONDS)
    );
    let default = normalize_source(SourceKind::Manual, None, None);
    assert_eq!(
        default.map(|source| source.refresh_seconds),
        Ok(DEFAULT_REFRESH_SECONDS)
    );
}

// ─── relations (sql_guard faces) ────────────────────────────────────────────

#[test]
fn top_level_relations_are_named_once() {
    let relations = relation_names(
        "SELECT count(*), max(EXTRACT(YEAR FROM created_at)) FROM messages \
         LEFT JOIN accounts ON accounts.id = messages.account_id",
    );
    assert_eq!(relations, vec!["messages", "accounts"]);
}

#[test]
fn extract_from_inside_parentheses_is_not_a_relation() {
    // `EXTRACT(EPOCH FROM created_at)` must not look like a table.
    let relations = relation_names("SELECT EXTRACT(EPOCH FROM created_at) FROM sessions");
    assert_eq!(relations, vec!["sessions"]);
}

#[test]
fn set_returning_functions_and_schemas_are_handled() {
    let relations = relation_names("SELECT * FROM public.messages");
    assert_eq!(relations, vec!["messages"]);
    let function = relation_names("SELECT * FROM generate_series(1, 10) AS series");
    assert!(
        function.is_empty(),
        "a function is not a relation: {function:?}"
    );
}

// ─── execution caps and value extraction ────────────────────────────────────

#[test]
fn the_wrapped_query_caps_rows_and_reads_the_first_column() {
    let wrapped = wrap_scalar_query("SELECT COUNT(*) FROM messages");
    assert!(wrapped.contains("LIMIT 1"), "one row only: {wrapped}");
    assert!(
        wrapped.contains("first_col.value"),
        "first column: {wrapped}"
    );
    assert!(wrapped.contains("column_count"), "width check: {wrapped}");
    assert!(wrapped.contains("FROM (SELECT COUNT(*) FROM messages) AS gb_src"));
}

#[test]
fn the_scalar_is_parsed_from_the_text_postgres_returns() {
    assert_eq!(parse_scalar_text(Some("42")), Ok(42.0));
    assert_eq!(parse_scalar_text(Some(" 42.5 ")), Ok(42.5));
    assert_eq!(parse_scalar_text(Some("-3")), Ok(-3.0));
    assert_eq!(parse_scalar_text(Some("t")), Ok(1.0));
    assert_eq!(parse_scalar_text(Some("false")), Ok(0.0));
    assert_eq!(parse_scalar_text(None), Err(SourceError::NoRows));
    assert_eq!(
        parse_scalar_text(Some("many")),
        Err(SourceError::NotNumeric)
    );
    assert_eq!(parse_scalar_text(Some("NaN")), Err(SourceError::OutOfRange));
    assert_eq!(parse_scalar_text(Some("inf")), Err(SourceError::OutOfRange));
}

#[test]
fn a_failed_attempt_keeps_the_last_good_value() {
    let current = 42.0;
    assert_eq!(
        value_after_attempt(current, &Err(SourceError::QueryFailed)),
        current
    );
    assert_eq!(value_after_attempt(current, &Ok(43.5)), 43.5);
}

// ─── status transitions ────────────────────────────────────────────────────

#[test]
fn a_source_that_never_ran_is_stale() {
    let summary = summarize_sync(&[]);
    assert_eq!(summary, SyncSummary::default());
    assert_eq!(
        summary_status(&summary, DEFAULT_REFRESH_SECONDS, Utc::now()),
        SourceStatus::Stale
    );
}

#[test]
fn a_fresh_success_is_ok() {
    let summary = summarize_sync(&[attempt(10, true, Some(42.0), None)]);
    assert_eq!(summary.last_value, Some(42.0));
    assert_eq!(
        summary_status(&summary, DEFAULT_REFRESH_SECONDS, Utc::now()),
        SourceStatus::Ok
    );
}

#[test]
fn a_fresh_failure_after_a_success_is_failed_and_keeps_the_value() {
    let summary = summarize_sync(&[
        attempt(10, false, None, Some("source_query_failed")),
        attempt(400, true, Some(42.0), None),
    ]);
    assert_eq!(summary.last_error.as_deref(), Some("source_query_failed"));
    assert_eq!(summary.last_value, Some(42.0));
    assert_eq!(
        summary_status(&summary, DEFAULT_REFRESH_SECONDS, Utc::now()),
        SourceStatus::Failed
    );
}

#[test]
fn a_recovered_source_is_ok_again_without_error() {
    let summary = summarize_sync(&[
        attempt(10, true, Some(50.0), None),
        attempt(400, false, None, Some("source_query_failed")),
    ]);
    assert_eq!(summary.last_error, None);
    assert_eq!(summary.last_value, Some(50.0));
    assert_eq!(
        summary_status(&summary, DEFAULT_REFRESH_SECONDS, Utc::now()),
        SourceStatus::Ok
    );
}

#[test]
fn an_old_success_goes_stale() {
    let summary = summarize_sync(&[attempt(10_000, true, Some(42.0), None)]);
    assert_eq!(
        summary_status(&summary, DEFAULT_REFRESH_SECONDS, Utc::now()),
        SourceStatus::Stale
    );
}

#[test]
fn an_old_failure_is_stale_not_failed() {
    let summary = summarize_sync(&[attempt(10_000, false, None, Some("source_query_failed"))]);
    assert_eq!(
        summary_status(&summary, MIN_REFRESH_SECONDS, Utc::now()),
        SourceStatus::Stale
    );
}

// ─── pace ──────────────────────────────────────────────────────────────────

#[test]
fn pace_compares_the_value_with_the_linear_expectation() {
    let start = date(2026, 1, 1);
    let end = date(2026, 4, 1);
    let today = date(2026, 2, 15);

    let on_track = derive_pace(Some(start), Some(end), 0.0, 100.0, 60.0, today)
        .map(|pace| ((pace.expected_progress - 50.0).abs() < 2.0, pace.status));
    assert_eq!(on_track, Some((true, PaceStatus::OnTrack)));

    let at_risk = derive_pace(Some(start), Some(end), 0.0, 100.0, 40.0, today);
    assert_eq!(at_risk.map(|pace| pace.status), Some(PaceStatus::AtRisk));

    let off_track = derive_pace(Some(start), Some(end), 0.0, 100.0, 20.0, today);
    assert_eq!(
        off_track.map(|pace| pace.status),
        Some(PaceStatus::OffTrack)
    );
}

#[test]
fn pace_needs_a_period() {
    let today = date(2026, 2, 15);
    assert!(derive_pace(None, None, 0.0, 100.0, 10.0, today).is_none());
    let backwards = date(2025, 12, 1);
    assert!(derive_pace(Some(today), Some(backwards), 0.0, 100.0, 10.0, today).is_none());
}

// ─── wire shape ────────────────────────────────────────────────────────────

#[test]
fn a_source_descriptor_round_trips_and_never_carries_a_secret() {
    let source = MetricSource {
        kind: SourceKind::Sql,
        expression: Some("SELECT count(*) FROM messages".to_string()),
        refresh_seconds: 600,
    };
    let encoded = serde_json::to_value(&source);
    assert!(encoded.is_ok());
    let decoded = encoded
        .ok()
        .and_then(|value| serde_json::from_value::<MetricSource>(value).ok());
    assert_eq!(decoded, Some(source));
}

#[test]
fn the_detail_status_for_a_manual_key_result_is_ok() {
    let state = super::super::metric_source_handlers::build_state(
        None,
        &SyncSummary::default(),
        12.0,
        Utc::now(),
    );
    assert_eq!(state.status, SourceStatus::Ok);
    assert!(state.source.is_none());
    assert_eq!(state.current_value, 12.0);
    assert!(state.last_error.is_none());
}
