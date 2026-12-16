use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use chrono::Utc;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use diesel::{OptionalExtension, RunQueryDsl};

use crate::db;
use crate::storage;

use crate::branch_scope::resolve_branch;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transaction {
    pub id: Uuid,
    pub account_id: Uuid,
    pub kind: String,
    pub amount: String,
    pub currency: String,
    pub description: String,
    pub status: String,
    pub created_at: chrono::DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Platform {
    pub id: Uuid,
    pub name: String,
    pub kind: String,
    pub status: String,
    pub last_sync: Option<chrono::DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReconcileResult {
    pub id: Uuid,
    pub period: String,
    pub matched: i64,
    pub unmatched: i64,
    pub total_amount: String,
    pub status: String,
    pub created_at: chrono::DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub id: Uuid,
    pub name: String,
    pub kind: String,
    pub period: String,
    pub url: String,
    pub created_at: chrono::DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct NewTransaction {
    pub account_id: Uuid,
    pub kind: String,
    pub amount: String,
    pub currency: String,
    pub description: String,
}

fn parse_decimal(s: &str) -> Result<Decimal, (StatusCode, String)> {
    s.parse::<Decimal>().map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid decimal '{s}': {e}")))
}

pub async fn list_transactions(headers: HeaderMap) -> Result<Json<Vec<Transaction>>, (StatusCode, String)> {
    storage::ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)] account_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] kind: String,
        #[diesel(sql_type = diesel::sql_types::Numeric)] amount: Decimal,
        #[diesel(sql_type = diesel::sql_types::Text)] currency: String,
        #[diesel(sql_type = diesel::sql_types::Text)] description: String,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] created_at: chrono::DateTime<Utc>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, account_id, kind, amount, currency, description, status, created_at
         FROM banking_transactions WHERE branch_id = $1 ORDER BY created_at DESC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(rows.into_iter().map(|r| Transaction {
        id: r.id, account_id: r.account_id, kind: r.kind, amount: r.amount.to_string(),
        currency: r.currency, description: r.description, status: r.status, created_at: r.created_at,
    }).collect()))
}

pub async fn create_transaction(headers: HeaderMap, Json(req): Json<NewTransaction>) -> Result<Json<Transaction>, (StatusCode, String)> {
    storage::ensure_schema_sync()?;
    let amount = parse_decimal(&req.amount)?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let id = Uuid::new_v4();
    let now = Utc::now();
    diesel::sql_query(
        "INSERT INTO banking_transactions (id, account_id, kind, amount, currency, description, status, created_at, branch_id)
         VALUES ($1, $2, $3, $4, $5, $6, 'pending', $7, $8)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(req.account_id)
    .bind::<diesel::sql_types::Text, _>(&req.kind)
    .bind::<diesel::sql_types::Numeric, _>(amount)
    .bind::<diesel::sql_types::Text, _>(&req.currency)
    .bind::<diesel::sql_types::Text, _>(&req.description)
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(Transaction {
        id, account_id: req.account_id, kind: req.kind, amount: amount.to_string(),
        currency: req.currency, description: req.description, status: "pending".to_string(), created_at: now,
    }))
}

pub async fn list_platforms(headers: HeaderMap) -> Result<Json<Vec<Platform>>, (StatusCode, String)> {
    storage::ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] name: String,
        #[diesel(sql_type = diesel::sql_types::Text)] kind: String,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)] last_sync: Option<chrono::DateTime<Utc>>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, name, kind, status, last_sync FROM banking_platforms WHERE branch_id = $1 ORDER BY name ASC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(rows.into_iter().map(|r| Platform {
        id: r.id, name: r.name, kind: r.kind, status: r.status, last_sync: r.last_sync,
    }).collect()))
}

pub async fn reconcile(headers: HeaderMap) -> Result<Json<ReconcileResult>, (StatusCode, String)> {
    storage::ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let period = Utc::now().format("%Y-%m").to_string();
    let now = Utc::now();
    #[derive(diesel::QueryableByName)]
    struct TxnRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)] total_count: i64,
        #[diesel(sql_type = diesel::sql_types::Numeric)] total_amount: Decimal,
    }
    let stats: TxnRow = diesel::sql_query(
        "SELECT COUNT(*) AS total_count, COALESCE(SUM(amount), 0) AS total_amount
         FROM banking_transactions WHERE status != 'reconciled' AND branch_id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result(&mut conn)
    .map_err(db::map_diesel_err)?;
    #[derive(diesel::QueryableByName)]
    struct MatchRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)] matched: i64,
    }
    let verified: MatchRow = diesel::sql_query(
        "SELECT COUNT(DISTINCT m.bank_id) AS matched
         FROM banking_reconcile_matches m
         JOIN banking_transactions t
           ON t.id = m.bank_id AND t.branch_id = m.branch_id
         WHERE m.branch_id = $1 AND t.status != 'reconciled'",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result(&mut conn)
    .map_err(db::map_diesel_err)?;
    let matched = verified.matched.max(0).min(total_count);
    let unmatched = total_count - matched;
    let id = Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO banking_reconcile_results (id, period, matched, unmatched, total_amount, status, created_at, branch_id)
         VALUES ($1, $2, $3, $4, $5, 'completed', $6, $7)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Text, _>(&period)
    .bind::<diesel::sql_types::BigInt, _>(matched)
    .bind::<diesel::sql_types::BigInt, _>(unmatched)
    .bind::<diesel::sql_types::Numeric, _>(stats.total_amount)
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(ReconcileResult {
        id, period, matched, unmatched,
        total_amount: stats.total_amount.to_string(),
        status: "completed".to_string(), created_at: now,
    }))
}

