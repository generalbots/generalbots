use axum::extract::Json;
use axum::http::{HeaderMap, StatusCode};
use diesel::RunQueryDsl;
use rust_decimal::Decimal;
use uuid::Uuid;

use crate::db;
use crate::receipt_mapping::{
    sanitize_trace_reason, validate_trace, ErpMapping, ErpProjectionState,
    ReceiptTrace as MappingReceiptTrace,
};
use crate::storage::ensure_schema_sync;

/// Resolves the caller's tenant branch from the server-minted JWT claims
/// (issue #734). Falls back to the global nil branch so anonymous/system
/// callers keep working, but every query is still constrained by the resolved
/// branch — a tenant can never see another tenant's rows.
fn resolve_branch(headers: &HeaderMap) -> Uuid {
    botcore::shared::tenant::branch_from_claims(headers).unwrap_or_else(Uuid::nil)
}

fn load_receipt_traces(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
) -> Vec<serde_json::Value> {
    #[derive(diesel::QueryableByName)]
    struct TraceRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        org_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        branch_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        operation_id: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        event_type: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        actor: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        event_time: chrono::DateTime<chrono::Utc>,
        #[diesel(sql_type = diesel::sql_types::Text)]
        source: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        reason: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        receipt_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
        payment_id: Option<Uuid>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
        invoice_id: Option<Uuid>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
        source_transaction_id: Option<Uuid>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        import_run_id: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
        consent_connection_id: Option<Uuid>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        account_masked: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        reviewer_id: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        reviewer_decision: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Numeric)]
        amount: Decimal,
        #[diesel(sql_type = diesel::sql_types::Text)]
        currency: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Numeric>)]
        before_amount: Option<Decimal>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Numeric>)]
        after_amount: Option<Decimal>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Date>)]
        booking_date: Option<chrono::NaiveDate>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Date>)]
        payment_date: Option<chrono::NaiveDate>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Date>)]
        invoice_date: Option<chrono::NaiveDate>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
        reversal_of_payment_id: Option<Uuid>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
        erp_entry_id: Option<Uuid>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        erp_account_code: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        erp_journal_id: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        erp_posting_path: Option<String>,
    }
    let rows: Vec<TraceRow> = match diesel::sql_query(
        "SELECT id, org_id, branch_id, operation_id, event_type, actor, event_time, source, reason, \
                receipt_id, payment_id, invoice_id, source_transaction_id, import_run_id, \
                consent_connection_id, account_masked, reviewer_id, reviewer_decision, amount, \
                currency, before_amount, after_amount, booking_date, payment_date, invoice_date, \
                reversal_of_payment_id, erp_entry_id, erp_account_code, erp_journal_id, erp_posting_path \
         FROM billing_receipt_traces WHERE branch_id = $1 \
         ORDER BY event_time DESC, id DESC LIMIT 200",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(conn)
    {
        Ok(rows) => rows,
        Err(error) => {
            log::warn!("ERP receipt trace query failed: {error}");
            Vec::new()
        }
    };
    rows.into_iter()
        .map(|row| {
            let mapping = match (
                row.erp_account_code.as_deref(),
                row.erp_journal_id.as_deref(),
                row.erp_posting_path.as_deref(),
            ) {
                (Some(account), Some(journal), Some(path))
                    if !account.trim().is_empty()
                        && !journal.trim().is_empty()
                        && !path.trim().is_empty() =>
                {
                    Some(ErpMapping {
                        account_code: account.to_string(),
                        journal_id: journal.to_string(),
                        posting_path: path.to_string(),
                    })
                }
                _ => None,
            };
            let mapping_trace = MappingReceiptTrace {
                org_id: row.org_id.to_string(),
                branch_id: row.branch_id.to_string(),
                receipt_id: row.receipt_id.to_string(),
                payment_id: row.payment_id.map(|value| value.to_string()),
                invoice_id: row.invoice_id.map(|value| value.to_string()),
                source_entry_id: row.source_transaction_id.map(|value| value.to_string()),
                import_run_id: row.import_run_id.clone(),
                consent_connection_id: row.consent_connection_id.map(|value| value.to_string()),
                account_masked: row.account_masked.clone(),
                reviewer_id: row.reviewer_id.clone(),
                reviewer_decision: row.reviewer_decision.clone(),
                reviewed_at: None,
                amount_minor: 0,
                currency: row.currency.clone(),
                booking_date: row.booking_date.map(|date| date.to_string()),
                payment_date: row.payment_date.map(|date| date.to_string()),
                invoice_date: row.invoice_date.map(|date| date.to_string()),
                reversal_of_payment_id: row.reversal_of_payment_id.map(|value| value.to_string()),
                erp_entry_id: row.erp_entry_id.map(|value| value.to_string()),
                mapping,
            };
            let mut projection = if validate_trace(&MappingReceiptTrace {
                amount_minor: 1,
                ..mapping_trace.clone()
            })
            .is_err()
            {
                ErpProjectionState::UnpostedUnmapped
            } else {
                mapping_trace.projection_state()
            };
            if mapping_trace.erp_entry_id.is_none()
                && matches!(projection, ErpProjectionState::PendingPosting { .. })
            {
                // No supported ERP posting path is wired for imported receipts;
                // keep the state explicit and never create synthetic entries.
                projection = ErpProjectionState::UnpostedUnmapped;
            }
            serde_json::json!({
                "id": row.id,
                "operation_id": row.operation_id,
                "event_type": row.event_type,
                "actor": row.actor,
                "event_time": row.event_time,
                "source": row.source,
                "reason": sanitize_trace_reason(row.reason.as_deref()),
                "receipt_id": row.receipt_id,
                "payment_id": row.payment_id,
                "invoice_id": row.invoice_id,
                "source_transaction_id": row.source_transaction_id,
                "import_run_id": row.import_run_id,
                "consent_connection_id": row.consent_connection_id,
                "account_masked": row.account_masked,
                "reviewer_id": row.reviewer_id,
                "reviewer_decision": row.reviewer_decision,
                "amount": row.amount.to_string(),
                "currency": row.currency,
                "before_amount": row.before_amount.map(|value| value.to_string()),
                "after_amount": row.after_amount.map(|value| value.to_string()),
                "booking_date": row.booking_date.map(|date| date.to_string()),
                "payment_date": row.payment_date.map(|date| date.to_string()),
                "invoice_date": row.invoice_date.map(|date| date.to_string()),
                "reversal_of_payment_id": row.reversal_of_payment_id,
                "erp_entry_id": row.erp_entry_id,
                "mapping": mapping_trace.mapping.as_ref().map(|mapping| serde_json::json!({
                    "account_code": mapping.account_code.as_str(),
                    "journal_id": mapping.journal_id.as_str(),
                    "posting_path": mapping.posting_path.as_str(),
                })),
                "projection_state": projection.as_str(),
                "posted": projection.is_posted(),
                "unposted": !projection.is_posted(),
            })
        })
        .collect()
}

