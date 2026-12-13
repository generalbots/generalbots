//! #3328 — per-category default pipelines and the editable stage editor.
//!
//! The pipeline catalogue is global; the stages are per branch because
//! `xrm_pipeline_stages.bot_id` is NOT NULL. `seed_category_pipelines` runs at
//! bootstrap and is idempotent (a pipeline that already has stages is skipped).

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

use crate::models::XrmPipelineStage;
use crate::schema::{xrm_pipeline_stages, xrm_pipelines};
use crate::CrateState;

pub use crate::pipeline_defaults::seed_category_pipelines;

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Insertable)]
#[diesel(table_name = xrm_pipelines)]
pub struct XrmPipeline {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub category_slug: String,
    pub name: String,
    pub entity_type: String,
    pub is_default: bool,
    pub metadata: serde_json::Value,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

fn db_err<E: std::fmt::Display>(e: E) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
}

#[derive(Debug, Serialize)]
pub struct PipelineView {
    pub pipeline: XrmPipeline,
    pub stages: Vec<XrmPipelineStage>,
}

#[derive(Debug, Deserialize)]
pub struct PipelineQuery {
    pub category: Option<String>,
}

/// `GET /api/xrm/pipelines?category=` — global defaults plus branch clones.
pub async fn list_pipelines(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    principal: crate::authz::Principal,
    Query(query): Query<PipelineQuery>,
) -> Result<Json<Vec<PipelineView>>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let workspace = crate::authz::workspace(&state, &mut conn, &headers, &principal)?;
    let branch_id = workspace.branch_id;

    let mut q = xrm_pipelines::table
        .filter(
            xrm_pipelines::branch_id
                .eq(branch_id)
                .or(xrm_pipelines::branch_id.eq(Uuid::nil())),
        )
        .into_boxed();
    if let Some(category) = query.category.as_deref().filter(|c| !c.is_empty()) {
        q = q.filter(xrm_pipelines::category_slug.eq(category.to_string()));
    }
    let pipelines: Vec<XrmPipeline> = q
        .order((
            xrm_pipelines::category_slug.asc(),
            xrm_pipelines::name.asc(),
        ))
        .load(&mut conn)
        .map_err(db_err)?;

    let mut views = Vec::with_capacity(pipelines.len());
    for pipeline in pipelines {
        let stages = stages_for(&mut conn, pipeline.id, branch_id)?;
        views.push(PipelineView { pipeline, stages });
    }
    Ok(Json(views))
}

fn stages_for(
    conn: &mut diesel::PgConnection,
    pipeline_id: Uuid,
    branch_id: Uuid,
) -> Result<Vec<XrmPipelineStage>, (StatusCode, String)> {
    xrm_pipeline_stages::table
        .filter(xrm_pipeline_stages::pipeline_id.eq(pipeline_id))
        .filter(
            xrm_pipeline_stages::branch_id
                .eq(branch_id)
                .or(xrm_pipeline_stages::branch_id.eq(Uuid::nil())),
        )
        .order(xrm_pipeline_stages::stage_order.asc())
        .load(conn)
        .map_err(db_err)
}

#[derive(Debug, Deserialize)]
pub struct CreatePipelineRequest {
    pub category_slug: String,
    pub name: String,
    /// Source pipeline to clone the phases from; defaults to the category's
    /// global default pipeline.
    pub clone_from: Option<Uuid>,
    pub entity_type: Option<String>,
}

/// `POST /api/xrm/pipelines` — clone a pipeline for the caller's branch.
pub async fn create_pipeline(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    principal: crate::authz::Principal,
    Json(req): Json<CreatePipelineRequest>,
) -> Result<Json<PipelineView>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let workspace = crate::authz::workspace(&state, &mut conn, &headers, &principal)?;
    let branch_id = workspace.branch_id;
    workspace.require_admin()?;
    let category = crate::categories::validate_category(&mut conn, branch_id, &req.category_slug)?;
    let name = req.name.trim();
    if name.is_empty() || name.len() > 120 {
        return Err((
            StatusCode::BAD_REQUEST,
            "name must be 1..120 chars".to_string(),
        ));
    }
    let bot_id = state.bot_for_branch(branch_id);
    if bot_id.is_nil() {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "branch has no active bot to own the pipeline".to_string(),
        ));
    }

    let source = match req.clone_from {
        Some(id) => id,
        None => crate::categories::default_pipeline_id(&mut conn, &category).ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                "category has no default pipeline".to_string(),
            )
        })?,
    };

    xrm_pipelines::table
        .filter(xrm_pipelines::id.eq(source))
        .filter(xrm_pipelines::category_slug.eq(&category))
        .filter(xrm_pipelines::branch_id.eq_any([branch_id, Uuid::nil()]))
        .select(xrm_pipelines::id)
        .first::<Uuid>(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Source pipeline not found".to_string()))?;

    let id = Uuid::new_v4();
    let now = chrono::Utc::now();
    let row = XrmPipeline {
        id,
        org_id: workspace.org_id,
        branch_id,
        category_slug: category.clone(),
        name: name.to_string(),
        entity_type: req.entity_type.unwrap_or_else(|| "account".to_string()),
        is_default: false,
        metadata: serde_json::json!({"cloned_from": source}),
        created_at: now,
        updated_at: now,
    };
    diesel::insert_into(xrm_pipelines::table)
        .values(&row)
        .execute(&mut conn)
        .map_err(db_err)?;

    let source_stages: Vec<XrmPipelineStage> = xrm_pipeline_stages::table
        .filter(xrm_pipeline_stages::pipeline_id.eq(source))
        .filter(
            xrm_pipeline_stages::branch_id
                .eq(branch_id)
                .or(xrm_pipeline_stages::branch_id.eq(Uuid::nil())),
        )
        .order(xrm_pipeline_stages::stage_order.asc())
        .load(&mut conn)
        .map_err(db_err)?;
    for stage in source_stages {
        let cloned = XrmPipelineStage {
            id: Uuid::new_v4(),
            org_id: row.org_id,
            bot_id,
            branch_id,
            pipeline_id: Some(id),
            name: stage.name,
            stage_order: stage.stage_order,
            probability: stage.probability,
            is_won: stage.is_won,
            is_lost: stage.is_lost,
            color: stage.color,
            created_at: now,
            key: stage.key,
            label: stage.label,
            required_fields: stage.required_fields,
            sla_days: stage.sla_days,
            metadata: stage.metadata,
        };
        diesel::insert_into(xrm_pipeline_stages::table)
            .values(&cloned)
            .execute(&mut conn)
            .map_err(db_err)?;
    }

    drop(conn);
    get_pipeline(State(state), headers, principal, Path(id)).await
}