pub async fn get_report(headers: HeaderMap) -> Result<Json<Vec<Report>>, (StatusCode, String)> {
    storage::ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] name: String,
        #[diesel(sql_type = diesel::sql_types::Text)] kind: String,
        #[diesel(sql_type = diesel::sql_types::Text)] period: String,
        #[diesel(sql_type = diesel::sql_types::Text)] url: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] created_at: chrono::DateTime<Utc>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, name, kind, period, url, created_at FROM banking_reports WHERE branch_id = $1 ORDER BY created_at DESC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(rows.into_iter().map(|r| Report {
        id: r.id, name: r.name, kind: r.kind, period: r.period, url: r.url, created_at: r.created_at,
    }).collect()))
}

pub async fn list_reconcile_pairs(headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    storage::ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;

    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] period: String,
        #[diesel(sql_type = diesel::sql_types::BigInt)] matched: i64,
        #[diesel(sql_type = diesel::sql_types::Numeric)] total_amount: Decimal,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] created_at: chrono::DateTime<Utc>,
    }

    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, period, matched, total_amount, status, created_at \
         FROM banking_reconcile_results WHERE branch_id = $1 ORDER BY created_at DESC LIMIT 100",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;

    let items: Vec<serde_json::Value> = rows.into_iter().map(|r| serde_json::json!({
        "id": r.id,
        "description": format!("Reconciliation {}", r.period),
        "amount": r.total_amount.to_string(),
        "date": r.created_at.format("%Y-%m-%d").to_string(),
        "platform": "system",
        "matched": r.matched > 0 && r.status == "completed",
        "order_id": r.period,
        "source": "bank",
    })).collect();

    Ok(Json(serde_json::json!({"items": items})))
}

#[derive(Debug, Deserialize)]
pub struct MatchPayload {
    pub bank_id: Uuid,
    pub platform_id: Uuid,
}

pub async fn list_manual_matches(
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    storage::ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)] bank_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)] platform_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] created_at: chrono::DateTime<Utc>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, bank_id, platform_id, created_at \
         FROM banking_reconcile_matches WHERE branch_id = $1 ORDER BY created_at DESC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(serde_json::json!({
        "items": rows.into_iter().map(|r| serde_json::json!({
            "id": r.id,
            "bank_id": r.bank_id,
            "platform_id": r.platform_id,
            "created_at": r.created_at,
        })).collect::<Vec<_>>()
    })))
}

pub async fn manual_match(
    headers: HeaderMap,
    Json(payload): Json<MatchPayload>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    storage::ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    if payload.bank_id == payload.platform_id {
        return Err((
            StatusCode::BAD_REQUEST,
            "A statement line cannot be matched to itself".to_string(),
        ));
    }
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)] count: i64,
    }
    let found: CountRow = diesel::sql_query(
        "SELECT COUNT(*) AS count FROM banking_transactions
         WHERE branch_id = $1 AND id IN ($2, $3)",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(payload.bank_id)
    .bind::<diesel::sql_types::Uuid, _>(payload.platform_id)
    .get_result(&mut conn)
    .map_err(db::map_diesel_err)?;
    if found.count != 2 {
        return Err((
            StatusCode::BAD_REQUEST,
            "Both statement lines must exist in the selected workspace".to_string(),
        ));
    }
    // Idempotent: a retry after a lost response records the same pair once.
    diesel::sql_query(
        "INSERT INTO banking_reconcile_matches (id, bank_id, platform_id, branch_id) \
         VALUES ($1, $2, $3, $4) ON CONFLICT (branch_id, bank_id, platform_id) DO NOTHING",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(payload.bank_id)
    .bind::<diesel::sql_types::Uuid, _>(payload.platform_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(serde_json::json!({
        "success": true,
        "bank_id": payload.bank_id,
        "platform_id": payload.platform_id,
        "matched": true,
        "message": "Manual match recorded"
    })))
}

pub async fn sync_platform(
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    storage::ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;

    #[derive(diesel::QueryableByName)]
    struct IdRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
    }
    let exists: Option<IdRow> = diesel::sql_query(
        "SELECT id FROM banking_platforms WHERE id = $1 AND branch_id = $2 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result(&mut conn)
    .optional()
    .map_err(db::map_diesel_err)?;
    if exists.is_none() {
        return Err((StatusCode::NOT_FOUND, format!("Platform {id} not found")));
    }
    Err((
        StatusCode::SERVICE_UNAVAILABLE,
        format!("Platform {id} synchronization is unavailable: no bank connector is configured"),
    ))
}

#[cfg(test)]
#[path = "handlers_tests.rs"]
mod handlers_tests;
