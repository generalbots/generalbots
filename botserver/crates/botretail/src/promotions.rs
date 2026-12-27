//! Retail promotion mutation and list handlers.

use axum::extract::{Json, Path, Query};
use axum::http::{HeaderMap, StatusCode};
use diesel::prelude::*;
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::db;
use crate::edits::parse_optional_store;
use crate::mutations::{resolve_workspace, RetailReadQuery};
use crate::validation;

fn bad_request(message: impl Into<String>) -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, message.into())
}

/// Request body for creating or updating a retail promotion.
#[derive(Debug, Deserialize)]
pub struct PromotionPayload {
    #[serde(default)]
    name: String,
    #[serde(default)]
    r#type: String,
    #[serde(default)]
    discount: String,
    #[serde(default)]
    valid_from: Option<chrono::NaiveDate>,
    #[serde(default)]
    valid_to: Option<chrono::NaiveDate>,
    #[serde(default)]
    status: String,
    #[serde(default)]
    store_id: Option<String>,
}

fn validated(req: PromotionPayload) -> Result<validation::PromotionValues, (StatusCode, String)> {
    validation::validate_promotion(validation::PromotionValues {
        name: req.name,
        kind: req.r#type,
        discount: req.discount,
        status: req.status,
        valid_from: req.valid_from,
        valid_to: req.valid_to,
    })
    .map_err(bad_request)
}

/// Creates a new retail promotion for the caller's branch/tenant.
pub async fn create_promotion(
    headers: HeaderMap,
    Json(req): Json<PromotionPayload>,
) -> Result<axum::Json<Value>, (StatusCode, String)> {
    db::ensure_schema_sync()?;
    let workspace = resolve_workspace(&headers)?;
    let raw_store = req.store_id.clone();
    let values = validated(req)?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let store = parse_optional_store(&mut conn, workspace, raw_store.as_deref())?;
    let id = Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO retail_promotions (id, branch_id, store_id, name, type, discount, valid_from, valid_to, status, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, NOW())",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(workspace)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(store)
    .bind::<diesel::sql_types::Text, _>(&values.name)
    .bind::<diesel::sql_types::Text, _>(&values.kind)
    .bind::<diesel::sql_types::Text, _>(&values.discount)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Date>, _>(values.valid_from)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Date>, _>(values.valid_to)
    .bind::<diesel::sql_types::Text, _>(&values.status)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(axum::Json(serde_json::json!({
        "id": id,
        "name": values.name,
        "type": values.kind,
        "discount": values.discount,
        "valid_from": values.valid_from,
        "valid_to": values.valid_to,
        "status": values.status,
        "store_id": store,
    })))
}

/// Updates an existing retail promotion identified by its id.
pub async fn update_promotion(
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<PromotionPayload>,
) -> Result<axum::Json<Value>, (StatusCode, String)> {
    db::ensure_schema_sync()?;
    let workspace = resolve_workspace(&headers)?;
    let raw_store = req.store_id.clone();
    let values = validated(req)?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let store = parse_optional_store(&mut conn, workspace, raw_store.as_deref())?;
    let updated = diesel::sql_query(
        "UPDATE retail_promotions
         SET store_id=$1, name=$2, type=$3, discount=$4, valid_from=$5, valid_to=$6, status=$7
         WHERE id=$8 AND branch_id=$9",
    )
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(store)
    .bind::<diesel::sql_types::Text, _>(&values.name)
    .bind::<diesel::sql_types::Text, _>(&values.kind)
    .bind::<diesel::sql_types::Text, _>(&values.discount)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Date>, _>(values.valid_from)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Date>, _>(values.valid_to)
    .bind::<diesel::sql_types::Text, _>(&values.status)
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(workspace)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    if updated == 0 {
        return Err((StatusCode::NOT_FOUND, format!("Promotion {id} not found")));
    }
    Ok(axum::Json(serde_json::json!({
        "id": id,
        "name": values.name,
        "type": values.kind,
        "discount": values.discount,
        "valid_from": values.valid_from,
        "valid_to": values.valid_to,
        "status": values.status,
        "store_id": store,
        "updated": true,
    })))
}

/// Lists promotions for the caller's branch/tenant, optionally narrowed to a
/// store branch (workspace-wide promotions remain visible everywhere).
pub async fn list_promotions(
    headers: HeaderMap,
    Query(query): Query<RetailReadQuery>,
) -> Result<axum::Json<serde_json::Value>, (StatusCode, String)> {
    db::ensure_schema_sync()?;
    let branch = resolve_workspace(&headers)?;
    let store = crate::edits::parse_store_filter(query.branch_id.as_deref())?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] name: String,
        #[diesel(sql_type = diesel::sql_types::Text)] r#type: String,
        #[diesel(sql_type = diesel::sql_types::Text)] discount: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Date>)] valid_from: Option<chrono::NaiveDate>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Date>)] valid_to: Option<chrono::NaiveDate>,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)] store_id: Option<Uuid>,
    }
    let rows: Vec<Row> = match store {
        Some(store_id) => diesel::sql_query(
            "SELECT id, name, type, discount, valid_from, valid_to, status, store_id
             FROM retail_promotions
             WHERE branch_id = $1 AND (store_id IS NULL OR store_id = $2)
             ORDER BY created_at DESC LIMIT 500",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Uuid, _>(store_id)
        .load(&mut conn),
        None => diesel::sql_query(
            "SELECT id, name, type, discount, valid_from, valid_to, status, store_id
             FROM retail_promotions WHERE branch_id = $1 ORDER BY created_at DESC LIMIT 500",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .load(&mut conn),
    }
    .map_err(db::map_diesel_err)?;
    let items: Vec<serde_json::Value> = rows.into_iter().map(|r| serde_json::json!({
        "id": r.id, "name": r.name, "type": r.r#type, "discount": r.discount,
        "valid_from": r.valid_from, "valid_to": r.valid_to, "status": r.status,
        "store_id": r.store_id,
    })).collect();
    Ok(axum::Json(serde_json::json!({ "items": items })))
}