/// `GET /api/xrm/pipelines/:id`
pub async fn get_pipeline(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    principal: crate::authz::Principal,
    Path(id): Path<Uuid>,
) -> Result<Json<PipelineView>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let workspace = crate::authz::workspace(&state, &mut conn, &headers, &principal)?;
    let branch_id = workspace.branch_id;
    let pipeline = xrm_pipelines::table
        .filter(xrm_pipelines::id.eq(id))
        .filter(
            xrm_pipelines::branch_id
                .eq(branch_id)
                .or(xrm_pipelines::branch_id.eq(Uuid::nil())),
        )
        .first::<XrmPipeline>(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "pipeline not found".to_string()))?;
    let stages = stages_for(&mut conn, id, branch_id)?;
    Ok(Json(PipelineView { pipeline, stages }))
}

#[derive(Debug, Deserialize)]
pub struct StageInput {
    pub id: Option<Uuid>,
    pub key: String,
    pub label: Option<String>,
    pub stage_order: i32,
    pub probability: Option<i32>,
    pub required_fields: Option<serde_json::Value>,
    pub sla_days: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateStagesRequest {
    pub stages: Vec<StageInput>,
}

/// `PUT /api/xrm/pipelines/:id/stages` — reorder/rename/probability/required.
pub async fn update_pipeline_stages(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    principal: crate::authz::Principal,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateStagesRequest>,
) -> Result<Json<PipelineView>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let workspace = crate::authz::workspace(&state, &mut conn, &headers, &principal)?;
    let branch_id = workspace.branch_id;
    workspace.require_admin()?;

    let pipeline = xrm_pipelines::table
        .filter(xrm_pipelines::id.eq(id))
        .filter(
            xrm_pipelines::branch_id
                .eq(branch_id)
                .or(xrm_pipelines::branch_id.eq(Uuid::nil())),
        )
        .first::<XrmPipeline>(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "pipeline not found".to_string()))?;

    let org_id = workspace.org_id;
    let bot_id = state.bot_for_branch(branch_id);
    if req.stages.is_empty() {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "stages is empty".to_string(),
        ));
    }

    for input in req.stages {
        let key = input.key.trim();
        if key.is_empty() || key.len() > 60 {
            return Err((
                StatusCode::BAD_REQUEST,
                "stage key must be 1..60 chars".to_string(),
            ));
        }
        let label = input.label.unwrap_or_else(|| key.to_string());
        let probability = input.probability.unwrap_or(0).clamp(0, 100);
        let required = input
            .required_fields
            .unwrap_or_else(|| serde_json::json!([]));
        let existing = match input.id {
            Some(stage_id) => xrm_pipeline_stages::table
                .filter(xrm_pipeline_stages::id.eq(stage_id))
                .filter(xrm_pipeline_stages::pipeline_id.eq(id))
                .filter(xrm_pipeline_stages::branch_id.eq(branch_id))
                .first::<XrmPipelineStage>(&mut conn)
                .ok(),
            None => None,
        };
        match existing {
            Some(stage) => {
                diesel::update(
                    xrm_pipeline_stages::table
                        .filter(xrm_pipeline_stages::id.eq(stage.id))
                        .filter(xrm_pipeline_stages::branch_id.eq(branch_id)),
                )
                .set((
                    xrm_pipeline_stages::name.eq(key.to_string()),
                    xrm_pipeline_stages::key.eq(Some(key.to_string())),
                    xrm_pipeline_stages::label.eq(Some(label)),
                    xrm_pipeline_stages::stage_order.eq(input.stage_order.clamp(1, 999)),
                    xrm_pipeline_stages::probability.eq(probability),
                    xrm_pipeline_stages::required_fields.eq(required),
                    xrm_pipeline_stages::sla_days.eq(input.sla_days),
                ))
                .execute(&mut conn)
                .map_err(db_err)?;
            }
            None => {
                let row = XrmPipelineStage {
                    id: Uuid::new_v4(),
                    org_id,
                    bot_id,
                    name: key.to_string(),
                    stage_order: input.stage_order.clamp(1, 999),
                    probability,
                    is_won: key == "won" || key == "committed" || key == "converted",
                    is_lost: key == "lost" || key == "passed" || key == "rejected",
                    color: None,
                    created_at: chrono::Utc::now(),
                    branch_id,
                    pipeline_id: Some(pipeline.id),
                    key: Some(key.to_string()),
                    label: Some(label),
                    required_fields: required,
                    sla_days: input.sla_days,
                    metadata: serde_json::json!({}),
                };
                diesel::insert_into(xrm_pipeline_stages::table)
                    .values(&row)
                    .execute(&mut conn)
                    .map_err(db_err)?;
            }
        }
    }

    drop(conn);
    get_pipeline(State(state), headers, principal, Path(id)).await
}
