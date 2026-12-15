//! #3477 — records behind a brushed analytics interval.
//!
//! The analytics timeseries fragment ships an inert JSON payload with the
//! buckets it drew. The brush turns a pointer or keyboard selection into a
//! metric plus a UTC window and calls this endpoint for the rows behind that
//! window. The endpoint only reads `message_history`; it never runs SQL built
//! from a query string (the metric picks one of two fixed statements) and it
//! caps both the window and the row count so a drill-down stays cheap.

use std::sync::Arc;

use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::Json,
};
use chrono::{DateTime, Duration, Utc};
use diesel::sql_types::{Int4, Nullable, Text, Timestamptz, Uuid};
use diesel::RunQueryDsl;
use serde::{Deserialize, Serialize};

use crate::DbPool;

/// The table never renders more than this many rows; `truncated` tells the
/// client that the interval holds more records than were returned.
const RECORD_LIMIT: usize = 200;
/// A brush selection cannot ask the database for an unbounded history.
const MAX_WINDOW_DAYS: i64 = 31;

#[derive(Debug, Deserialize)]
pub struct DrilldownQuery {
    pub metric: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
}

#[derive(Debug, diesel::QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct DrilldownRow {
    #[diesel(sql_type = Uuid)]
    id: uuid::Uuid,
    #[diesel(sql_type = Uuid)]
    session_id: uuid::Uuid,
    #[diesel(sql_type = Int4)]
    role: i32,
    #[diesel(sql_type = Nullable<Int4>)]
    processing_time_ms: Option<i32>,
    #[diesel(sql_type = Nullable<Text>)]
    llm_model: Option<String>,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct DrilldownRecord {
    pub id: String,
    pub session_id: String,
    pub role: &'static str,
    pub created_at: String,
    pub latency_ms: Option<i32>,
    pub model: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct DrilldownResponse {
    pub metric: &'static str,
    pub from: String,
    pub to: String,
    pub count: usize,
    pub truncated: bool,
    pub records: Vec<DrilldownRecord>,
}

/// `GET /api/ui/analytics/drilldown?metric=messages&from=…&to=…`
///
/// `messages` lists every message in the interval; `response_time` lists the
/// assistant rows the latency series was built from. An unknown metric is a
/// client error instead of a silent fallback, so a typo never looks like an
/// empty result.
pub async fn handle_metric_drilldown(
    State(pool): State<Arc<DbPool>>,
    Query(query): Query<DrilldownQuery>,
) -> Result<Json<DrilldownResponse>, StatusCode> {
    let metric = normalize_metric(query.metric.as_deref()).ok_or(StatusCode::BAD_REQUEST)?;
    let now = Utc::now();
    let (from, to) = resolve_window(query.from.as_deref(), query.to.as_deref(), now);

    let rows = tokio::task::spawn_blocking(move || load_records(pool, metric, from, to))
        .await
        .map_err(|error| {
            log::error!("metric drilldown task failed: {error}");
            StatusCode::INTERNAL_SERVER_ERROR
        })?
        .map_err(|error| {
            log::error!("metric drilldown query failed: {error}");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;

    let truncated = rows.len() > RECORD_LIMIT;
    let records: Vec<DrilldownRecord> = rows
        .into_iter()
        .take(RECORD_LIMIT)
        .map(|row| DrilldownRecord {
            id: row.id.to_string(),
            session_id: row.session_id.to_string(),
            role: role_label(row.role),
            created_at: row.created_at.to_rfc3339(),
            latency_ms: row.processing_time_ms,
            model: row.llm_model,
        })
        .collect();

    Ok(Json(DrilldownResponse {
        metric,
        from: from.to_rfc3339(),
        to: to.to_rfc3339(),
        count: records.len(),
        truncated,
        records,
    }))
}

/// Only the metrics that ship a `gb-chart-series` payload can be drilled into.
fn normalize_metric(value: Option<&str>) -> Option<&'static str> {
    match value.unwrap_or("messages").trim() {
        "messages" => Some("messages"),
        "response_time" => Some("response_time"),
        _ => None,
    }
}

/// RFC 3339 from the browser; anything else is ignored so a malformed query
/// still returns the default 24-hour window instead of a hard failure.
fn parse_time(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|parsed| parsed.with_timezone(&Utc))
}

fn resolve_window(
    from: Option<&str>,
    to: Option<&str>,
    now: DateTime<Utc>,
) -> (DateTime<Utc>, DateTime<Utc>) {
    let end = to.and_then(parse_time).unwrap_or(now);
    let start = from
        .and_then(parse_time)
        .unwrap_or_else(|| end - Duration::hours(24));
    let (mut start, end) = if start < end {
        (start, end)
    } else {
        (end - Duration::hours(1), end)
    };
    let limit = Duration::days(MAX_WINDOW_DAYS);
    if end - start > limit {
        start = end - limit;
    }
    (start, end)
}

fn role_label(role: i32) -> &'static str {
    match role {
        0 => "user",
        1 => "assistant",
        _ => "system",
    }
}

