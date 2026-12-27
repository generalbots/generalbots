//! Rules, events and blocklist endpoints.

use crate::schema::prepare_branch;
use crate::types::*;
use crate::validation::{
    normalize_condition, validate_blocklist, validate_rule_fields,
};
use axum::{
    extract::{Path, State},
    http::HeaderMap,
    Json,
};
use diesel::prelude::*;
use std::sync::Arc;
use uuid::Uuid;

use super::error::{ApiError, ApiResult};
use super::rows::{BlocklistRow, EventRow, RuleRow};
use super::state::{resolve_caller, FraudState};

pub async fn list_rules(
    State(state): State<Arc<FraudState>>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<FraudRule>>> {
    let mut conn = state.pool.get().map_err(|_| ApiError::service_unavailable())?;
    let caller = resolve_caller(&headers, &mut conn)?;
    prepare_branch(&mut conn, caller.branch)
        .map_err(|err| ApiError::internal("list_rules schema", err))?;
    let rules = diesel::sql_query(
        "SELECT id, branch_id, name, description, rule_type, condition_json, \
         action, severity, is_active, created_at \
         FROM fraud_rules WHERE branch_id = $1 ORDER BY severity DESC, name",
    )
    .bind::<diesel::sql_types::Uuid, _>(caller.branch)
    .load::<RuleRow>(&mut conn)
    .map_err(|err| ApiError::internal("list_rules", err))?
    .into_iter()
    .map(|r| FraudRule {
        id: r.id,
        branch_id: r.branch_id,
        name: r.name,
        description: r.description,
        rule_type: r.rule_type,
        condition_json: r.condition_json,
        action: r.action,
        severity: r.severity,
        is_active: r.is_active,
        created_at: r.created_at,
    })
    .collect();
    Ok(Json(rules))
}

pub async fn create_rule(
    State(state): State<Arc<FraudState>>,
    headers: HeaderMap,
    Json(payload): Json<CreateRuleRequest>,
) -> ApiResult<Json<serde_json::Value>> {
    let name = payload.name.trim().to_string();
    let rule_type = payload.rule_type.trim().to_string();
    let action = payload.action.trim().to_string();
    let severity = payload.severity.trim().to_string();
    validate_rule_fields(&name, &rule_type, &action, &severity)
        .map_err(|code| ApiError::bad_request(code, "invalid rule definition"))?;
    let condition = normalize_condition(&payload.condition)
        .map_err(|code| ApiError::bad_request(code, "invalid rule condition"))?;
    let description = payload
        .description
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);

    let mut conn = state.pool.get().map_err(|_| ApiError::service_unavailable())?;
    let caller = resolve_caller(&headers, &mut conn)?;
    caller.require_write()?;
    prepare_branch(&mut conn, caller.branch)
        .map_err(|err| ApiError::internal("create_rule schema", err))?;
    let id = Uuid::new_v4();

    diesel::sql_query(
        "INSERT INTO fraud_rules (id, bot_id, branch_id, name, description, rule_type, \
         condition_json, action, severity, is_active) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, true)",
    )
    .bind::<diesel::sql_types::Uuid, _>(&id)
    .bind::<diesel::sql_types::Uuid, _>(Uuid::nil())
    .bind::<diesel::sql_types::Uuid, _>(caller.branch)
    .bind::<diesel::sql_types::Text, _>(&name)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(&description)
    .bind::<diesel::sql_types::Text, _>(&rule_type)
    .bind::<diesel::sql_types::Jsonb, _>(&condition)
    .bind::<diesel::sql_types::Text, _>(&action)
    .bind::<diesel::sql_types::Text, _>(&severity)
    .execute(&mut conn)
    .map_err(|err| ApiError::internal("create_rule", err))?;

    Ok(Json(serde_json::json!({
        "success": true,
        "id": id,
        "name": name,
        "condition": condition,
        "action": action,
        "severity": severity,
    })))
}

