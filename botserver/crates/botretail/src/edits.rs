//! Retail branch, promotion and supplier mutation handlers.

use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use diesel::prelude::*;
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::db;
use crate::mutations::resolve_workspace;
use crate::validation;

// ---------------------------------------------------------------------------
// Branches
// ---------------------------------------------------------------------------

/// Request body for creating or updating a retail branch.
#[derive(Debug, Deserialize)]
pub struct BranchPayload {
    #[serde(default)]
    code: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    address: String,
    #[serde(default)]
    manager: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    stock_value: Option<String>,
    #[serde(default)]
    pricing_rules: Option<Value>,
}

fn bad_request(message: impl Into<String>) -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, message.into())
}

/// Creates a new retail branch for the caller's branch/tenant.
pub async fn create_branch(
    headers: HeaderMap,
    Json(req): Json<BranchPayload>,
) -> Result<axum::Json<Value>, (StatusCode, String)> {
    db::ensure_schema_sync()?;
    let workspace = resolve_workspace(&headers)?;
    let values = validation::validate_branch(
        &req.code,
        &req.name,
        &req.address,
        &req.manager,
        &req.status,
        req.stock_value.as_deref(),
    )
    .map_err(bad_request)?;
    let pricing_rules = match req.pricing_rules.as_ref() {
        Some(rules) => validation::validate_pricing_rules(rules).map_err(bad_request)?,
        None => Value::Array(Vec::new()),
    };
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let id = Uuid::new_v4();
    let stock_value = values.stock_value.unwrap_or(rust_decimal::Decimal::ZERO);
    diesel::sql_query(
        "INSERT INTO retail_branches (id, branch_id, code, name, address, manager, stock_value, status, pricing_rules)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(workspace)
    .bind::<diesel::sql_types::Text, _>(&values.code)
    .bind::<diesel::sql_types::Text, _>(&values.name)
    .bind::<diesel::sql_types::Text, _>(&values.address)
    .bind::<diesel::sql_types::Text, _>(&values.manager)
    .bind::<diesel::sql_types::Numeric, _>(stock_value)
    .bind::<diesel::sql_types::Text, _>(&values.status)
    .bind::<diesel::sql_types::Jsonb, _>(&pricing_rules)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(axum::Json(serde_json::json!({
        "id": id,
        "code": values.code,
        "name": values.name,
        "status": values.status,
        "stock_value": stock_value.to_string(),
        "pricing_rules": pricing_rules,
    })))
}

#[derive(diesel::QueryableByName)]
struct ExistingBranch {
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    stock_value: rust_decimal::Decimal,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    pricing_rules: Value,
}

/// Updates an existing retail branch identified by its id.
pub async fn update_branch(
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<BranchPayload>,
) -> Result<axum::Json<Value>, (StatusCode, String)> {
    db::ensure_schema_sync()?;
    let workspace = resolve_workspace(&headers)?;
    let values = validation::validate_branch(
        &req.code,
        &req.name,
        &req.address,
        &req.manager,
        &req.status,
        req.stock_value.as_deref(),
    )
    .map_err(bad_request)?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let existing = diesel::sql_query(
        "SELECT stock_value, pricing_rules
         FROM retail_branches WHERE id = $1 AND branch_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(workspace)
    .get_result::<ExistingBranch>(&mut conn)
    .optional()
    .map_err(db::map_diesel_err)?;
    let Some(existing) = existing else {
        return Err((StatusCode::NOT_FOUND, format!("Branch {id} not found")));
    };
    let pricing_rules = match req.pricing_rules.as_ref() {
        Some(rules) => validation::validate_pricing_rules(rules).map_err(bad_request)?,
        None => existing.pricing_rules,
    };
    let stock_value = values.stock_value.unwrap_or(existing.stock_value);
    diesel::sql_query(
        "UPDATE retail_branches
         SET code=$1, name=$2, address=$3, manager=$4, status=$5, stock_value=$6, pricing_rules=$7
         WHERE id=$8 AND branch_id=$9",
    )
    .bind::<diesel::sql_types::Text, _>(&values.code)
    .bind::<diesel::sql_types::Text, _>(&values.name)
    .bind::<diesel::sql_types::Text, _>(&values.address)
    .bind::<diesel::sql_types::Text, _>(&values.manager)
    .bind::<diesel::sql_types::Text, _>(&values.status)
    .bind::<diesel::sql_types::Numeric, _>(stock_value)
    .bind::<diesel::sql_types::Jsonb, _>(&pricing_rules)
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(workspace)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(axum::Json(serde_json::json!({
        "id": id,
        "code": values.code,
        "name": values.name,
        "address": values.address,
        "manager": values.manager,
        "status": values.status,
        "stock_value": stock_value.to_string(),
        "pricing_rules": pricing_rules,
        "updated": true,
    })))
}

pub(crate) fn parse_store_filter(raw: Option<&str>) -> Result<Option<Uuid>, (StatusCode, String)> {
    let Some(text) = raw.map(str::trim).filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("all")) else {
        return Ok(None);
    };
    Uuid::parse_str(text)
        .map(Some)
        .map_err(|_| bad_request(format!("Invalid branch_id '{text}'")))
}

fn store_owned(
    conn: &mut PgConnection,
    workspace: Uuid,
    store: Uuid,
) -> Result<bool, (StatusCode, String)> {
    #[derive(diesel::QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        n: i64,
    }
    let row: CountRow = diesel::sql_query(
        "SELECT COUNT(*)::bigint AS n FROM retail_branches WHERE id = $1 AND branch_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(store)
    .bind::<diesel::sql_types::Uuid, _>(workspace)
    .get_result(conn)
    .map_err(db::map_diesel_err)?;
    Ok(row.n > 0)
}

pub(crate) fn parse_optional_store(
    conn: &mut PgConnection,
    workspace: Uuid,
    raw: Option<&str>,
) -> Result<Option<Uuid>, (StatusCode, String)> {
    let store = parse_store_filter(raw)?;
    if let Some(store_id) = store {
        if !store_owned(conn, workspace, store_id)? {
            return Err(bad_request("Selected store does not belong to this workspace"));
        }
    }
    Ok(store)
}

// ---------------------------------------------------------------------------
// List handlers
// ---------------------------------------------------------------------------

/// Lists branches for the caller's branch/tenant.
pub async fn list_branches(
    headers: HeaderMap,
) -> Result<axum::Json<serde_json::Value>, (StatusCode, String)> {
    db::ensure_schema_sync()?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let scope = botcore::shared::tenant::branch_from_request(&headers, &mut conn);
    let branch = crate::mutations::verified_workspace(scope)?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] code: String,
        #[diesel(sql_type = diesel::sql_types::Text)] name: String,
        #[diesel(sql_type = diesel::sql_types::Text)] address: String,
        #[diesel(sql_type = diesel::sql_types::Text)] manager: String,
        #[diesel(sql_type = diesel::sql_types::Numeric)] stock_value: rust_decimal::Decimal,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
        #[diesel(sql_type = diesel::sql_types::Jsonb)] pricing_rules: serde_json::Value,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, code, name, address, manager, stock_value, status, pricing_rules
         FROM retail_branches WHERE branch_id = $1 ORDER BY name ASC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    let items: Vec<serde_json::Value> = rows.into_iter().map(|r| serde_json::json!({
        "id": r.id, "code": r.code, "name": r.name, "address": r.address, "manager": r.manager,
        "stock_value": r.stock_value.to_string(), "status": r.status, "pricing_rules": r.pricing_rules,
    })).collect();
    Ok(axum::Json(serde_json::json!({ "items": items })))
}
