//! Truthful platform sync outcomes (#4381).
//!
//! A platform row never advances its verified timestamp, balance or status
//! from a local update. Until a bank connector actually responds and imports
//! data, the attempt is stored as unsupported/failed and the previous verified
//! success remains intact.

use axum::extract::Json;
use axum::http::{HeaderMap, StatusCode};
use chrono::Utc;
use diesel::{OptionalExtension, RunQueryDsl};
use uuid::Uuid;

use crate::bank_feed::{platform_sync_decision, SyncDecision, SyncOutcome};
use crate::branch_scope::resolve_branch;
use crate::db;
use crate::storage;

struct PlatformSyncRow {
    id: Uuid,
    status: String,
}

#[derive(diesel::QueryableByName)]
struct PlatformSyncDbRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
}

fn load_platform(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    id: Uuid,
) -> Result<Option<PlatformSyncRow>, (StatusCode, String)> {
    let row: Option<PlatformSyncDbRow> = diesel::sql_query(
        "SELECT id, status FROM banking_platforms WHERE id = $1 AND branch_id = $2 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result(conn)
    .optional()
    .map_err(db::map_diesel_err)?;
    Ok(row.map(|value| PlatformSyncRow {
        id: value.id,
        status: value.status,
    }))
}

fn record_attempt(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    platform: &PlatformSyncRow,
    decision: &SyncDecision,
    now: chrono::DateTime<Utc>,
) -> Result<(), (StatusCode, String)> {
    if decision.advanced_verified_success {
        diesel::sql_query(
            "UPDATE banking_platforms
             SET last_sync_attempt_at = $1, last_sync_outcome = 'succeeded',
                 last_sync_error = NULL, last_verified_sync_at = $1,
                 last_sync = $1, last_imported_rows = $2
             WHERE id = $3 AND branch_id = $4",
        )
        .bind::<diesel::sql_types::Timestamptz, _>(now)
        .bind::<diesel::sql_types::BigInt, _>(decision.fetched_rows)
        .bind::<diesel::sql_types::Uuid, _>(platform.id)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .execute(conn)
        .map_err(db::map_diesel_err)?;
    } else {
        // Only attempt metadata changes. Historical last_sync, verified time,
        // imported row count, status and any balance stay untouched.
        diesel::sql_query(
            "UPDATE banking_platforms
             SET last_sync_attempt_at = $1, last_sync_outcome = $2, last_sync_error = $3
             WHERE id = $4 AND branch_id = $5",
        )
        .bind::<diesel::sql_types::Timestamptz, _>(now)
        .bind::<diesel::sql_types::Text, _>(decision.outcome.as_str())
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(decision.reason)
        .bind::<diesel::sql_types::Uuid, _>(platform.id)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .execute(conn)
        .map_err(db::map_diesel_err)?;
    }
    Ok(())
}

pub async fn sync_platform(
    headers: HeaderMap,
    id: Uuid,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    storage::ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    // Ownership is resolved from the verified branch claim on every action.
    let platform = match load_platform(&mut conn, branch, id)? {
        Some(platform) => platform,
        None => return Err((StatusCode::NOT_FOUND, format!("Platform {id} not found"))),
    };
    let now = Utc::now();
    let decision = platform_sync_decision(&platform.status, false);
    record_attempt(&mut conn, branch, &platform, &decision, now)?;
    match decision.outcome {
        SyncOutcome::Succeeded => Ok(Json(serde_json::json!({
            "success": true,
            "platform_id": platform.id,
            "outcome": decision.outcome.as_str(),
            "reason": decision.reason,
            "imported_rows": decision.fetched_rows,
            "last_attempt": now,
            "last_verified_success": now,
            "last_sync": now,
            "status": platform.status,
        }))),
        _ => {
            let reason = decision.reason.unwrap_or("connector_unavailable");
            let detail = if decision.outcome == SyncOutcome::Disconnected {
                format!("Platform {} is disconnected", platform.id)
            } else {
                format!(
                    "Platform {} synchronization is unavailable: no bank connector is configured",
                    platform.id
                )
            };
            Err((
                StatusCode::SERVICE_UNAVAILABLE,
                format!("{reason}: {detail}"),
            ))
        }
    }
}