pub async fn toggle_rule(
    State(state): State<Arc<FraudState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<serde_json::Value>> {
    let mut conn = state.pool.get().map_err(|_| ApiError::service_unavailable())?;
    let caller = resolve_caller(&headers, &mut conn)?;
    caller.require_write()?;
    prepare_branch(&mut conn, caller.branch)
        .map_err(|err| ApiError::internal("toggle_rule schema", err))?;

    let changed = diesel::sql_query(
        "UPDATE fraud_rules SET is_active = NOT is_active, updated_at = NOW() \
         WHERE id = $1 AND branch_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(&id)
    .bind::<diesel::sql_types::Uuid, _>(caller.branch)
    .execute(&mut conn)
    .map_err(|err| ApiError::internal("toggle_rule", err))?;
    if changed == 0 {
        return Err(ApiError::not_found());
    }

    Ok(Json(serde_json::json!({"success": true, "id": id})))
}

pub async fn list_events(
    State(state): State<Arc<FraudState>>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<FraudEvent>>> {
    let mut conn = state.pool.get().map_err(|_| ApiError::service_unavailable())?;
    let caller = resolve_caller(&headers, &mut conn)?;
    prepare_branch(&mut conn, caller.branch)
        .map_err(|err| ApiError::internal("list_events schema", err))?;
    let events = diesel::sql_query(
        "SELECT id, branch_id, event_type, entity_type, entity_id, risk_score, risk_level, \
         triggered_rules, ml_score, action_taken, details, review_decision, review_reason, \
         reviewed_at, review_revision, false_positive, created_at \
         FROM fraud_events WHERE branch_id = $1 ORDER BY created_at DESC LIMIT 100",
    )
    .bind::<diesel::sql_types::Uuid, _>(caller.branch)
    .load::<EventRow>(&mut conn)
    .map_err(|err| ApiError::internal("list_events", err))?
    .into_iter()
    .map(|r| FraudEvent {
        id: r.id,
        branch_id: r.branch_id,
        event_type: r.event_type,
        entity_type: r.entity_type,
        entity_id: r.entity_id,
        risk_score: r.risk_score,
        risk_level: r.risk_level,
        triggered_rules: r.triggered_rules.as_array().cloned().unwrap_or_default(),
        ml_score: r.ml_score,
        action_taken: r.action_taken,
        details: r.details,
        review_decision: r.review_decision,
        review_reason: r.review_reason,
        reviewed_at: r.reviewed_at,
        review_revision: r.review_revision,
        false_positive: r.false_positive,
        created_at: r.created_at,
    })
    .collect();
    Ok(Json(events))
}

pub async fn list_blocklist(
    State(state): State<Arc<FraudState>>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<FraudBlocklistEntry>>> {
    let mut conn = state.pool.get().map_err(|_| ApiError::service_unavailable())?;
    let caller = resolve_caller(&headers, &mut conn)?;
    prepare_branch(&mut conn, caller.branch)
        .map_err(|err| ApiError::internal("list_blocklist schema", err))?;
    let entries = diesel::sql_query(
        "SELECT id, branch_id, block_type, block_value, reason, expires_at, created_at \
         FROM fraud_blocklist WHERE branch_id = $1 ORDER BY created_at DESC",
    )
    .bind::<diesel::sql_types::Uuid, _>(caller.branch)
    .load::<BlocklistRow>(&mut conn)
    .map_err(|err| ApiError::internal("list_blocklist", err))?
    .into_iter()
    .map(|r| FraudBlocklistEntry {
        id: r.id,
        branch_id: r.branch_id,
        block_type: r.block_type,
        block_value: r.block_value,
        reason: r.reason,
        expires_at: r.expires_at,
        created_at: r.created_at,
    })
    .collect();
    Ok(Json(entries))
}

pub async fn add_blocklist(
    State(state): State<Arc<FraudState>>,
    headers: HeaderMap,
    Json(payload): Json<BlocklistRequest>,
) -> ApiResult<Json<serde_json::Value>> {
    let block_type = payload.block_type.trim().to_ascii_lowercase();
    let block_value = payload.block_value.trim().to_string();
    validate_blocklist(&block_type, &block_value, payload.expires_in_hours)
        .map_err(|code| ApiError::bad_request(code, "invalid blocklist entry"))?;
    let reason = payload
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);

    let mut conn = state.pool.get().map_err(|_| ApiError::service_unavailable())?;
    let caller = resolve_caller(&headers, &mut conn)?;
    caller.require_write()?;
    prepare_branch(&mut conn, caller.branch)
        .map_err(|err| ApiError::internal("add_blocklist schema", err))?;

    #[derive(diesel::QueryableByName)]
    struct DuplicateRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        count: i64,
    }
    let duplicate = diesel::sql_query(
        "SELECT COUNT(*) AS count FROM fraud_blocklist \
         WHERE branch_id = $1 AND block_type = $2 AND LOWER(block_value) = LOWER($3) \
         AND (expires_at IS NULL OR expires_at > NOW())",
    )
    .bind::<diesel::sql_types::Uuid, _>(caller.branch)
    .bind::<diesel::sql_types::Text, _>(&block_type)
    .bind::<diesel::sql_types::Text, _>(&block_value)
    .get_result::<DuplicateRow>(&mut conn)
    .map_err(|err| ApiError::internal("add_blocklist duplicate", err))?;
    if duplicate.count > 0 {
        return Err(ApiError::conflict(
            "duplicate_blocklist",
            "this value is already on the blocklist",
        ));
    }

    let id = Uuid::new_v4();
    let expires = payload
        .expires_in_hours
        .map(|hours| chrono::Utc::now() + chrono::Duration::hours(hours));
    diesel::sql_query(
        "INSERT INTO fraud_blocklist (id, bot_id, branch_id, block_type, block_value, reason, expires_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind::<diesel::sql_types::Uuid, _>(&id)
    .bind::<diesel::sql_types::Uuid, _>(Uuid::nil())
    .bind::<diesel::sql_types::Uuid, _>(caller.branch)
    .bind::<diesel::sql_types::Text, _>(&block_type)
    .bind::<diesel::sql_types::Text, _>(&block_value)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(&reason)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(expires)
    .execute(&mut conn)
    .map_err(|err| ApiError::internal("add_blocklist", err))?;

    Ok(Json(serde_json::json!({"success": true, "id": id})))
}

pub async fn remove_blocklist(
    State(state): State<Arc<FraudState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<serde_json::Value>> {
    let mut conn = state.pool.get().map_err(|_| ApiError::service_unavailable())?;
    let caller = resolve_caller(&headers, &mut conn)?;
    caller.require_write()?;
    prepare_branch(&mut conn, caller.branch)
        .map_err(|err| ApiError::internal("remove_blocklist schema", err))?;

    let deleted = diesel::sql_query(
        "DELETE FROM fraud_blocklist WHERE id = $1 AND branch_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(&id)
    .bind::<diesel::sql_types::Uuid, _>(caller.branch)
    .execute(&mut conn)
    .map_err(|err| ApiError::internal("remove_blocklist", err))?;
    if deleted == 0 {
        return Err(ApiError::not_found());
    }

    Ok(Json(serde_json::json!({"success": true, "id": id})))
}
