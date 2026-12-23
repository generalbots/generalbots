//! TTFT read endpoint (#1700).
//!
//! `GET /api/runs/ttft?hours=24` reads the `ttft_ms` samples the chat stream
//! writes into `llm_metrics` and returns the summary (count, min/max, mean,
//! p50, p95) plus an hourly trend. Statistics live in the tested pure module
//! `ttft_stats`, so the numbers the dashboard shows are covered by unit tests.

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use botcore::shared::state::AppState;
use diesel::prelude::*;

use super::ttft_stats::{summarize, trend};

pub fn router() -> Router<Arc<AppState>> {
    Router::new().route("/api/runs/ttft", get(run_ttft))
}

/// Records one first-token sample for a chat turn (#1700).
///
/// Both streaming implementations must feed `llm_metrics`: the legacy
/// websocket loop (`ws/stream.rs`) and the pipeline (`pipeline/llm.rs`). This
/// helper keeps the row shape identical so the dashboard sees one series.
pub fn record_first_token(
    pool: &botcore::shared::utils::DbPool,
    metrics_id: uuid::Uuid,
    session_id: uuid::Uuid,
    bot_uuid: uuid::Uuid,
    model: &str,
    ttft_ms: i64,
) {
    let pool = pool.clone();
    let model = model.to_string();
    tokio::task::spawn_blocking(move || {
        let Ok(mut conn) = pool.get() else { return };
        // #4647 — the placeholder row is keyed by the attempt's metrics_id so
        // the settled usage row updates it (preserving ttft_ms) instead of
        // leaving a zero-token row behind. If settlement wins the race, this
        // insert is a no-op.
        let outcome = diesel::sql_query(
            "INSERT INTO llm_metrics (id, request_id, session_id, bot_id, model, request_type, input_tokens, output_tokens, total_tokens, latency_ms, ttft_ms, cached, success, estimated_cost, timestamp, metadata) \
             VALUES ($5, gen_random_uuid(), $1, $2, $3, 'chat', 0, 0, 0, $4, $4, false, true, 0, NOW(), '{}'::jsonb) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<diesel::sql_types::Uuid, _>(session_id)
        .bind::<diesel::sql_types::Uuid, _>(bot_uuid)
        .bind::<diesel::sql_types::Text, _>(&model)
        .bind::<diesel::sql_types::BigInt, _>(ttft_ms)
        .bind::<diesel::sql_types::Uuid, _>(metrics_id)
        .execute(&mut conn);
        if let Err(e) = outcome {
            log::debug!("LLM metrics insert failed: {e}");
        }
    });
}

/// Record settled real token/cost usage for one LLM attempt.
///
/// Uses the attempt's metric id so it updates the TTFT placeholder (keeping
/// its `ttft_ms`) or inserts the final row when no token was streamed. This
/// guarantees metered providers never leave a zero-token `llm_metrics` row.
pub struct TurnUsageRecord<'a> {
    pub metrics_id: uuid::Uuid,
    pub session_id: uuid::Uuid,
    pub bot_uuid: uuid::Uuid,
    pub model: &'a str,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cost_usd: f64,
    pub billable_source: &'a str,
    pub estimated: bool,
}

