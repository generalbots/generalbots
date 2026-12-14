use axum::extract::Json;
use diesel::RunQueryDsl;
use axum::http::{HeaderMap, StatusCode};
use chrono::{DateTime, Utc};
use diesel::RunQueryDsl;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{api_error, queue_conn, ApiError};
use crate::auth::require_actor;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandoffAnalytics {
    pub period: String,
    pub total_transfers: i64,
    pub avg_wait_seconds: i64,
    pub avg_handle_seconds: i64,
    pub satisfaction_avg: String,
}

/// `GET /api/handoff/analytics` — derived from the stored transcripts, which
/// the console itself writes on resolve, so a workspace that used the app has
/// numbers and one that never did has an honest empty list.
pub async fn get_analytics(
    headers: HeaderMap,
) -> Result<Json<Vec<HandoffAnalytics>>, (StatusCode, String)> {
    let actor = require_actor(&headers)?;
    let mut conn = queue_conn()?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Text)]
        period: String,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        total_transfers: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        avg_wait_seconds: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        avg_handle_seconds: i64,
        #[diesel(sql_type = diesel::sql_types::Numeric)]
        satisfaction_avg: rust_decimal::Decimal,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT to_char(date_trunc('day', t.created_at), 'YYYY-MM-DD') AS period, \
                COUNT(*)::BIGINT AS total_transfers, \
                COALESCE(AVG(t.first_response_seconds), 0)::BIGINT AS avg_wait_seconds, \
                COALESCE(AVG(t.duration_seconds), 0)::BIGINT AS avg_handle_seconds, \
                COALESCE((SELECT AVG(r.rating) FROM conversation_ratings r \
                          WHERE r.branch_id = $1), 0)::NUMERIC AS satisfaction_avg \
         FROM handoff_transcripts t WHERE t.branch_id = $1 \
         GROUP BY date_trunc('day', t.created_at) ORDER BY period DESC LIMIT 100",
    )
    .bind::<diesel::sql_types::Uuid, _>(actor.branch_id)
    .load(&mut conn)
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("load analytics: {e}")))?;
    Ok(Json(
        rows.into_iter()
            .map(|row| HandoffAnalytics {
                period: row.period,
                total_transfers: row.total_transfers,
                avg_wait_seconds: row.avg_wait_seconds,
                avg_handle_seconds: row.avg_handle_seconds,
                satisfaction_avg: row.satisfaction_avg.to_string(),
            })
            .collect(),
    ))
}

/// `GET /api/handoff/channels` — configured channels, or the channels present
/// in the queue when none are configured yet.
pub async fn list_channels(
    headers: HeaderMap,
) -> Result<Json<Vec<serde_json::Value>>, (StatusCode, String)> {
    let actor = require_actor(&headers)?;
    let mut conn = queue_conn()?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        name: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        kind: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        status: String,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        active_agents: i64,
    }
    let configured: Vec<Row> = diesel::sql_query(
        "SELECT id, name, kind, status, active_agents FROM handoff_channels \
         WHERE branch_id = $1 ORDER BY name ASC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(actor.branch_id)
    .load(&mut conn)
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("load channels: {e}")))?;

    if !configured.is_empty() {
        return Ok(Json(
            configured
                .into_iter()
                .map(|row| serde_json::json!({
                    "id": row.id,
                    "name": row.name,
                    "kind": row.kind,
                    "status": row.status,
                    "active_agents": row.active_agents,
                }))
                .collect(),
        ));
    }

    #[derive(diesel::QueryableByName)]
    struct Derived {
        #[diesel(sql_type = diesel::sql_types::Text)]
        name: String,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        total: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        active_agents: i64,
    }
    let derived: Vec<Derived> = diesel::sql_query(
        "SELECT COALESCE(NULLIF(channel, ''), 'chat') AS name, COUNT(*)::BIGINT AS total, \
                COUNT(DISTINCT agent_id)::BIGINT AS active_agents \
         FROM handoff_queue WHERE branch_id = $1 GROUP BY 1 ORDER BY 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(actor.branch_id)
    .load(&mut conn)
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("derive channels: {e}")))?;

    Ok(Json(
        derived
            .into_iter()
            .map(|row| serde_json::json!({
                "id": null,
                "name": row.name,
                "kind": "chat",
                "status": "active",
                "active_agents": row.active_agents,
                "pending": row.total,
                "derived": true,
            }))
            .collect(),
    ))
}

/// `GET /api/handoff/csat` — ratings joined to their transcript so the console
/// shows the customer and agent instead of empty cells.
pub async fn list_csat(
    headers: HeaderMap,
) -> Result<Json<Vec<serde_json::Value>>, (StatusCode, String)> {
    let actor = require_actor(&headers)?;
    let mut conn = queue_conn()?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        session_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Integer)]
        rating: i32,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        comment: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        submitted_at: DateTime<Utc>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        customer: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        agent: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        channel: Option<String>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT r.id, r.session_id, r.rating, r.comment, r.submitted_at, \
                t.customer, t.agent, t.channel \
         FROM conversation_ratings r \
         LEFT JOIN handoff_transcripts t ON t.session_id = r.session_id AND t.branch_id = r.branch_id \
         WHERE r.branch_id = $1 ORDER BY r.submitted_at DESC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(actor.branch_id)
    .load(&mut conn)
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("load CSAT: {e}")))?;
    Ok(Json(
        rows.into_iter()
            .map(|row| serde_json::json!({
                "id": row.id,
                "session_id": row.session_id,
                "rating": row.rating,
                "comment": row.comment,
                "submitted_at": row.submitted_at,
                "customer": row.customer,
                "agent": row.agent,
                "channel": row.channel,
            }))
            .collect(),
    ))
}

