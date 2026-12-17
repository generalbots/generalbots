//! #1441 P2 — bulk actions, CSV import/export and the audit-trail reader.
//!
//! All handlers resolve the caller's branch from the JWT/session token and
//! never touch rows outside it; every mutating path writes an audit row via
//! `crate::audit::record`.

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    Json,
};
use diesel::prelude::*;
use std::sync::Arc;
use uuid::Uuid;

use crate::audit;
use crate::handlers::stage_transition::{apply_stage_transition, StageTransition};
use crate::models::{stage_probability, XrmContact, XrmDeal};
use crate::requests::{LeadBulkActionRequest, LeadBulkActionResult};
use crate::schema::{xrm_contacts, xrm_deals};
use crate::scope::branch_from_jwt;
use crate::CrateState;

fn get_bot_context(state: &CrateState) -> Uuid {
    state.get_bot_context()
}

fn db_err<E: std::fmt::Display>(e: E) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
}

// ────────────────────────────────────────────────────────────────────────────
// Bulk actions
// ────────────────────────────────────────────────────────────────────────────

/// `POST /api/xrm/leads/bulk` — stage/owner/delete over a set of lead ids.
/// Ids that match no row inside the branch are reported in `failed`.
pub async fn bulk_leads(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(req): Json<LeadBulkActionRequest>,
) -> Result<Json<LeadBulkActionResult>, (StatusCode, String)> {
    if req.ids.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "ids must not be empty".to_string()));
    }
    if req.ids.len() > 500 {
        return Err((StatusCode::BAD_REQUEST, "at most 500 ids per request".to_string()));
    }
    let action = req.action.as_str();
    if !matches!(action, "stage" | "owner" | "delete") {
        return Err((StatusCode::BAD_REQUEST, format!("unsupported action '{action}'")));
    }
    if action == "stage" && req.stage.is_none() {
        return Err((StatusCode::BAD_REQUEST, "action 'stage' requires a stage".to_string()));
    }
    if action == "owner" && req.owner_id.is_none() {
        return Err((StatusCode::BAD_REQUEST, "action 'owner' requires owner_id".to_string()));
    }

    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch_from_jwt(&headers, &mut conn).unwrap_or_else(|| get_bot_context(&state));

    // Snapshot before-values for the audit trail in one round trip.
    let before_rows: Vec<XrmDeal> = xrm_deals::table
        .filter(xrm_deals::branch_id.eq(branch_id))
        .filter(xrm_deals::id.eq_any(&req.ids))
        .load(&mut conn)
        .map_err(db_err)?;
    let failed: Vec<Uuid> = req
        .ids
        .iter()
        .filter(|id| !before_rows.iter().any(|r| &r.id == *id))
        .copied()
        .collect();

    let result = match action {
        "stage" => {
            let stage = crate::value_or_default(req.stage.clone());
            let now = chrono::Utc::now();
            let probability = stage_probability(&stage);
            let mut updated = 0u64;
            for row in &before_rows {
                let outcome = apply_stage_transition(
                    &mut conn,
                    StageTransition {
                        branch_id,
                        deal_id: row.id,
                        stage: &stage,
                        probability,
                        close_date: None,
                        lost_reason: None,
                        now,
                    },
                )
                .map_err(db_err)?;
                if outcome.changed {
                    updated += 1;
                    audit::record(
                        &state,
                        audit::AuditRecord {
                            headers: &headers,
                            branch_id,
                            entity: "lead",
                            entity_id: Some(row.id),
                            action: "bulk_stage",
                            before: Some(serde_json::json!({ "stage": outcome.before.stage })),
                            after: Some(serde_json::json!({ "stage": stage })),
                            detail: None,
                        },
                    );
                }
            }
            LeadBulkActionResult { updated, deleted: 0, failed, skipped: Vec::new() }
        }
        "owner" => {
            let owner = crate::value_or_default(req.owner_id);
            let updated = diesel::update(
                xrm_deals::table
                    .filter(xrm_deals::branch_id.eq(branch_id))
                    .filter(xrm_deals::id.eq_any(&req.ids)),
            )
            .set((
                xrm_deals::owner_id.eq(Some(owner)),
                xrm_deals::updated_at.eq(chrono::Utc::now()),
            ))
            .execute(&mut conn)
            .map_err(db_err)? as u64;
            for row in &before_rows {
                audit::record(
                    &state,
                    audit::AuditRecord {
                        headers: &headers,
                        branch_id,
                        entity: "lead",
                        entity_id: Some(row.id),
                        action: "bulk_owner",
                        before: Some(serde_json::json!({ "owner_id": row.owner_id })),
                        after: Some(serde_json::json!({ "owner_id": owner })),
                        detail: None,
                    },
                );
            }
            LeadBulkActionResult { updated, deleted: 0, failed, skipped: Vec::new() }
        }
        _ => {
            // #1441 C5 — bulk delete honours the same owner/admin rule. A
            // denied row is reported as skipped (#3604) instead of failing the
            // whole request: eligible rows still delete, and the UI can show
            // succeeded/skipped/failed totals without retrying denied rows.
            let mut eligible: Vec<Uuid> = Vec::new();
            let mut skipped: Vec<Uuid> = Vec::new();
            for row in &before_rows {
                match crate::authz::ensure_can_modify(&mut conn, &headers, row.owner_id) {
                    Ok(()) => eligible.push(row.id),
                    Err(_) => skipped.push(row.id),
                }
            }
            let deleted = if eligible.is_empty() {
                0
            } else {
                diesel::delete(
                    xrm_deals::table
                        .filter(xrm_deals::branch_id.eq(branch_id))
                        .filter(xrm_deals::id.eq_any(&eligible)),
                )
                .execute(&mut conn)
                .map_err(db_err)? as u64
            };
            for row in before_rows.iter().filter(|row| eligible.contains(&row.id)) {
                audit::record(
                    &state,
                    audit::AuditRecord {
                        headers: &headers,
                        branch_id,
                        entity: "lead",
                        entity_id: Some(row.id),
                        action: "bulk_delete",
                        before: Some(serde_json::to_value(row).unwrap_or(serde_json::Value::Null)),
                        after: None,
                        detail: None,
                    },
                );
            }
            LeadBulkActionResult { updated: 0, deleted, failed, skipped }
        }
    };

    Ok(Json(result))
}