pub fn record_turn_usage(
    pool: &botcore::shared::utils::DbPool,
    record: TurnUsageRecord<'_>,
) {
    let pool = pool.clone();
    let metrics_id = record.metrics_id;
    let session_id = record.session_id;
    let bot_uuid = record.bot_uuid;
    let model = record.model.to_string();
    let source = record.billable_source.to_string();
    let input_tokens = record.input_tokens;
    let output_tokens = record.output_tokens;
    let cost_usd = record.cost_usd;
    let estimated = record.estimated;
    let input = input_tokens.min(i64::MAX as u64) as i64;
    let output = output_tokens.min(i64::MAX as u64) as i64;
    let total = input_tokens
        .saturating_add(output_tokens)
        .min(i64::MAX as u64) as i64;
    tokio::task::spawn_blocking(move || {
        let Ok(mut conn) = pool.get() else { return };
        let outcome = diesel::sql_query(
            "INSERT INTO llm_metrics (id, request_id, session_id, bot_id, model, request_type, input_tokens, output_tokens, total_tokens, latency_ms, ttft_ms, cached, success, estimated_cost, timestamp, metadata) \
             VALUES ($1, gen_random_uuid(), $2, $3, $4, 'chat', $5, $6, $7, 0, NULL, false, true, $8, NOW(), \
                     jsonb_build_object('billable_source', $9, 'usage_estimated', $10)) \
             ON CONFLICT (id) DO UPDATE SET \
                input_tokens = EXCLUDED.input_tokens, \
                output_tokens = EXCLUDED.output_tokens, \
                total_tokens = EXCLUDED.total_tokens, \
                estimated_cost = EXCLUDED.estimated_cost, \
                success = true, \
                metadata = COALESCE(llm_metrics.metadata, '{}'::jsonb) || EXCLUDED.metadata",
        )
        .bind::<diesel::sql_types::Uuid, _>(metrics_id)
        .bind::<diesel::sql_types::Uuid, _>(session_id)
        .bind::<diesel::sql_types::Uuid, _>(bot_uuid)
        .bind::<diesel::sql_types::Text, _>(&model)
        .bind::<diesel::sql_types::BigInt, _>(input)
        .bind::<diesel::sql_types::BigInt, _>(output)
        .bind::<diesel::sql_types::BigInt, _>(total)
        .bind::<diesel::sql_types::Float8, _>(cost_usd)
        .bind::<diesel::sql_types::Text, _>(&source)
        .bind::<diesel::sql_types::Bool, _>(estimated)
        .execute(&mut conn);
        if let Err(e) = outcome {
            log::debug!("LLM usage metric upsert failed: {e}");
        }
    });
}

#[derive(Debug, diesel::QueryableByName)]
struct SampleRow {
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::BigInt>)]
    ttft_ms: Option<i64>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    bucket: String,
}

async fn run_ttft(
    State(state): State<Arc<AppState>>,
    Query(params): Query<HashMap<String, String>>,
) -> (StatusCode, Json<serde_json::Value>) {
    let hours = params
        .get("hours")
        .and_then(|value| value.parse::<i32>().ok())
        .unwrap_or(24)
        .clamp(1, 24 * 30);
    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(error) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": "database unavailable",
                    "detail": error.to_string(),
                })),
            )
        }
    };
    let rows = diesel::sql_query(
        "SELECT ttft_ms, to_char(date_trunc('hour', timestamp), 'YYYY-MM-DD HH24:00') AS bucket \
         FROM llm_metrics \
         WHERE ttft_ms IS NOT NULL AND timestamp > NOW() - ($1 * INTERVAL '1 hour') \
         ORDER BY timestamp DESC LIMIT 5000",
    )
    .bind::<diesel::sql_types::Integer, _>(hours)
    .load::<SampleRow>(&mut conn)
    .map_or_else(
        |_| {
            log::warn!("defaulting after error at {}:{}", file!(), line!());
            Default::default()
        },
        |v| v,
    );

    let samples: Vec<u64> = rows
        .iter()
        .filter_map(|row| row.ttft_ms)
        .filter_map(|value| u64::try_from(value).ok())
        .collect();
    let summary = summarize(&samples);
    let trend_rows: Vec<(String, u64)> = rows
        .iter()
        .filter_map(|row| {
            row.ttft_ms
                .and_then(|value| u64::try_from(value).ok())
                .map(|value| (row.bucket.clone(), value))
        })
        .collect();
    let buckets = trend(&trend_rows);

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "hours": hours,
            "count": summary.count,
            "summary": {
                "count": summary.count,
                "min_ms": summary.min_ms,
                "max_ms": summary.max_ms,
                "avg_ms": summary.avg_ms,
                "p50_ms": summary.p50_ms,
                "p95_ms": summary.p95_ms,
            },
            "trend": buckets.iter().map(|bucket| serde_json::json!({
                "bucket": bucket.bucket,
                "count": bucket.count,
                "p50_ms": bucket.p50_ms,
                "p95_ms": bucket.p95_ms,
            })).collect::<Vec<_>>(),
        })),
    )
}