pub async fn get_receipts(headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let receipts = load_receipt_traces(&mut conn, branch);
    Ok(Json(serde_json::json!({
        "items": receipts,
        "states": ["received", "applied", "outstanding", "unresolved", "reversed"],
        "synthetic_entries": false,
    })))
}

pub async fn get_financial(headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] kind: String,
        #[diesel(sql_type = diesel::sql_types::Text)] description: String,
        #[diesel(sql_type = diesel::sql_types::Numeric)] amount: Decimal,
        #[diesel(sql_type = diesel::sql_types::Text)] category: String,
        #[diesel(sql_type = diesel::sql_types::Date)] entry_date: chrono::NaiveDate,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, kind, description, amount, category, entry_date FROM erp_financial WHERE branch_id = $1 ORDER BY entry_date DESC LIMIT 500",
    ).bind::<diesel::sql_types::Uuid, _>(branch).load(&mut conn).map_err(db::map_diesel_err)?;
    let items: Vec<serde_json::Value> = rows.into_iter().map(|r| serde_json::json!({
        "id": r.id, "kind": r.kind, "description": r.description, "amount": r.amount.to_string(),
        "category": r.category, "date": r.entry_date.to_string(),
    })).collect();
    let receipts = load_receipt_traces(&mut conn, branch);
    Ok(Json(serde_json::json!({
        "items": items,
        "receipts": receipts,
        "states": ["received", "applied", "outstanding", "unresolved", "reversed"],
    })))
}

