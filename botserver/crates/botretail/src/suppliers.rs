//! Retail supplier mutation and list handlers.

use axum::extract::Json;
use axum::http::{HeaderMap, StatusCode};
use diesel::prelude::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::db;
use crate::mutations::resolve_workspace;
use crate::validation;

/// Request body for creating a retail supplier.
#[derive(Debug, Deserialize)]
pub struct SupplierPayload {
    #[serde(default)]
    cnpj: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    contact: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    lead_time_days: Option<i32>,
    #[serde(default)]
    rating: Option<f64>,
}

/// Creates a new retail supplier for the caller's branch/tenant.
pub async fn create_supplier(
    headers: HeaderMap,
    Json(req): Json<SupplierPayload>,
) -> Result<axum::Json<serde_json::Value>, (StatusCode, String)> {
    db::ensure_schema_sync()?;
    let workspace = resolve_workspace(&headers)?;
    let values = validation::validate_supplier(validation::SupplierValues {
        cnpj: req.cnpj,
        name: req.name,
        contact: req.contact,
        email: req.email,
        lead_time_days: req.lead_time_days.unwrap_or(0),
        rating: req.rating.unwrap_or(0.0),
    })
    .map_err(|message| (StatusCode::BAD_REQUEST, message))?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let id = Uuid::new_v4();
    let rating = format!("{:.2}", values.rating)
        .parse::<rust_decimal::Decimal>()
        .unwrap_or_else(|_| rust_decimal::Decimal::ZERO);
    diesel::sql_query(
        "INSERT INTO retail_suppliers (id, branch_id, cnpj, name, contact, email, lead_time_days, rating, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, NOW())",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(workspace)
    .bind::<diesel::sql_types::Text, _>(&values.cnpj)
    .bind::<diesel::sql_types::Text, _>(&values.name)
    .bind::<diesel::sql_types::Text, _>(&values.contact)
    .bind::<diesel::sql_types::Text, _>(&values.email)
    .bind::<diesel::sql_types::Integer, _>(values.lead_time_days)
    .bind::<diesel::sql_types::Numeric, _>(rating)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(axum::Json(serde_json::json!({ "id": id, "name": values.name })))
}

/// Lists suppliers for the caller's branch/tenant.
pub async fn list_suppliers(
    headers: HeaderMap,
) -> Result<axum::Json<serde_json::Value>, (StatusCode, String)> {
    db::ensure_schema_sync()?;
    let branch = resolve_workspace(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] cnpj: String,
        #[diesel(sql_type = diesel::sql_types::Text)] name: String,
        #[diesel(sql_type = diesel::sql_types::Text)] contact: String,
        #[diesel(sql_type = diesel::sql_types::Text)] email: String,
        #[diesel(sql_type = diesel::sql_types::Integer)] lead_time_days: i32,
        #[diesel(sql_type = diesel::sql_types::Numeric)] rating: rust_decimal::Decimal,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, cnpj, name, contact, email, lead_time_days, rating
         FROM retail_suppliers WHERE branch_id = $1 ORDER BY name ASC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    let items: Vec<serde_json::Value> = rows.into_iter().map(|r| serde_json::json!({
        "id": r.id, "cnpj": r.cnpj, "name": r.name, "contact": r.contact, "email": r.email,
        "lead_time_days": r.lead_time_days, "rating": r.rating.to_string(),
    })).collect();
    Ok(axum::Json(serde_json::json!({ "items": items })))
}
