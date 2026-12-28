//! #1441 — lead lifecycle mutations (update + delete + convert), split out of
//! `deals.rs` to keep every file under the 450-line budget (#1443 policy).
//! The state-changing paths write audit rows; readers stay in `deals.rs`.

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::Utc;
use diesel::prelude::*;
use std::sync::Arc;
use uuid::Uuid;

use crate::audit;
use crate::custom_fields::merge_custom_fields;
use crate::handlers::stage_transition::{
    apply_stage_transition, StageTransition, STAGE_CONVERTED, STAGE_LOST,
};
use crate::models::*;
use crate::requests::*;
use crate::schema::xrm_deals;
use crate::CrateState;

fn get_bot_context(state: &CrateState) -> Uuid {
    state.get_bot_context()
}

/// `DELETE /api/xrm/leads/:id` — removes the lead after snapshotting it into
/// the audit trail (branch-scoped; foreign-branch ids match nothing).
pub async fn delete_lead(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, (StatusCode, String)> {
    let mut conn = state
        .db_pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state));

    // Snapshot before the delete so the audit row carries the full record.
    let before: Option<XrmDeal> = xrm_deals::table
        .filter(xrm_deals::id.eq(id))
        .filter(xrm_deals::branch_id.eq(branch_id))
        .first(&mut conn)
        .ok();

    // #1441 A3 — a converted lead still backs a live opportunity: deleting it
    // would orphan the pipeline row, so the delete is refused with the count
    // instead of failing later on the foreign key.
    let converted: i64 = xrm_deals::table
        .filter(xrm_deals::branch_id.eq(branch_id))
        .filter(xrm_deals::lead_id.eq(id))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);
    if converted > 0 {
        return Err((
            StatusCode::CONFLICT,
            format!(
                "lead backs {converted} converted opportunity/ies; delete or reassign them first"
            ),
        ));
    }

    // #1441 C5 — destructive action restricted to the record owner or an admin.
    crate::authz::ensure_can_modify(
        &mut conn,
        &headers,
        before.as_ref().and_then(|d| d.owner_id),
    )?;

    diesel::delete(
        xrm_deals::table
            .filter(xrm_deals::id.eq(id))
            .filter(xrm_deals::branch_id.eq(branch_id)),
    )
    .execute(&mut conn)
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Delete error: {e}"),
        )
    })?;

    if let Some(row) = before {
        audit::record(
            &state,
            audit::AuditRecord {
                headers: &headers,
                branch_id,
                entity: "lead",
                entity_id: Some(id),
                action: "delete",
                before: Some(serde_json::to_value(&row).unwrap_or(serde_json::Value::Null)),
                after: None,
                detail: None,
            },
        );
    }

    Ok(StatusCode::NO_CONTENT)
}

/// Typed failures for lead conversion so ineligible, missing-link and
/// ambiguous-history states map to `409 Conflict` instead of guessing.
#[derive(Debug)]
pub enum ConvertLeadError {
    NotFound,
    Conflict(String),
    Http(StatusCode, String),
    Database,
}

impl From<diesel::result::Error> for ConvertLeadError {
    fn from(error: diesel::result::Error) -> Self {
        if matches!(error, diesel::result::Error::NotFound) {
            return Self::NotFound;
        }
        log::error!("[xrm-lead-convert] database error: {error}");
        Self::Database
    }
}

impl From<(StatusCode, String)> for ConvertLeadError {
    fn from((status, message): (StatusCode, String)) -> Self {
        Self::Http(status, message)
    }
}

impl ConvertLeadError {
    fn into_http(self) -> (StatusCode, String) {
        match self {
            Self::NotFound => (StatusCode::NOT_FOUND, "Lead not found".to_string()),
            Self::Conflict(message) => (StatusCode::CONFLICT, message),
            Self::Http(status, message) => (status, message),
            Self::Database => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Lead conversion failed".to_string(),
            ),
        }
    }
}

