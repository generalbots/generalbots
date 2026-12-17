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
use crate::handlers::stage_preview::{is_default_stage, load_stage_catalog, StageCatalog};
use crate::handlers::stage_transition::{apply_stage_transition, StageTransition};
use crate::models::{XrmContact, XrmDeal};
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
    if action == "stage" {
        let candidate = req.stage.as_deref().unwrap_or("").trim();
        if candidate.is_empty() || candidate.len() > 60 {
            return Err((StatusCode::BAD_REQUEST, "stage must be 1..60 chars".to_string()));
        }
    }
    if action == "owner" && req.owner_id.is_none() {
        return Err((StatusCode::BAD_REQUEST, "action 'owner' requires owner_id".to_string()));
    }

    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch_from_jwt(&headers, &mut conn).unwrap_or_else(|| get_bot_context(&state));

    // Apply each distinct id once, even if the request repeats one.
    let mut seen = std::collections::HashSet::new();
    let unique_ids: Vec<Uuid> = req
        .ids
        .iter()
        .copied()
        .filter(|id| seen.insert(*id))
        .collect();

    // Snapshot before-values for the audit trail in one round trip.
    let before_rows: Vec<XrmDeal> = xrm_deals::table
        .filter(xrm_deals::branch_id.eq(branch_id))
        .filter(xrm_deals::id.eq_any(&unique_ids))
        .load(&mut conn)
        .map_err(db_err)?;
    let mut failed: Vec<Uuid> = unique_ids
        .iter()
        .filter(|id| !before_rows.iter().any(|r| &r.id == *id))
        .copied()
        .collect();

    let result = match action {
        "stage" => {
            let stage = crate::value_or_default(req.stage.clone()).trim().to_string();
            let now = chrono::Utc::now();
            let catalog = match load_stage_catalog(&mut conn, branch_id) {
                Ok(catalog) => catalog,
                Err(error) => {
                    log::warn!("XRM stage catalogue failed for bulk stage: {error}");
                    StageCatalog::default()
                }
            };
            let pipeline_for = |row: &XrmDeal| {
                catalog.pipeline_for(row.custom_fields.as_ref(), row.category_slug.as_deref())
            };
            let stage_allowed = |pipeline_id: Option<Uuid>| {
                catalog.has_definition(&stage, pipeline_id) || is_default_stage(&stage)
            };
            if !before_rows.is_empty()
                && !before_rows.iter().any(|row| stage_allowed(pipeline_for(row)))
            {
                return Err((StatusCode::NOT_FOUND, "Stage not found".to_string()));
            }
            let visibility = crate::authz::caller_visibility(&mut conn, &headers);
            let mut updated = 0u64;
            let mut skipped: Vec<Uuid> = Vec::new();
            for row in &before_rows {
                if !visibility.can_modify(row.owner_id) {
                    skipped.push(row.id);
                    continue;
                }
                let pipeline_id = pipeline_for(row);
                if !stage_allowed(pipeline_id) {
                    failed.push(row.id);
                    continue;
                }
                let required = catalog.required_fields_for(&stage, pipeline_id);
                let stored = row.custom_fields.as_ref().and_then(|value| value.as_object());
                let missing = required
                    .iter()
                    .any(|key| stored.map(|map| !map.contains_key(key)).unwrap_or(true));
                if missing {
                    failed.push(row.id);
                    continue;
                }
                let probability = catalog.probability_for(&stage, pipeline_id);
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
                    if let Some(old) = outcome.before.stage.clone() {
                        if old != stage {
                            (state.trigger_deal_stage_change)(
                                &mut conn,
                                row.id,
                                &old,
                                &stage,
                                branch_id,
                            );
                        }
                    }
                    audit::record(
                        &state,
                        audit::AuditRecord {
                            headers: &headers,
                            branch_id,
                            entity: "lead",
                            entity_id: Some(row.id),
                            action: "bulk_stage",
                            before: Some(serde_json::json!({ "stage": outcome.before.stage })),
                            after: Some(serde_json::json!({ "stage": stage.as_str() })),
                            detail: None,
                        },
                    );
                }
            }
            LeadBulkActionResult { updated, deleted: 0, failed, skipped }
        }
        "owner" => {
            let owner = crate::value_or_default(req.owner_id);
            let updated = diesel::update(
                xrm_deals::table
                    .filter(xrm_deals::branch_id.eq(branch_id))
                    .filter(xrm_deals::id.eq_any(&unique_ids)),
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
