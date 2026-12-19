//! Verified banking reconciliation: runs count only persisted, validated
//! links between real statement records, never historical summary rows.

use axum::extract::{Json, Path, Query};
use axum::http::{HeaderMap, StatusCode};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::OptionalExtension;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

use crate::branch_scope::resolve_branch;
use crate::db;
use crate::reconcile_evidence::{
    reporting_window, status_is_eligible, suggest_matches, summarize_verified, validate_match_pair,
    EligibleEntry,
};
use crate::reconcile_store::{
    execute_reconcile, load_account, load_entries, load_links, load_match_rules, parse_boundary,
    split_links, EntryRow, LinkRow,
};
use crate::storage;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReconcileResult {
    pub id: Uuid,
    pub period: String,
    pub matched: i64,
    pub unmatched: i64,
    pub total_amount: String,
    pub status: String,
    pub created_at: chrono::DateTime<Utc>,
    #[serde(default)] pub verified: bool,
    #[serde(default)] pub synthetic: bool,
    #[serde(default)] pub run_kind: String,
    #[serde(default)] pub account_id: Option<Uuid>,
    #[serde(default)] pub currency: Option<String>,
    #[serde(default)] pub window_start: Option<chrono::DateTime<Utc>>,
    #[serde(default)] pub window_end: Option<chrono::DateTime<Utc>>,
    #[serde(default)] pub confirmed_amount: String,
    #[serde(default)] pub suggested_amount: String,
    #[serde(default)] pub unmatched_amount: String,
    #[serde(default)] pub error_reason: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct ReconcileRequest {
    #[serde(default)] pub account_id: Option<Uuid>,
    #[serde(default)] pub currency: Option<String>,
    #[serde(default, alias = "from_date", alias = "start_date", alias = "start")] pub from: Option<String>,
    #[serde(default, alias = "to_date_exclusive", alias = "end_date", alias = "end")] pub to: Option<String>,
    #[serde(default)] pub period: Option<String>,
}
#[derive(Debug, Default, Deserialize)]
pub struct PairsQuery {
    #[serde(default)] pub account_id: Option<Uuid>,
    #[serde(default)] pub currency: Option<String>,
    #[serde(default)] pub from: Option<String>,
    #[serde(default)] pub to: Option<String>,
}
#[derive(Debug, Deserialize)]
pub struct MatchPayload {
    pub bank_id: Uuid,
    pub platform_id: Uuid,
}
pub(crate) fn parse_decimal(s: &str) -> Result<Decimal, (StatusCode, String)> {
    s.parse::<Decimal>()
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid decimal '{s}': {e}")))
}
fn finish_reconcile_failure(
    conn: &mut PgConnection,
    branch: Uuid,
    request: &ReconcileRequest,
    now: DateTime<Utc>,
    reason: &str,
) {
    let id = Uuid::new_v4();
    // Previous verified runs stay intact; this failed run keeps status = 'failed'.
    let period = request.period.as_deref().map(str::trim).filter(|v| !v.is_empty())
        .map(String::from).unwrap_or_else(|| now.format("%Y-%m").to_string());
    let currency = request.currency.as_deref().map(str::trim).filter(|v| !v.is_empty())
        .map(|v| v.to_ascii_uppercase());
    let result = diesel::sql_query(
        "INSERT INTO banking_reconcile_results
            (id, period, matched, unmatched, total_amount, status, created_at, branch_id,
             verified, synthetic, run_kind, account_id, currency, window_start, window_end,
             confirmed_amount, suggested_amount, unmatched_amount, error_reason)
         VALUES ($1, $2, 0, 0, 0, 'failed', $3, $4, FALSE, FALSE, 'verified',
                 $5, $6, NULL, NULL, 0, 0, 0, $7)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Text, _>(&period)
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(request.account_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(currency.as_deref())
    .bind::<diesel::sql_types::Text, _>(reason)
    .execute(conn);
    if let Err(error) = result {
        log::error!("Failed to record failed banking reconciliation run for branch {branch}: {error}");
    }
}

pub async fn reconcile(
    headers: HeaderMap,
    body: Option<Json<ReconcileRequest>>,
) -> Result<Json<ReconcileResult>, (StatusCode, String)> {
    storage::ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let request = body.map(|Json(value)| value).unwrap_or_default();
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let now = Utc::now();
    match execute_reconcile(&mut conn, branch, &request, now) {
        Ok(result) => Ok(Json(result)),
        Err(error) => {
            finish_reconcile_failure(&mut conn, branch, &request, now, &error.1);
            Err(error)
        }
    }
}

pub async fn list_reconcile_pairs(
    headers: HeaderMap,
    Query(query): Query<PairsQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    // Real banking_transactions identifiers inside the reporting timezone window
    // (booked_at >= start, booked_at < end); synthetic summary rows are excluded.
    storage::ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let account = load_account(&mut conn, branch, query.account_id).map_err(db::map_diesel_err)?;
    if query.account_id.is_some() && account.is_none() {
        return Err((StatusCode::NOT_FOUND, "Selected account was not found".to_string()));
    }
    let account_currency = account
        .as_ref()
        .map(|row| row.currency.trim().to_ascii_uppercase())
        .filter(|value| !value.is_empty());
    let requested_currency = query
        .currency
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_ascii_uppercase());
    let currency = requested_currency.or_else(|| {
        if query.account_id.is_some() { account_currency } else { None }
    });
    let timezone = account
        .as_ref()
        .map(|row| row.timezone.trim())
        .filter(|value| !value.is_empty())
        .unwrap_or("UTC");
    let (window_start, window_end) = match (query.from.as_deref(), query.to.as_deref()) {
        (Some(from), Some(to)) => {
            let start = parse_boundary(from, "start")?;
            let end = parse_boundary(to, "end")?;
            let (start, end) = reporting_window(start, end, timezone).map_err(|reason| {
                (StatusCode::BAD_REQUEST, format!("Invalid booking interval: {reason}"))
            })?;
            (Some(start), Some(end))
        }
        (None, None) => (None, None),
        _ => {
            return Err((
                StatusCode::BAD_REQUEST,
                "Both from and to booking boundaries are required".to_string(),
            ));
        }
    };
    let rows = load_entries(
        &mut conn,
        branch,
        query.account_id,
        currency.as_deref(),
        window_start,
        window_end,
    )
    .map_err(db::map_diesel_err)?;
    let eligible_rows: Vec<&EntryRow> = rows
        .iter()
        .filter(|row| status_is_eligible(&row.status))
        .collect();
    let eligible: Vec<EligibleEntry> = eligible_rows.iter().map(|row| row.eligible_entry()).collect();
    let (tolerance, tolerance_window) = load_match_rules(&mut conn, branch).map_err(db::map_diesel_err)?;
    let link_rows = load_links(&mut conn, branch).map_err(db::map_diesel_err)?;
    let (confirmed, mut suggested_links) = split_links(&link_rows);
    let computed = suggest_matches(&eligible, &confirmed, tolerance, tolerance_window);
    for item in &computed {
        suggested_links.push((item.bank_id, item.platform_id));
    }
    let summary = summarize_verified(&eligible, &confirmed, &suggested_links, tolerance, tolerance_window);
    let mut confirmed_by_row: HashMap<Uuid, (Uuid, Option<String>)> = HashMap::new();
    for link in &link_rows {
        if link.status.eq_ignore_ascii_case("confirmed") {
            confirmed_by_row.insert(link.bank_id, (link.platform_id, link.reason.clone()));
            confirmed_by_row.insert(link.platform_id, (link.bank_id, link.reason.clone()));
        }
    }
    let mut suggestion_by_row: HashMap<Uuid, &'static str> = HashMap::new();
    for item in &computed {
        suggestion_by_row.insert(item.bank_id, item.reason);
        suggestion_by_row.insert(item.platform_id, item.reason);
    }
    let items: Vec<serde_json::Value> = eligible_rows
        .iter()
        .map(|row| {
            let matched = summary.covered_ids.contains(&row.id);
            let partner = if matched {
                confirmed_by_row.get(&row.id).map(|(id, _)| *id)
            } else {
                None
            };
            let reason_code = if matched {
                confirmed_by_row
                    .get(&row.id)
                    .and_then(|(_, reason)| reason.clone())
                    .or_else(|| Some("manual_confirmation".to_string()))
            } else {
                suggestion_by_row.get(&row.id).map(|reason| (*reason).to_string())
            };
            let suggested = !matched && suggestion_by_row.contains_key(&row.id);
            let review_required = suggested && reason_code.as_deref() != Some("exact_reference");
            let match_reason = reason_code.clone();
            serde_json::json!({
                "id": row.id, "transaction_id": row.id, "account_id": row.account_id,
                "description": row.description.clone(), "amount": row.amount.to_string(),
                "currency": row.currency.clone(),
                "date": row.booked_at.format("%Y-%m-%d").to_string(),
                "booked_at": row.booked_at,
                "platform": if row.side.eq_ignore_ascii_case("bank") { "bank" } else { "platform" },
                "source": row.side.clone(), "side": row.side.clone(),
                "status": row.status.clone(), "external_reference": row.external_reference.clone(),
                "reference": row.external_reference.clone(), "counterparty": row.counterparty.clone(),
                "matched": matched, "matched_with": partner, "suggested": suggested,
                "review_required": review_required, "reason": reason_code, "match_reason": match_reason,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({
        "items": items,
        "counts": {
            "eligible": summary.eligible, "matched": summary.matched, "unmatched": summary.unmatched,
            "confirmed_amount": summary.confirmed_amount.to_string(),
            "suggested_amount": summary.suggested_amount.to_string(),
            "unmatched_amount": summary.unmatched_amount.to_string(),
        }
    })))
}

pub async fn list_manual_matches(
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    crate::records::list_manual_matches(headers).await
}

enum MatchFailure {
    Response(StatusCode, String),
    Database(diesel::result::Error),
}

impl From<diesel::result::Error> for MatchFailure {
    fn from(error: diesel::result::Error) -> Self {
        Self::Database(error)
    }
}

fn reject_match(status: StatusCode, reason: &str) -> MatchFailure {
    MatchFailure::Response(status, reason.to_string())
}

fn match_recorded(match_id: Uuid, payload: &MatchPayload, idempotent: bool) -> serde_json::Value {
    serde_json::json!({"success": true, "match_id": match_id, "bank_id": payload.bank_id,
        "platform_id": payload.platform_id, "matched": true, "idempotent": idempotent,
        "message": "Manual match recorded"})
}

#[derive(diesel::QueryableByName)]
struct IdRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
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
    // Platform reconciliation links live in banking_reconcile_matches only;
    // invoice payments and balances are never touched here.
    let outcome = conn.transaction::<serde_json::Value, MatchFailure, _>(|tx| {
        let rows: Vec<EntryRow> = diesel::sql_query(
            "SELECT id, branch_id, account_id, currency, amount, booked_at, status, side,
                    external_reference, counterparty, description
             FROM banking_transactions
             WHERE id IN ($1, $2)
             ORDER BY id ASC
             FOR UPDATE",
        )
        .bind::<diesel::sql_types::Uuid, _>(payload.bank_id)
        .bind::<diesel::sql_types::Uuid, _>(payload.platform_id)
        .load(tx)?;
        if rows.len() != 2 {
            return Err(reject_match(
                StatusCode::NOT_FOUND,
                "Both statement lines must exist in the selected workspace",
            ));
        }
        let bank_row = match rows.iter().find(|row| row.id == payload.bank_id) {
            Some(row) => EntryRow::clone(row),
            None => return Err(reject_match(StatusCode::NOT_FOUND, "The statement line no longer exists")),
        };
        let platform_row = match rows.iter().find(|row| row.id == payload.platform_id) {
            Some(row) => EntryRow::clone(row),
            None => return Err(reject_match(StatusCode::NOT_FOUND, "The matching record no longer exists")),
        };
        if bank_row.branch_id != branch || platform_row.branch_id != branch {
            return Err(reject_match(StatusCode::BAD_REQUEST, "wrong_scope"));
        }
        if !bank_row.side.eq_ignore_ascii_case("bank")
            || !platform_row.side.eq_ignore_ascii_case("platform")
        {
            return Err(reject_match(StatusCode::BAD_REQUEST, "wrong_side"));
        }
        let bank_entry = bank_row.eligible_entry();
        let platform_entry = platform_row.eligible_entry();
        let (tolerance, tolerance_window) = load_match_rules(tx, branch)?;
        if let Err(reason) = validate_match_pair(&bank_entry, &platform_entry, tolerance, tolerance_window) {
            let status = if reason == "ineligible_status" {
                StatusCode::CONFLICT
            } else {
                StatusCode::BAD_REQUEST
            };
            return Err(reject_match(status, reason));
        }
        let links: Vec<LinkRow> = diesel::sql_query(
            "SELECT id, bank_id, platform_id, status, reason
             FROM banking_reconcile_matches
             WHERE branch_id = $1 AND (bank_id IN ($2, $3) OR platform_id IN ($2, $3))
             ORDER BY created_at ASC, id ASC
             FOR UPDATE",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Uuid, _>(payload.bank_id)
        .bind::<diesel::sql_types::Uuid, _>(payload.platform_id)
        .load(tx)?;
        if let Some(link) = links.iter().find(|link| {
            link.bank_id == payload.bank_id && link.platform_id == payload.platform_id
        }) {
            let was_confirmed = link.status.eq_ignore_ascii_case("confirmed");
            if !was_confirmed {
                diesel::sql_query(
                    "UPDATE banking_reconcile_matches
                     SET status = 'confirmed', currency = $2, amount = $3, reason = $4
                     WHERE id = $1 AND branch_id = $5",
                )
                .bind::<diesel::sql_types::Uuid, _>(link.id)
                .bind::<diesel::sql_types::Text, _>(&bank_entry.currency)
                .bind::<diesel::sql_types::Numeric, _>(bank_entry.amount)
                .bind::<diesel::sql_types::Text, _>("manual_confirmation")
                .bind::<diesel::sql_types::Uuid, _>(branch)
                .execute(tx)?;
            }
            return Ok(match_recorded(link.id, &payload, was_confirmed));
        }
        if links.first().is_some() {
            return Err(reject_match(
                StatusCode::CONFLICT,
                "already-consumed: a record already has a reconciliation link",
            ));
        }
        let match_id = Uuid::new_v4();
        let inserted = diesel::sql_query(
            "INSERT INTO banking_reconcile_matches
                (id, bank_id, platform_id, branch_id, currency, amount, status, reason)
             VALUES ($1, $2, $3, $4, $5, $6, 'confirmed', 'manual_confirmation')
             ON CONFLICT DO NOTHING",
        )
        .bind::<diesel::sql_types::Uuid, _>(match_id)
        .bind::<diesel::sql_types::Uuid, _>(payload.bank_id)
        .bind::<diesel::sql_types::Uuid, _>(payload.platform_id)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Text, _>(&bank_entry.currency)
        .bind::<diesel::sql_types::Numeric, _>(bank_entry.amount)
        .execute(tx)?;
        if inserted == 0 {
            let existing: Option<Uuid> = diesel::sql_query(
                "SELECT id FROM banking_reconcile_matches
                 WHERE branch_id = $1 AND bank_id = $2 AND platform_id = $3 LIMIT 1",
            )
            .bind::<diesel::sql_types::Uuid, _>(branch)
            .bind::<diesel::sql_types::Uuid, _>(payload.bank_id)
            .bind::<diesel::sql_types::Uuid, _>(payload.platform_id)
            .get_result::<IdRow>(tx)
            .optional()?
            .map(|row| row.id);
            if let Some(id) = existing {
                return Ok(match_recorded(id, &payload, true));
            }
            return Err(reject_match(
                StatusCode::CONFLICT,
                "already-consumed: a record already has a reconciliation link",
            ));
        }
        Ok(match_recorded(match_id, &payload, false))
    });
    match outcome {
        Ok(value) => Ok(Json(value)),
        Err(MatchFailure::Response(status, message)) => Err((status, message)),
        Err(MatchFailure::Database(error)) => Err(db::map_diesel_err(error)),
    }
}

/// Platform sync records a truthful attempt outcome and, without an adapter,
/// answers with a stable reason and "no bank connector is configured".
pub async fn sync_platform(
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    crate::platform_sync::sync_platform(headers, id).await
}

#[cfg(test)]
#[path = "handlers_tests.rs"]
mod handlers_tests;