/// `POST /api/xrm/leads/:id/convert` — turns an open lead into a
/// qualification-stage opportunity, closing the lead as `converted` in one
/// transaction. Retries return the unambiguous linked opportunity; invalid or
/// ambiguous histories return a typed conflict without changing anything.
pub async fn convert_lead_to_opportunity(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<XrmDeal>, (StatusCode, String)> {
    let mut conn = state
        .db_pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state));

    let (before, opportunity, converted_now) = conn
        .transaction::<(XrmDeal, XrmDeal, bool), ConvertLeadError, _>(|tx| {
            // Lock the scoped source first: overlapping conversions and lost-
            // response retries serialize here and re-read the committed state.
            let lead: XrmDeal = xrm_deals::table
                .filter(xrm_deals::id.eq(id))
                .filter(xrm_deals::branch_id.eq(branch_id))
                .for_update()
                .first(tx)?;
            crate::authz::ensure_can_modify(tx, &headers, lead.owner_id)?;

            let linked: Vec<XrmDeal> = xrm_deals::table
                .filter(xrm_deals::branch_id.eq(branch_id))
                .filter(xrm_deals::lead_id.eq(id))
                .filter(xrm_deals::id.ne(id))
                .order(xrm_deals::created_at.asc())
                .load(tx)?;

            let converted = lead
                .stage
                .as_deref()
                .map(|stage| stage.eq_ignore_ascii_case(STAGE_CONVERTED))
                .unwrap_or(false);
            if converted {
                return match linked.as_slice() {
                    [existing] => Ok((lead, existing.clone(), false)),
                    [] => Err(ConvertLeadError::Conflict(
                        "converted lead has no linked opportunity".to_string(),
                    )),
                    _ => Err(ConvertLeadError::Conflict(
                        "lead conversion history is ambiguous; review linked opportunities"
                            .to_string(),
                    )),
                };
            }
            if lead.lead_id.is_some() || !is_lead_stage(lead.stage.as_deref()) {
                return Err(ConvertLeadError::Conflict(
                    "lead is not eligible for conversion".to_string(),
                ));
            }
            if !linked.is_empty() {
                return Err(ConvertLeadError::Conflict(
                    "lead already has linked opportunities; review them before converting"
                        .to_string(),
                ));
            }

            let now = Utc::now();
            let name = lead
                .name
                .clone()
                .filter(|value| !value.trim().is_empty())
                .or_else(|| lead.title.clone());
            let opportunity = XrmDeal {
                id: Uuid::new_v4(),
                lead_id: Some(lead.id),
                name,
                stage_id: None,
                stage: Some("qualification".to_string()),
                probability: Some(stage_probability("qualification")),
                actual_close_date: None,
                won: None,
                lost_reason: None,
                closed_at: None,
                created_at: Some(now),
                updated_at: Some(now),
                ..lead.clone()
            };

            diesel::insert_into(xrm_deals::table)
                .values(&opportunity)
                .execute(tx)?;

            let transition = apply_stage_transition(
                tx,
                StageTransition {
                    branch_id,
                    deal_id: id,
                    stage: STAGE_CONVERTED,
                    probability: stage_probability(STAGE_CONVERTED),
                    terminal: None,
                    close_date: None,
                    lost_reason: None,
                    now,
                },
            )?;
            if !transition.changed {
                return Err(ConvertLeadError::Conflict(
                    "lead state changed during conversion".to_string(),
                ));
            }
            Ok((transition.before, opportunity, true))
        })
        .map_err(ConvertLeadError::into_http)?;

    if converted_now {
        audit::record(
            &state,
            audit::AuditRecord {
                headers: &headers,
                branch_id,
                entity: "lead",
                entity_id: Some(id),
                action: "convert",
                before: Some(serde_json::to_value(&before).unwrap_or(serde_json::Value::Null)),
                after: Some(
                    serde_json::to_value(&opportunity).unwrap_or(serde_json::Value::Null),
                ),
                detail: Some(serde_json::json!({ "opportunity_id": opportunity.id })),
            },
        );
    }

    Ok(Json(opportunity))
}