pub async fn list_inventory(headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] sku: String,
        #[diesel(sql_type = diesel::sql_types::Text)] name: String,
        #[diesel(sql_type = diesel::sql_types::BigInt)] quantity: i64,
        #[diesel(sql_type = diesel::sql_types::Numeric)] unit_cost: Decimal,
        #[diesel(sql_type = diesel::sql_types::Text)] location: String,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, sku, name, quantity, unit_cost, location FROM erp_inventory WHERE branch_id = $1 ORDER BY name ASC LIMIT 500",
    ).bind::<diesel::sql_types::Uuid, _>(branch).load(&mut conn).map_err(db::map_diesel_err)?;
    let items: Vec<serde_json::Value> = rows.into_iter().map(|r| serde_json::json!({
        "id": r.id, "sku": r.sku, "name": r.name, "quantity": r.quantity,
        "unit_cost": r.unit_cost.to_string(), "location": r.location,
    })).collect();
    Ok(Json(serde_json::json!({"items": items})))
}

pub async fn list_procurement(headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] supplier: String,
        #[diesel(sql_type = diesel::sql_types::Jsonb)] items: serde_json::Value,
        #[diesel(sql_type = diesel::sql_types::Numeric)] total: Decimal,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] created_at: chrono::DateTime<chrono::Utc>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, supplier, items, total, status, created_at FROM erp_procurement WHERE branch_id = $1 ORDER BY created_at DESC LIMIT 500",
    ).bind::<diesel::sql_types::Uuid, _>(branch).load(&mut conn).map_err(db::map_diesel_err)?;
    let items: Vec<serde_json::Value> = rows.into_iter().map(|r| serde_json::json!({
        "id": r.id, "supplier": r.supplier, "items": r.items,
        "total": r.total.to_string(), "status": r.status, "created_at": r.created_at,
    })).collect();
    Ok(Json(serde_json::json!({"items": items})))
}

pub async fn list_branches(headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] name: String,
        #[diesel(sql_type = diesel::sql_types::Text)] address: String,
        #[diesel(sql_type = diesel::sql_types::Text)] manager: String,
        #[diesel(sql_type = diesel::sql_types::Bool)] active: bool,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, name, address, manager, active FROM erp_branches WHERE branch_id = $1 ORDER BY name ASC LIMIT 500",
    ).bind::<diesel::sql_types::Uuid, _>(branch).load(&mut conn).map_err(db::map_diesel_err)?;
    let items: Vec<serde_json::Value> = rows.into_iter().map(|r| serde_json::json!({
        "id": r.id, "name": r.name, "address": r.address, "manager": r.manager, "active": r.active,
    })).collect();
    Ok(Json(serde_json::json!({"items": items})))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anonymous_callers_resolve_to_the_nil_branch() {
        // No JWT header: the handler still runs, constrained to the global
        // branch. It must never default to an arbitrary tenant.
        assert_eq!(resolve_branch(&HeaderMap::new()), Uuid::nil());
    }

    #[test]
    fn an_invalid_bearer_token_does_not_pick_a_tenant() {
        let mut headers = HeaderMap::new();
        headers.insert("authorization", "Bearer not-a-jwt".parse().expect("header"));
        assert_eq!(resolve_branch(&headers), Uuid::nil());
    }

    #[test]
    fn the_router_exposes_the_erp_surface() {
        let _router: axum::Router<()> = crate::routes::configure();
    }
}
