//! Retail inventory operations: price lists, stock movements and reorders.
//!
//! Every write is scoped to the verified workspace and, when supplied, to a
//! store branch owned by that workspace. Movements update the branch stock
//! reading in one transaction so the movement log and stock table agree.

use axum::extract::{Json, Path, Query};
use axum::http::{HeaderMap, StatusCode};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::db;
use crate::edits::parse_optional_store;
use crate::mutations::resolve_workspace;
use crate::validation;

fn bad_request(message: impl Into<String>) -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, message.into())
}

fn clean_sku(raw: &str) -> Result<String, (StatusCode, String)> {
    validation::clean_required(raw, "SKU", 80).map_err(bad_request)
}

#[derive(Debug, Deserialize)]
pub(crate) struct ScopeQuery {
    #[serde(default)]
    branch_id: Option<String>,
    #[serde(default)]
    sku: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    kind: Option<String>,
}

// ---------------------------------------------------------------------------
// Stock movements
// ---------------------------------------------------------------------------

/// Request body for recording a stock movement.
#[derive(Debug, Deserialize)]
pub struct MovementPayload {
    #[serde(default)]
    branch_id: Option<String>,
    #[serde(default)]
    sku: String,
    #[serde(default)]
    product: Option<String>,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    delta: i64,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    reference: Option<String>,
}

/// Lists stock movements for the caller's workspace.
pub async fn list_movements(
    headers: HeaderMap,
    Query(query): Query<ScopeQuery>,
) -> Result<axum::Json<Value>, (StatusCode, String)> {
    db::ensure_schema_sync()?;
    let workspace = resolve_workspace(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let store = match query.branch_id.as_deref() {
        Some(raw) if !raw.trim().is_empty() && !raw.eq_ignore_ascii_case("all") => {
            Some(parse_optional_store(&mut conn, workspace, Some(raw))?.unwrap_or(workspace))
        }
        _ => None,
    };
    let sku = query.sku.as_deref().map(str::trim).filter(|value| !value.is_empty());
    let kind = query.kind.as_deref().map(str::trim).filter(|value| !value.is_empty());
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)] store_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] branch_name: String,
        #[diesel(sql_type = diesel::sql_types::Text)] sku: String,
        #[diesel(sql_type = diesel::sql_types::Text)] product: String,
        #[diesel(sql_type = diesel::sql_types::Text)] kind: String,
        #[diesel(sql_type = diesel::sql_types::BigInt)] delta: i64,
        #[diesel(sql_type = diesel::sql_types::Text)] reason: String,
        #[diesel(sql_type = diesel::sql_types::Text)] reference: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] created_at: DateTime<Utc>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT m.id, m.store_id, coalesce(b.name, '') AS branch_name, m.sku, m.product,
                m.kind, m.delta, m.reason, m.reference, m.created_at
         FROM retail_stock_movements m
         LEFT JOIN retail_branches b ON b.id = m.store_id AND b.branch_id = m.branch_id
         WHERE m.branch_id = $1
           AND ($2::uuid IS NULL OR m.store_id = $2)
           AND ($3::text IS NULL OR m.sku = $3)
           AND ($4::text IS NULL OR lower(m.kind) = lower($4))
         ORDER BY m.created_at DESC, m.id ASC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(workspace)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(store)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(sku)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(kind)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    let items: Vec<Value> = rows.into_iter().map(|r| serde_json::json!({
        "id": r.id, "store_id": r.store_id, "branch_id": r.store_id,
        "branch_name": r.branch_name, "sku": r.sku, "product": r.product,
        "kind": r.kind, "delta": r.delta, "reason": r.reason,
        "reference": r.reference, "created_at": r.created_at.to_rfc3339(),
    })).collect();
    Ok(axum::Json(serde_json::json!({ "items": items })))
}

#[derive(diesel::QueryableByName)]
struct StockSnapshot {
    #[diesel(sql_type = diesel::sql_types::Text)]
    product: String,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    on_hand: i64,
}

