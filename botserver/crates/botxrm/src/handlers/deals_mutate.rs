//! #1441 — deal mutations (update/delete), split out of `crm.rs` for the
//! 450-line budget. Both snapshot the row into `xrm_audit_logs` before and
//! after so the XRM audit drawer can answer who changed what, when.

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
    apply_stage_transition, StageTransition, STAGE_LOST, STAGE_WON,
};
use crate::models::XrmDeal;
use crate::requests::UpdateDealRequest;
use crate::schema::xrm_deals;
use crate::CrateState;

pub async fn update_deal(
    State(state): State<Arc<CrateState>>,

    headers: HeaderMap,

    Path(id): Path<Uuid>,

    Json(req): Json<UpdateDealRequest>,
) -> Result<Json<XrmDeal>, (StatusCode, String)> {
    let mut conn = state
        .db_pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| state.get_bot_context());

    let before: XrmDeal = xrm_deals::table
        .filter(xrm_deals::id.eq(id))
        .filter(xrm_deals::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Deal not found".to_string()))?;

    let now = Utc::now();
    let stage_target = req.stage.clone().or_else(|| {
        req.won.map(|won| {
            if won {
                STAGE_WON.to_string()
            } else {
                STAGE_LOST.to_string()
            }
        })
    });
    let lost_reason_input = req.lost_reason.clone();

    // #3317 — typed custom fields merge into the stored object so unknown
    // legacy keys survive a partial edit.
    let custom_fields = merge_custom_fields(
        "deal",
        before.custom_fields.as_ref(),
        req.custom_fields.as_ref(),
    )
    .map_err(|body| (StatusCode::UNPROCESSABLE_ENTITY, body))?;

    // #4404 — resolve the target stage weight from the deal's own pipeline so
    // an edit persists the same probability preview and forecast calculate.
    let catalog = match crate::handlers::stage_preview::load_stage_catalog(&mut conn, branch_id) {
        Ok(catalog) => catalog,
        Err(error) => {
            log::warn!("XRM stage catalogue failed for deal update: {error}");
            crate::handlers::stage_preview::StageCatalog::default()
        }
    };
    let pipeline_id = crate::handlers::stage_preview::pipeline_id_for_branch(
        &mut conn,
        branch_id,
        Some(&custom_fields),
        before.category_slug.as_deref(),
    );
    let previous_pipeline_id = crate::handlers::stage_preview::pipeline_id_for_branch(
        &mut conn,
        branch_id,
        before.custom_fields.as_ref(),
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
    let stage_probability_value = stage_target_info.as_ref().map(|target| target.probability);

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

    // A pipeline-only edit keeps the stage but changes its configured weight.
    // Refresh the persisted probability now so the forecast agrees with the
    // stage preview after the record is reloaded (#4404).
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

    if let Some(name) = req.name {
        diesel::update(
            xrm_deals::table
                .filter(xrm_deals::id.eq(id))
                .filter(xrm_deals::branch_id.eq(branch_id)),
        )
        .set(xrm_deals::name.eq(name))
        .execute(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Update error: {e}"),
            )
        })?;
    }

    if let Some(value) = req.value {
        diesel::update(
            xrm_deals::table
                .filter(xrm_deals::id.eq(id))
                .filter(xrm_deals::branch_id.eq(branch_id)),
        )
        .set(xrm_deals::value.eq(value))
        .execute(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Update error: {e}"),
            )
        })?;
    }

    if let Some(currency) = req.currency {
        diesel::update(
            xrm_deals::table
                .filter(xrm_deals::id.eq(id))
                .filter(xrm_deals::branch_id.eq(branch_id)),
        )
        .set(xrm_deals::currency.eq(currency))
        .execute(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Update error: {e}"),
            )
        })?;
    }

    if let Some(stage) = stage_target.as_deref() {
        let probability = stage_probability_value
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
                (StatusCode::NOT_FOUND, "Deal not found".to_string())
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
                    (StatusCode::NOT_FOUND, "Deal not found".to_string())
                }
                other => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("Update error: {other}"),
                ),
            })?;
        }
    }

    if let Some(department_id) = req.department_id {
        diesel::update(
            xrm_deals::table
                .filter(xrm_deals::id.eq(id))
                .filter(xrm_deals::branch_id.eq(branch_id)),
        )
        .set(xrm_deals::department_id.eq(department_id))
        .execute(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Update error: {e}"),
            )
        })?;
    }

    if let Some(owner_id) = req.owner_id {
        diesel::update(
            xrm_deals::table
                .filter(xrm_deals::id.eq(id))
                .filter(xrm_deals::branch_id.eq(branch_id)),
        )
        .set(xrm_deals::owner_id.eq(owner_id))
        .execute(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Update error: {e}"),
            )
        })?;
    }

    // #3082 — a lead converted into a deal must be linkable to the XRM
    // contact/account it came from. The request fields existed but were
    // silently ignored, so converted deals never appeared on the timeline.
    if let Some(contact_id) = req.contact_id {
        diesel::update(
            xrm_deals::table
                .filter(xrm_deals::id.eq(id))
                .filter(xrm_deals::branch_id.eq(branch_id)),
        )
        .set(xrm_deals::contact_id.eq(Some(contact_id)))
        .execute(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Update error: {e}"),
            )
        })?;
    }

    if let Some(account_id) = req.account_id {
        diesel::update(
            xrm_deals::table
                .filter(xrm_deals::id.eq(id))
                .filter(xrm_deals::branch_id.eq(branch_id)),
        )
        .set(xrm_deals::account_id.eq(Some(account_id)))
        .execute(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Update error: {e}"),
            )
        })?;
    }

    if let Some(notes) = req.notes {
        diesel::update(
            xrm_deals::table
                .filter(xrm_deals::id.eq(id))
                .filter(xrm_deals::branch_id.eq(branch_id)),
        )
        .set(xrm_deals::notes.eq(notes))
        .execute(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Update error: {e}"),
            )
        })?;
    }

    if let Some(tags) = req.tags {
        diesel::update(
            xrm_deals::table
                .filter(xrm_deals::id.eq(id))
                .filter(xrm_deals::branch_id.eq(branch_id)),
        )
        .set(xrm_deals::tags.eq(Some(tags)))
        .execute(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Update error: {e}"),
            )
        })?;
    }

    // #3068 — the form sends `YYYY-MM-DD`, but the update handler ignored
    // this field entirely, so an expected close date never persisted.
    if let Some(date) = req.expected_close_date {
        let parsed = chrono::NaiveDate::parse_from_str(&date, "%Y-%m-%d").ok();
        diesel::update(
            xrm_deals::table
                .filter(xrm_deals::id.eq(id))
                .filter(xrm_deals::branch_id.eq(branch_id)),
        )
        .set(xrm_deals::expected_close_date.eq(parsed))
        .execute(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Update error: {e}"),
            )
        })?;
    }

    let after: XrmDeal = xrm_deals::table
        .filter(xrm_deals::id.eq(id))
        .filter(xrm_deals::branch_id.eq(branch_id))
        .first(&mut conn)
        .unwrap_or_else(|_| before.clone());

    audit::record(
        &state,
        audit::AuditRecord {
            headers: &headers,
            branch_id,
            entity: "deal",
            entity_id: Some(id),
            action: "update",
            before: Some(serde_json::to_value(&before).unwrap_or(serde_json::Value::Null)),
            after: Some(serde_json::to_value(&after).unwrap_or(serde_json::Value::Null)),
            detail: None,
        },
    );

    Ok(Json(after))
}

pub async fn delete_deal(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, (StatusCode, String)> {
    let mut conn = state
        .db_pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| state.get_bot_context());

    let before: Option<XrmDeal> = xrm_deals::table
        .filter(xrm_deals::id.eq(id))
        .filter(xrm_deals::branch_id.eq(branch_id))
        .first(&mut conn)
        .ok();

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

    // #3071 — the attachment registry is the only thing pointing at the deal's
    // Drive objects, and it has no FK to cascade from. Clear it with the deal
    // so a later id reuse cannot surface stale documents on someone else's
    // record.
    if let Err(error) = diesel::sql_query(
        "DELETE FROM xrm_attachments WHERE opportunity_id = $1 AND branch_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .execute(&mut conn)
    {
        log::warn!("XRM deal delete: attachment registry cleanup failed for {id}: {error}");
    }

    if let Some(row) = before {
        audit::record(
            &state,
            audit::AuditRecord {
                headers: &headers,
                branch_id,
                entity: "deal",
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