pub async fn update_lead(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateLeadRequest>,
) -> Result<Json<XrmDeal>, (StatusCode, String)> {
    let mut conn = state
        .db_pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| get_bot_context(&state));

    let now = Utc::now();

    let before: XrmDeal = xrm_deals::table
        .filter(xrm_deals::id.eq(id))
        .filter(xrm_deals::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Lead not found".to_string()))?;

    // #1441 P2 — audit trail records which fields the caller sent (captured
    // before the fields are moved out below).
    let changed_fields: Vec<&str> = [
        (req.title.is_some(), "title"),
        (req.stage.is_some(), "stage"),
        (req.lost_reason.is_some(), "lost_reason"),
        (req.custom_fields.is_some(), "custom_fields"),
    ]
    .iter()
    .filter(|(changed, _)| *changed)
    .map(|(_, field)| *field)
    .collect();

    let stage_target = req.stage.clone();
    let lost_reason_input = req.lost_reason.clone();

    // #3317 — typed custom fields merge into the stored object so unknown
    // legacy keys survive a partial edit.
    let custom_fields = merge_custom_fields(
        "lead",
        before.custom_fields.as_ref(),
        req.custom_fields.as_ref(),
    )
    .map_err(|body| (StatusCode::UNPROCESSABLE_ENTITY, body))?;
    let catalog = match crate::handlers::stage_preview::load_stage_catalog(&mut conn, branch_id) {
        Ok(catalog) => catalog,
        Err(error) => {
            log::warn!("XRM stage catalogue failed for lead update: {error}");
            crate::handlers::stage_preview::StageCatalog::default()
        }
    };
    let pipeline_id = crate::handlers::stage_preview::pipeline_id_for_branch(
        &mut conn,
        branch_id,
        Some(&custom_fields),
        before.category_slug.as_deref(),
    );
    let stage_target_info = if let Some(stage) = stage_target.as_deref() {
        crate::handlers::stage_preview::validate_stage_target(stage, &catalog, pipeline_id)?;
        let target = catalog.target_for(stage, pipeline_id)?;
        let required = &target.required_fields;
        let stored = custom_fields.as_object();
        let missing: Vec<String> = required
            .iter()
            .filter(|key| stored.map(|map| !map.contains_key(*key)).unwrap_or(true))
            .cloned()
            .collect();
        if !missing.is_empty() {
            return Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                format!(
                    "missing required fields for stage '{stage}': {}",
                    missing.join(", ")
                ),
            ));
        }
        Some(target)
    } else {
        None
    };
    let previous_pipeline_id = crate::handlers::stage_preview::pipeline_id_for_branch(
        &mut conn,
        branch_id,
        before.custom_fields.as_ref(),
        before.category_slug.as_deref(),
    );

    diesel::update(
        xrm_deals::table
            .filter(xrm_deals::id.eq(id))
            .filter(xrm_deals::branch_id.eq(branch_id)),
    )
    .set((
        xrm_deals::updated_at.eq(now),
        xrm_deals::custom_fields.eq(Some(custom_fields)),
    ))
    .execute(&mut conn)
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Update error: {e}"),
        )
    })?;

    // Keep lead forecasts correct when only the pipeline assignment changes.
    // The stage remains visible, but its persisted probability must be
    // recalculated against the new pipeline (#4404).
    if stage_target.is_none()
        && crate::handlers::stage_preview::pipeline_changed(previous_pipeline_id, pipeline_id)
        && before.closed_at.is_none()
    {
        let stage = before.stage.as_deref().unwrap_or("new");
        let probability = catalog.probability_for(stage, pipeline_id);
        diesel::update(
            xrm_deals::table
                .filter(xrm_deals::id.eq(id))
                .filter(xrm_deals::branch_id.eq(branch_id)),
        )
        .set(xrm_deals::probability.eq(Some(probability)))
        .execute(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Update probability error: {e}"),
            )
        })?;
    }

    if let Some(title) = req.title {
        diesel::update(
            xrm_deals::table
                .filter(xrm_deals::id.eq(id))
                .filter(xrm_deals::branch_id.eq(branch_id)),
        )
        .set(xrm_deals::title.eq(title))
        .execute(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Update error: {e}"),
            )
        })?;
    }

    if let Some(stage) = stage_target.as_deref() {
        let probability = stage_target_info
            .as_ref()
            .map(|target| target.probability)
            .unwrap_or_else(|| catalog.probability_for(stage, pipeline_id));
        apply_stage_transition(
            &mut conn,
            StageTransition {
                branch_id,
                deal_id: id,
                stage,
                probability,
                terminal: stage_target_info
                    .as_ref()
                    .and_then(|target| target.terminal_kind),
                close_date: None,
                lost_reason: lost_reason_input.as_deref(),
                now,
            },
        )
        .map_err(|error| match error {
            diesel::result::Error::NotFound => {
                (StatusCode::NOT_FOUND, "Lead not found".to_string())
            }
            other => (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Update error: {other}"),
            ),
        })?;
    } else if let Some(reason) = lost_reason_input
        .as_deref()
        .map(str::trim)
        .filter(|reason| !reason.is_empty())
    {
        if before.stage.as_deref() == Some(STAGE_LOST) {
            apply_stage_transition(
                &mut conn,
                StageTransition {
                    branch_id,
                    deal_id: id,
                    stage: STAGE_LOST,
                    probability: 0,
                    terminal: None,
                    close_date: None,
                    lost_reason: Some(reason),
                    now,
                },
            )
            .map_err(|error| match error {
                diesel::result::Error::NotFound => {
                    (StatusCode::NOT_FOUND, "Lead not found".to_string())
                }
                other => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("Update error: {other}"),
                ),
            })?;
        }
    }

    // Field-wise patches do not carry a meaningful before/after snapshot; the
    // audit row records which fields the caller sent, plus the full row now
    // that custom fields are editable (#3317).
    let after: XrmDeal = xrm_deals::table
        .filter(xrm_deals::id.eq(id))
        .filter(xrm_deals::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Lead not found".to_string()))?;

    audit::record(
        &state,
        audit::AuditRecord {
            headers: &headers,
            branch_id,
            entity: "lead",
            entity_id: Some(id),
            action: "update",
            before: Some(serde_json::to_value(&before).unwrap_or(serde_json::Value::Null)),
            after: Some(serde_json::to_value(&after).unwrap_or(serde_json::Value::Null)),
            detail: Some(serde_json::json!({ "fields": changed_fields })),
        },
    );

    Ok(Json(after))
}