/// Records a stock movement and updates the store stock reading atomically.
pub async fn create_movement(
    headers: HeaderMap,
    Json(req): Json<MovementPayload>,
) -> Result<axum::Json<Value>, (StatusCode, String)> {
    db::ensure_schema_sync()?;
    let workspace = resolve_workspace(&headers)?;
    let sku = clean_sku(&req.sku)?;
    let values = validation::validate_movement(
        &req.kind,
        req.delta,
        req.reason.as_deref().unwrap_or(""),
        req.reference.as_deref().unwrap_or(""),
    )
    .map_err(bad_request)?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let store = parse_optional_store(&mut conn, workspace, req.branch_id.as_deref())?
        .unwrap_or(workspace);
    let existing = diesel::sql_query(
        "SELECT product, on_hand FROM retail_product_stock
         WHERE branch_id = $1 AND store_id = $2 AND sku = $3",
    )
    .bind::<diesel::sql_types::Uuid, _>(workspace)
    .bind::<diesel::sql_types::Uuid, _>(store)
    .bind::<diesel::sql_types::Text, _>(&sku)
    .get_result::<StockSnapshot>(&mut conn)
    .optional()
    .map_err(db::map_diesel_err)?;
    let requested_product = req
        .product
        .as_deref()
        .map(|value| validation::clean_trimmed(value, 160))
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| sku.clone());
    let is_existing = existing.is_some();
    let (product, next_on_hand) = match existing {
        Some(snapshot) => {
            let next = validation::apply_delta(snapshot.on_hand, values.delta).map_err(bad_request)?;
            (snapshot.product, next)
        }
        None => {
            if values.kind != "Inbound" {
                return Err((
                    StatusCode::NOT_FOUND,
                    format!("Stock item {sku} was not found for this branch"),
                ));
            }
            let next = validation::apply_delta(0, values.delta).map_err(bad_request)?;
            (requested_product, next)
        }
    };
    let movement_id = Uuid::new_v4();
    conn.transaction::<(), diesel::result::Error, _>(|conn| {
        if !is_existing {
            diesel::sql_query(
                "INSERT INTO retail_product_stock
                    (id, branch_id, store_id, sku, product, category, price, on_hand, reserved, min_stock, active)
                 VALUES ($1, $2, $3, $4, $5, 'general', 0, $6, 0, 0, true)",
            )
            .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
            .bind::<diesel::sql_types::Uuid, _>(workspace)
            .bind::<diesel::sql_types::Uuid, _>(store)
            .bind::<diesel::sql_types::Text, _>(&sku)
            .bind::<diesel::sql_types::Text, _>(&product)
            .bind::<diesel::sql_types::BigInt, _>(next_on_hand)
            .execute(conn)?;
        } else {
            diesel::sql_query(
                "UPDATE retail_product_stock SET on_hand = $1, updated_at = NOW()
                 WHERE branch_id = $2 AND store_id = $3 AND sku = $4",
            )
            .bind::<diesel::sql_types::BigInt, _>(next_on_hand)
            .bind::<diesel::sql_types::Uuid, _>(workspace)
            .bind::<diesel::sql_types::Uuid, _>(store)
            .bind::<diesel::sql_types::Text, _>(&sku)
            .execute(conn)?;
        }
        diesel::sql_query(
            "INSERT INTO retail_stock_movements
                (id, branch_id, store_id, sku, product, kind, delta, reason, reference, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, NOW())",
        )
        .bind::<diesel::sql_types::Uuid, _>(movement_id)
        .bind::<diesel::sql_types::Uuid, _>(workspace)
        .bind::<diesel::sql_types::Uuid, _>(store)
        .bind::<diesel::sql_types::Text, _>(&sku)
        .bind::<diesel::sql_types::Text, _>(&product)
        .bind::<diesel::sql_types::Text, _>(&values.kind)
        .bind::<diesel::sql_types::BigInt, _>(values.delta)
        .bind::<diesel::sql_types::Text, _>(&values.reason)
        .bind::<diesel::sql_types::Text, _>(&values.reference)
        .execute(conn)?;
        Ok(())
    })
    .map_err(db::map_diesel_err)?;
    Ok(axum::Json(serde_json::json!({
        "id": movement_id, "store_id": store, "branch_id": store, "sku": sku,
        "product": product, "kind": values.kind, "delta": values.delta,
        "on_hand": next_on_hand, "reason": values.reason, "reference": values.reference,
    })))
}

// ---------------------------------------------------------------------------
// Reorders
// ---------------------------------------------------------------------------

/// Request body for creating a reorder.
#[derive(Debug, Deserialize)]
pub struct ReorderPayload {
    #[serde(default)]
    branch_id: Option<String>,
    #[serde(default)]
    supplier_id: Option<String>,
    #[serde(default)]
    sku: String,
    #[serde(default)]
    product: Option<String>,
    #[serde(default)]
    quantity: i64,
    #[serde(default)]
    status: String,
}

/// Request body for updating a reorder status.
#[derive(Debug, Deserialize)]
pub struct ReorderStatusPayload {
    #[serde(default)]
    status: String,
}