fn load_records(
    pool: Arc<DbPool>,
    metric: &'static str,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<Vec<DrilldownRow>, String> {
    let mut conn = pool.get().map_err(|error| format!("connection: {error}"))?;
    let sql = match metric {
        "response_time" => {
            "SELECT id, session_id, role, processing_time_ms, llm_model, created_at
             FROM message_history
             WHERE created_at >= $1 AND created_at < $2 AND role = 1 AND processing_time_ms >= 0
             ORDER BY created_at DESC
             LIMIT 201"
        }
        _ => {
            "SELECT id, session_id, role, processing_time_ms, llm_model, created_at
             FROM message_history
             WHERE created_at >= $1 AND created_at < $2
             ORDER BY created_at DESC
             LIMIT 201"
        }
    };
    diesel::sql_query(sql)
        .bind::<Timestamptz, _>(from)
        .bind::<Timestamptz, _>(to)
        .load::<DrilldownRow>(&mut conn)
        .map_err(|error| format!("query: {error}"))
}

#[cfg(test)]
mod tests {
    use super::{normalize_metric, resolve_window, role_label};
    use chrono::{Duration, TimeZone, Utc};

    #[test]
    fn only_series_metrics_are_drillable() {
        assert_eq!(normalize_metric(Some("messages")), Some("messages"));
        assert_eq!(normalize_metric(Some("response_time")), Some("response_time"));
        assert_eq!(normalize_metric(Some("users")), None);
        assert_eq!(normalize_metric(None), Some("messages"));
    }

    #[test]
    fn a_missing_window_defaults_to_the_drawn_day() {
        let now = Utc.with_ymd_and_hms(2026, 12, 13, 12, 0, 0).unwrap();
        let (from, to) = resolve_window(None, None, now);
        assert_eq!(to, now);
        assert_eq!(now - from, Duration::hours(24));
    }

    #[test]
    fn a_reversed_or_oversized_window_is_clamped() {
        let now = Utc.with_ymd_and_hms(2026, 12, 13, 12, 0, 0).unwrap();
        let earlier = Utc.with_ymd_and_hms(2026, 12, 12, 12, 0, 0).unwrap();
        let (from, to) = resolve_window(
            Some("2026-12-13T12:00:00Z"),
            Some("2026-12-12T12:00:00Z"),
            now,
        );
        assert_eq!(to, earlier);
        assert_eq!(to - from, Duration::hours(1));

        let (from, to) = resolve_window(
            Some("2020-01-01T00:00:00Z"),
            Some("2026-12-13T12:00:00Z"),
            now,
        );
        assert_eq!(to - from, Duration::days(31));
    }

    #[test]
    fn roles_are_the_words_the_table_renders() {
        assert_eq!(role_label(0), "user");
        assert_eq!(role_label(1), "assistant");
        assert_eq!(role_label(9), "system");
    }
}
