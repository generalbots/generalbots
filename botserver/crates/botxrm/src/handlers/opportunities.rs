use axum::{
    extract::{Path, Query, State},
    http::HeaderMap,
    http::StatusCode,
    Json,
};
use chrono::{NaiveDate, Utc};
use diesel::prelude::*;
use std::sync::Arc;
use uuid::Uuid;

use crate::audit;
use crate::custom_fields::merge_custom_fields;
use crate::handlers::stage_transition::{apply_stage_transition, StageTransition};
use crate::models::*;
use crate::requests::*;
use crate::schema::xrm_deals;
use crate::CrateState;

fn db_err<E: std::fmt::Display>(e: E) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
}

fn default_bot_id(state: &CrateState) -> Uuid {
    use crate::schema::bots::dsl::{bots, id, is_default_for_branch};

    let Ok(mut conn) = state.db_pool.get() else {
        return Uuid::nil();
    };
    bots.filter(is_default_for_branch.eq(true))
        .select(id)
        .first::<Uuid>(&mut conn)
        .unwrap_or(Uuid::nil())
}

pub async fn create_opportunity(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(req): Json<CreateOpportunityRequest>,
) -> Result<Json<XrmDeal>, (StatusCode, String)> {
    let mut conn = state
        .db_pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| state.get_bot_context());

    // #1441 C4 — an unnamed opportunity cannot be told apart in the grid.
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "name is required".to_string()));
    }

    let id = Uuid::new_v4();
    let now = Utc::now();

    let expected_close = req
        .expected_close_date
        .and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok());

    let stage = req.stage.unwrap_or_else(|| "qualification".to_string());

    let custom_fields = merge_custom_fields("opportunity", None, req.custom_fields.as_ref())
        .map_err(|body| (StatusCode::UNPROCESSABLE_ENTITY, body))?;

    let catalog = crate::handlers::stage_preview::load_stage_catalog(&mut conn, branch_id)
        .map_err(db_err)?;
    let pipeline_id = catalog.pipeline_for(Some(&custom_fields), None);
    let target = catalog.target_for(&stage, pipeline_id)?;
    let probability = target.probability;
    let close = crate::handlers::stage_transition::initial_close_for_kind(target.terminal_kind, now);

    let opportunity = XrmDeal {
        id,
        org_id: branch_id,
        bot_id: default_bot_id(&state),
        branch_id,
        lead_id: req.lead_id,
        account_id: req.account_id,
        contact_id: req.contact_id,
        am_id: None,
        title: None,
        name: Some(name),
        description: req.description,
        value: req.value,
        currency: req.currency.or(Some("USD".to_string())),
        stage_id: None,
        stage: Some(stage),
        probability: Some(probability),
        source: None,
        segment_id: None,
        department_id: None,
        expected_close_date: expected_close,
        actual_close_date: close.actual_close_date,
        period: None,
        deal_date: None,
        won: close.won,
        owner_id: None,
        lost_reason: None,
        closed_at: close.closed_at,
        notes: None,
        tags: None,
        custom_fields: Some(custom_fields),
        created_at: Some(now),
        updated_at: Some(now),
        category_slug: None,
    };

    diesel::insert_into(xrm_deals::table)
        .values(&opportunity)
        .execute(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Insert error: {e}"),
            )
        })?;

    audit::record(
        &state,
        audit::AuditRecord {
            headers: &headers,
            branch_id,
            entity: "opportunity",
            entity_id: Some(id),
            action: "create",
            before: None,
            after: Some(serde_json::to_value(&opportunity).unwrap_or(serde_json::Value::Null)),
            detail: None,
        },
    );
    Ok(Json(opportunity))
}

pub async fn list_opportunities(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<axum::response::Response, (StatusCode, String)> {
    use axum::response::IntoResponse;
    let mut conn = state
        .db_pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| state.get_bot_context());
    let limit = query.limit.unwrap_or(50);
    let offset = query.offset.unwrap_or(0);

    // Built twice (count + page) because boxed diesel queries are consumed
    // on execution; the closure keeps the filter list in one place (#1441 P2).
    let make_q = || {
        let mut q = xrm_deals::table
            .filter(xrm_deals::branch_id.eq(branch_id))
            .into_boxed();
        if let Some(stage) = &query.stage {
            q = q.filter(xrm_deals::stage.eq(stage.clone()));
        }
        if let Some(search) = &query.search {
            let pattern = format!("%{search}%");
            q = q.filter(xrm_deals::name.ilike(pattern));
        }
        if let Some(department_id) = query.department_id {
            q = q.filter(xrm_deals::department_id.eq(department_id));
        }
        if let Some(source) = &query.source {
            q = q.filter(xrm_deals::source.eq(source.clone()));
        }
        q
    };

    // #1441 P2 — X-Total-Count lets the UI paginate without a second probe.
    let total: i64 = make_q().count().get_result(&mut conn).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Count error: {e}"),
        )
    })?;

    let opportunities: Vec<XrmDeal> = make_q()
        .order(xrm_deals::created_at.desc())
        .limit(limit)
        .offset(offset)
        .load(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Query error: {e}"),
            )
        })?;

    Ok(([("X-Total-Count", total.to_string())], Json(opportunities)).into_response())
}

