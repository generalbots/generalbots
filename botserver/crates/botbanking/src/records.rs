//! Transaction, platform and report read/write handlers for Banking.

use axum::extract::Json;
use axum::http::{HeaderMap, StatusCode};
use chrono::Utc;
use diesel::RunQueryDsl;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::branch_scope::resolve_branch;
use crate::db;
use crate::handlers::parse_decimal;
use crate::reconcile_store::LinkRow;
use crate::storage;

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
    /// Historical column kept for audit; never treated as a verified sync.
    pub last_sync: Option<chrono::DateTime<Utc>>,
    pub last_attempt: Option<chrono::DateTime<Utc>>,
    pub last_verified_success: Option<chrono::DateTime<Utc>>,
    pub sync_outcome: String,
    pub sync_error: Option<String>,
    pub last_imported_rows: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub id: Uuid,
    pub name: String,
    pub kind: String,
    pub period: String,
    pub url: String,
    pub created_at: chrono::DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matched: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unmatched: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_amount: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmed_amount: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_amount: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unmatched_amount: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct NewTransaction {
    pub account_id: Uuid,
    pub kind: String,
    pub amount: String,
    pub currency: String,
    pub description: String,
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
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)] last_attempt: Option<chrono::DateTime<Utc>>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)] last_verified_success: Option<chrono::DateTime<Utc>>,
        #[diesel(sql_type = diesel::sql_types::Text)] sync_outcome: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)] sync_error: Option<String>,
        #[diesel(sql_type = diesel::sql_types::BigInt)] last_imported_rows: i64,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, name, kind, status, last_sync,
                last_sync_attempt_at AS last_attempt, last_verified_sync_at AS last_verified_success,
                last_sync_outcome AS sync_outcome, last_sync_error AS sync_error,
                last_imported_rows
         FROM banking_platforms WHERE branch_id = $1 ORDER BY name ASC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(rows.into_iter().map(|r| Platform {
        id: r.id, name: r.name, kind: r.kind, status: r.status, last_sync: r.last_sync,
        last_attempt: r.last_attempt, last_verified_success: r.last_verified_success,
        sync_outcome: r.sync_outcome, sync_error: r.sync_error,
        last_imported_rows: r.last_imported_rows,
    }).collect()))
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
    let mut reports: Vec<Report> = rows.into_iter().map(|r| Report {
        id: r.id, name: r.name, kind: r.kind, period: r.period, url: r.url, created_at: r.created_at,
        status: None, matched: None, unmatched: None, total_amount: None,
        confirmed_amount: None, suggested_amount: None, unmatched_amount: None,
    }).collect();
    #[derive(diesel::QueryableByName)]
    struct RunRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] period: String,
        #[diesel(sql_type = diesel::sql_types::BigInt)] matched: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)] unmatched: i64,
        #[diesel(sql_type = diesel::sql_types::Numeric)] total_amount: Decimal,
        #[diesel(sql_type = diesel::sql_types::Numeric)] confirmed_amount: Decimal,
        #[diesel(sql_type = diesel::sql_types::Numeric)] suggested_amount: Decimal,
        #[diesel(sql_type = diesel::sql_types::Numeric)] unmatched_amount: Decimal,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] created_at: chrono::DateTime<Utc>,
    }
    let runs: Vec<RunRow> = diesel::sql_query(
        "SELECT id, period, matched, unmatched, total_amount, confirmed_amount,
                suggested_amount, unmatched_amount, status, created_at
         FROM banking_reconcile_results
         WHERE branch_id = $1 AND verified = TRUE AND status = 'completed'
         ORDER BY created_at DESC LIMIT 100",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    reports.extend(runs.into_iter().map(|r| Report {
        id: r.id,
        name: format!("Reconciliation report {}", r.period),
        kind: "reconciliation".to_string(),
        period: r.period,
        url: format!("/api/banking/reports/{}", r.id),
        created_at: r.created_at,
        status: Some(r.status),
        matched: Some(r.matched),
        unmatched: Some(r.unmatched),
        total_amount: Some(r.total_amount.to_string()),
        confirmed_amount: Some(r.confirmed_amount.to_string()),
        suggested_amount: Some(r.suggested_amount.to_string()),
        unmatched_amount: Some(r.unmatched_amount.to_string()),
    }));
    reports.sort_by(|left, right| right.created_at.cmp(&left.created_at));
    Ok(Json(reports))
}

pub async fn list_manual_matches(
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    storage::ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let rows: Vec<LinkRow> = diesel::sql_query(
        "SELECT id, bank_id, platform_id, status, reason
         FROM banking_reconcile_matches
         WHERE branch_id = $1 AND status = 'confirmed'
         ORDER BY created_at DESC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(serde_json::json!({
        "items": rows.into_iter().map(|r| serde_json::json!({
            "id": r.id, "bank_id": r.bank_id, "platform_id": r.platform_id,
            "status": r.status, "reason": r.reason,
        })).collect::<Vec<_>>()
    })))
}