/// `POST /api/xrm/contacts/bulk` — owner/delete over a set of contact ids.
pub async fn bulk_contacts(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(req): Json<LeadBulkActionRequest>,
) -> Result<Json<LeadBulkActionResult>, (StatusCode, String)> {
    if req.ids.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "ids must not be empty".to_string()));
    }
    if req.ids.len() > 500 {
        return Err((StatusCode::BAD_REQUEST, "at most 500 ids per request".to_string()));
    }
    if !matches!(req.action.as_str(), "owner" | "delete") {
        return Err((
            StatusCode::BAD_REQUEST,
            format!("unsupported action '{}' for contacts", req.action),
        ));
    }

    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch_from_jwt(&headers, &mut conn).unwrap_or_else(|| get_bot_context(&state));

    let before_rows: Vec<XrmContact> = xrm_contacts::table
        .filter(xrm_contacts::branch_id.eq(branch_id))
        .filter(xrm_contacts::id.eq_any(&req.ids))
        .load(&mut conn)
        .map_err(db_err)?;
    let failed: Vec<Uuid> = req
        .ids
        .iter()
        .filter(|id| !before_rows.iter().any(|r| &r.id == *id))
        .copied()
        .collect();

    let result = match req.action.as_str() {
        "owner" => {
            let owner = crate::value_or_default(req.owner_id);
            let updated = diesel::update(
                xrm_contacts::table
                    .filter(xrm_contacts::branch_id.eq(branch_id))
                    .filter(xrm_contacts::id.eq_any(&req.ids)),
            )
            .set((
                xrm_contacts::owner_id.eq(Some(owner)),
                xrm_contacts::updated_at.eq(chrono::Utc::now()),
            ))
            .execute(&mut conn)
            .map_err(db_err)? as u64;
            for row in &before_rows {
                audit::record(
                    &state,
                    audit::AuditRecord {
                        headers: &headers,
                        branch_id,
                        entity: "contact",
                        entity_id: Some(row.id),
                        action: "bulk_owner",
                        before: Some(serde_json::json!({ "owner_id": row.owner_id })),
                        after: Some(serde_json::json!({ "owner_id": owner })),
                        detail: None,
                    },
                );
            }
            LeadBulkActionResult { updated, deleted: 0, failed, skipped: Vec::new() }
        }
        _ => {
            // #1441 C5 — bulk delete honours the same owner/admin rule; denied
            // rows are skipped and reported (#3604) instead of aborting the
            // eligible part of the selection.
            let mut eligible: Vec<Uuid> = Vec::new();
            let mut skipped: Vec<Uuid> = Vec::new();
            for row in &before_rows {
                match crate::authz::ensure_can_modify(&mut conn, &headers, row.owner_id) {
                    Ok(()) => eligible.push(row.id),
                    Err(_) => skipped.push(row.id),
                }
            }
            let deleted = if eligible.is_empty() {
                0
            } else {
                diesel::delete(
                    xrm_contacts::table
                        .filter(xrm_contacts::branch_id.eq(branch_id))
                        .filter(xrm_contacts::id.eq_any(&eligible)),
                )
                .execute(&mut conn)
                .map_err(db_err)? as u64
            };
            for row in before_rows.iter().filter(|row| eligible.contains(&row.id)) {
                audit::record(
                    &state,
                    audit::AuditRecord {
                        headers: &headers,
                        branch_id,
                        entity: "contact",
                        entity_id: Some(row.id),
                        action: "bulk_delete",
                        before: Some(serde_json::to_value(row).unwrap_or(serde_json::Value::Null)),
                        after: None,
                        detail: None,
                    },
                );
            }
            LeadBulkActionResult { updated: 0, deleted, failed, skipped }
        }
    };

    Ok(Json(result))
}