/// `POST /api/handoff/csat` — a rating without resolving (post-close survey).
#[derive(Debug, Deserialize)]
pub struct RatingRequest {
    pub session_id: Uuid,
    pub rating: i32,
    #[serde(default)]
    pub comment: Option<String>,
}

pub async fn rate_session(
    headers: HeaderMap,
    Json(req): Json<RatingRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let actor = require_actor(&headers)?;
    if !(1..=5).contains(&req.rating) {
        return Err(api_error(
            StatusCode::BAD_REQUEST,
            "rating must be between 1 and 5",
        ));
    }
    let mut conn = queue_conn()?;
    super::queue::store_rating(
        &mut conn,
        actor.branch_id,
        Some(req.session_id),
        req.rating,
        req.comment.as_deref(),
    )?;
    Ok(Json(serde_json::json!({ "saved": true, "rating": req.rating })))
}

/// `GET /api/handoff/sla` — computed from stored transcripts and ratings.
/// Percentages are `null` when there is no data, so the console can say "no
/// data yet" instead of showing a misleading 0%.
pub async fn get_sla(
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let actor = require_actor(&headers)?;
    let mut conn = queue_conn()?;

    #[derive(diesel::QueryableByName)]
    struct Totals {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        first_ok: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        first_total: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        res_ok: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        total: i64,
    }
    let totals: Totals = diesel::sql_query(
        "SELECT (COUNT(*) FILTER (WHERE first_response_seconds IS NOT NULL \
                                   AND first_response_seconds <= 30))::BIGINT AS first_ok, \
                (COUNT(*) FILTER (WHERE first_response_seconds IS NOT NULL))::BIGINT AS first_total, \
                (COUNT(*) FILTER (WHERE duration_seconds <= 14400))::BIGINT AS res_ok, \
                COUNT(*)::BIGINT AS total \
         FROM handoff_transcripts WHERE branch_id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(actor.branch_id)
    .get_result(&mut conn)
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("load SLA: {e}")))?;

    #[derive(diesel::QueryableByName)]
    struct Ratings {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        ok: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        total: i64,
    }
    let ratings: Ratings = diesel::sql_query(
        "SELECT (COUNT(*) FILTER (WHERE rating >= 4))::BIGINT AS ok, COUNT(*)::BIGINT AS total \
         FROM conversation_ratings WHERE branch_id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(actor.branch_id)
    .get_result(&mut conn)
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("load rating totals: {e}")))?;

    #[derive(diesel::QueryableByName)]
    struct BreachRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        user_name: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        channel: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        waiting_since: DateTime<Utc>,
    }
    let breaches: Vec<serde_json::Value> = diesel::sql_query(
        "SELECT q.id, COALESCE(NULLIF(q.user_name, ''), u.email, '') AS user_name, \
                COALESCE(NULLIF(q.channel, ''), 'chat') AS channel, q.waiting_since \
         FROM handoff_queue q LEFT JOIN users u ON u.id = q.user_id \
         WHERE q.branch_id = $1 AND q.status IN ('queued', 'pending', 'open', 'requested') \
           AND q.waiting_since < NOW() - INTERVAL '30 seconds' \
         ORDER BY q.waiting_since ASC LIMIT 100",
    )
    .bind::<diesel::sql_types::Uuid, _>(actor.branch_id)
    .load::<BreachRow>(&mut conn)
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("load breaches: {e}")))?
    .into_iter()
    .map(|row| serde_json::json!({
        "id": row.id,
        "user_name": row.user_name,
        "channel": row.channel,
        "waiting_since": row.waiting_since,
        "elapsed_seconds": (Utc::now() - row.waiting_since).num_seconds(),
    }))
    .collect();

    let percent = |ok: i64, total: i64| -> Option<i64> {
        (total > 0).then(|| ok.saturating_mul(100) / total)
    };

    Ok(Json(serde_json::json!({
        "first_response_pct": percent(totals.first_ok, totals.first_total),
        "resolution_pct": percent(totals.res_ok, totals.total),
        "csat_pct": percent(ratings.ok, ratings.total),
        "transcripts": totals.total,
        "ratings": ratings.total,
        "breaches": breaches,
    })))
}

/// `GET /api/handoff/deflection`
pub async fn list_deflection(
    headers: HeaderMap,
) -> Result<Json<Vec<serde_json::Value>>, (StatusCode, String)> {
    let actor = require_actor(&headers)?;
    let mut conn = queue_conn()?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Text)]
        reason: String,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        count: i64,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT COALESCE(NULLIF(reason, ''), 'uncategorized') AS reason, COUNT(*)::BIGINT AS count \
         FROM handoff_queue WHERE branch_id = $1 GROUP BY 1 ORDER BY count DESC LIMIT 20",
    )
    .bind::<diesel::sql_types::Uuid, _>(actor.branch_id)
    .load(&mut conn)
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("load deflection: {e}")))?;
    Ok(Json(
        rows.into_iter()
            .map(|row| serde_json::json!({ "reason": row.reason, "count": row.count }))
            .collect(),
    ))
}