pub async fn get_opportunity(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<XrmDeal>, (StatusCode, String)> {
    let mut conn = state
        .db_pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| state.get_bot_context());

    let opp: XrmDeal = xrm_deals::table
        .filter(xrm_deals::id.eq(id))
        .filter(xrm_deals::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Opportunity not found".to_string()))?;

    Ok(Json(opp))
}

/// `PUT /api/xrm/opportunities/:id` — stage/value edits in one statement,
/// audited with the before/after snapshot.
pub async fn update_opportunity(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateOpportunityRequest>,
) -> Result<Json<XrmDeal>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| state.get_bot_context());

    let before: XrmDeal = xrm_deals::table
        .filter(xrm_deals::id.eq(id))
        .filter(xrm_deals::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Opportunity not found".to_string()))?;

    let stage_target = req.stage.clone();
    let now = Utc::now();
    let expected_close = req
        .expected_close_date
        .as_deref()
        .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok());

    let custom_fields = merge_custom_fields(
        "opportunity",
        before.custom_fields.as_ref(),
        req.custom_fields.as_ref(),
    )
    .map_err(|body| (StatusCode::UNPROCESSABLE_ENTITY, body))?;

    // Validate stage changes at the owning backend before persisting any
    // other fields. This keeps direct opportunity edits aligned with the
    // board and lifecycle stage write paths.
    let stage_target_info = if let Some(stage) = stage_target.as_deref() {
        let catalog = crate::handlers::stage_preview::load_stage_catalog(&mut conn, branch_id)
            .map_err(db_err)?;
        let pipeline_id = catalog.pipeline_for(Some(&custom_fields), before.category_slug.as_deref());
        Some(catalog.target_for(stage, pipeline_id)?)
    } else {
        None
    };

    diesel::update(
        xrm_deals::table
            .filter(xrm_deals::id.eq(id))
            .filter(xrm_deals::branch_id.eq(branch_id)),
    )
    .set((
        req.name.clone().map(|v| xrm_deals::name.eq(v)),
        req.value.map(|v| xrm_deals::value.eq(v)),
        req.currency.clone().map(|v| xrm_deals::currency.eq(v)),
        expected_close.map(|v| xrm_deals::expected_close_date.eq(v)),
        req.description
            .clone()
            .map(|v| xrm_deals::description.eq(v)),
        req.source.clone().map(|v| xrm_deals::source.eq(v)),
        req.owner_id.map(|v| xrm_deals::owner_id.eq(v)),
        xrm_deals::custom_fields.eq(Some(custom_fields)),
        xrm_deals::updated_at.eq(now),
    ))
    .execute(&mut conn)
    .map_err(db_err)?;

    if let (Some(stage), Some(target)) = (stage_target.as_deref(), stage_target_info) {
        apply_stage_transition(
            &mut conn,
            StageTransition {
                branch_id,
                deal_id: id,
                stage,
                probability: target.probability,
                terminal: target.terminal_kind,
                close_date: None,
                lost_reason: None,
                now,
            },
        )
        .map_err(|error| match error {
            diesel::result::Error::NotFound => {
                (StatusCode::NOT_FOUND, "Opportunity not found".to_string())
            }
            other => (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Update error: {other}"),
            ),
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
            entity: "opportunity",
            entity_id: Some(id),
            action: "update",
            before: Some(serde_json::to_value(&before).unwrap_or(serde_json::Value::Null)),
            after: Some(serde_json::to_value(&after).unwrap_or(serde_json::Value::Null)),
            detail: None,
        },
    );
    Ok(Json(after))
}

pub async fn close_opportunity(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<CloseOpportunityRequest>,
) -> Result<Json<XrmDeal>, (StatusCode, String)> {
    let mut conn = state
        .db_pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| state.get_bot_context());

    let now = Utc::now();
    let close_date = req
        .actual_close_date
        .as_deref()
        .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok());

    let stage = if req.won { "won" } else { "lost" };
    let probability = if req.won { 100 } else { 0 };
    let lost_reason = if req.won {
        None
    } else {
        req.lost_reason.as_deref()
    };

    let outcome = apply_stage_transition(
        &mut conn,
        StageTransition {
            branch_id,
            deal_id: id,
            stage,
            probability,
            terminal: None,
            close_date,
            lost_reason,
            now,
        },
    )
    .map_err(|error| match error {
        diesel::result::Error::NotFound => {
            (StatusCode::NOT_FOUND, "Opportunity not found".to_string())
        }
        other => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Update error: {other}"),
        ),
    })?;

    if outcome.changed {
        let detail = if req.won {
            None
        } else {
            outcome
                .after
                .lost_reason
                .clone()
                .map(|reason| serde_json::json!({ "lost_reason": reason }))
        };
        audit::record(
            &state,
            audit::AuditRecord {
                headers: &headers,
                branch_id,
                entity: "opportunity",
                entity_id: Some(id),
                action: if req.won { "close_won" } else { "close_lost" },
                before: Some(serde_json::to_value(&outcome.before).unwrap_or(serde_json::Value::Null)),
                after: Some(serde_json::to_value(&outcome.after).unwrap_or(serde_json::Value::Null)),
                detail,
            },
        );
    }
    Ok(Json(outcome.after))
}

pub async fn delete_opportunity(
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

    if let Some(row) = before {
        audit::record(
            &state,
            audit::AuditRecord {
                headers: &headers,
                branch_id,
                entity: "opportunity",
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