/// Lists reorders for the caller's workspace.
pub async fn list_reorders(
    headers: HeaderMap,
    Query(query): Query<ScopeQuery>,
) -> Result<axum::Json<Value>, (StatusCode, String)> {
    db::ensure_schema_sync()?;
    let workspace = resolve_workspace(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let store = match query.branch_id.as_deref() {
        Some(raw) if !raw.trim().is_empty() && !raw.eq_ignore_ascii_case("all") => {
            Some(parse_optional_store(&mut conn, workspace, Some(raw))?.unwrap_or(workspace))
        }
        _ => None,
    };
    let sku = query.sku.as_deref().map(str::trim).filter(|value| !value.is_empty());
    let status = query.status.as_deref().map(str::trim).filter(|value| !value.is_empty()).map(str::to_ascii_lowercase);
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)] store_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] branch_name: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)] supplier_id: Option<Uuid>,
        #[diesel(sql_type = diesel::sql_types::Text)] supplier_name: String,
        #[diesel(sql_type = diesel::sql_types::Text)] sku: String,
        #[diesel(sql_type = diesel::sql_types::Text)] product: String,
        #[diesel(sql_type = diesel::sql_types::BigInt)] quantity: i64,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] created_at: DateTime<Utc>,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] updated_at: DateTime<Utc>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT r.id, r.store_id, coalesce(b.name, '') AS branch_name, r.supplier_id,
                coalesce(s.name, '') AS supplier_name, r.sku, r.product, r.quantity,
                r.status, r.created_at, r.updated_at
         FROM retail_reorders r
         LEFT JOIN retail_branches b ON b.id = r.store_id AND b.branch_id = r.branch_id
         LEFT JOIN retail_suppliers s ON s.id = r.supplier_id AND s.branch_id = r.branch_id
         WHERE r.branch_id = $1
           AND ($2::uuid IS NULL OR r.store_id = $2)
           AND ($3::text IS NULL OR r.sku = $3)
           AND ($4::text IS NULL OR lower(r.status) = lower($4))
         ORDER BY r.created_at DESC, r.id ASC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(workspace)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(store)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(sku)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(status.as_deref())
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    let items: Vec<Value> = rows.into_iter().map(|r| serde_json::json!({
        "id": r.id, "store_id": r.store_id, "branch_id": r.store_id,
        "branch_name": r.branch_name, "supplier_id": r.supplier_id,
        "supplier_name": r.supplier_name, "sku": r.sku, "product": r.product,
        "quantity": r.quantity, "status": r.status,
        "created_at": r.created_at.to_rfc3339(), "updated_at": r.updated_at.to_rfc3339(),
    })).collect();
    Ok(axum::Json(serde_json::json!({ "items": items })))
}

fn parse_supplier(
    conn: &mut PgConnection,
    workspace: Uuid,
    raw: Option<&str>,
) -> Result<Option<Uuid>, (StatusCode, String)> {
    let Some(text) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let supplier = Uuid::parse_str(text).map_err(|_| bad_request("Invalid supplier id"))?;
    #[derive(diesel::QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        n: i64,
    }
    let row: CountRow = diesel::sql_query(
        "SELECT COUNT(*)::bigint AS n FROM retail_suppliers WHERE id = $1 AND branch_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(supplier)
    .bind::<diesel::sql_types::Uuid, _>(workspace)
    .get_result(conn)
    .map_err(db::map_diesel_err)?;
    if row.n == 0 {
        return Err(bad_request("Supplier was not found for this workspace"));
    }
    Ok(Some(supplier))
}

/// Creates a reorder planning record for the caller's workspace.
pub async fn create_reorder(
    headers: HeaderMap,
    Json(req): Json<ReorderPayload>,
) -> Result<axum::Json<Value>, (StatusCode, String)> {
    db::ensure_schema_sync()?;
    let workspace = resolve_workspace(&headers)?;
    let sku = clean_sku(&req.sku)?;
    let quantity = validation::validate_quantity(req.quantity, "Quantity").map_err(bad_request)?;
    let status = validation::validate_reorder_status(&req.status, "planned").map_err(bad_request)?;
    let product = req
        .product
        .as_deref()
        .map(|value| validation::clean_trimmed(value, 160))
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| sku.clone());
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let store = parse_optional_store(&mut conn, workspace, req.branch_id.as_deref())?
        .unwrap_or(workspace);
    let supplier = parse_supplier(&mut conn, workspace, req.supplier_id.as_deref())?;
    let id = Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO retail_reorders
            (id, branch_id, store_id, supplier_id, sku, product, quantity, status, created_at, updated_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, NOW(), NOW())",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(workspace)
    .bind::<diesel::sql_types::Uuid, _>(store)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(supplier)
    .bind::<diesel::sql_types::Text, _>(&sku)
    .bind::<diesel::sql_types::Text, _>(&product)
    .bind::<diesel::sql_types::BigInt, _>(quantity)
    .bind::<diesel::sql_types::Text, _>(&status)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(axum::Json(serde_json::json!({
        "id": id, "store_id": store, "branch_id": store, "supplier_id": supplier,
        "sku": sku, "product": product, "quantity": quantity, "status": status,
    })))
}

/// Updates the status of an existing reorder.
pub async fn update_reorder(
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<ReorderStatusPayload>,
) -> Result<axum::Json<Value>, (StatusCode, String)> {
    db::ensure_schema_sync()?;
    let workspace = resolve_workspace(&headers)?;
    if req.status.trim().is_empty() {
        return Err(bad_request("Status is required"));
    }
    let status = validation::validate_reorder_status(&req.status, "planned").map_err(bad_request)?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let updated = diesel::sql_query(
        "UPDATE retail_reorders SET status = $1, updated_at = NOW()
         WHERE id = $2 AND branch_id = $3",
    )
    .bind::<diesel::sql_types::Text, _>(&status)
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(workspace)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    if updated == 0 {
        return Err((StatusCode::NOT_FOUND, format!("Reorder {id} not found")));
    }
    Ok(axum::Json(serde_json::json!({ "id": id, "status": status, "updated": true })))
}
