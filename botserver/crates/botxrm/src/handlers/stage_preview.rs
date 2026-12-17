//! #3473 — forecast preview for a pipeline stage move.
//!
//! The kanban used to move a card on drop with no preview: the value,
//! probability, expected close and the weighted forecast delta were only
//! visible after the fact, and a rejected move gave no reason. This endpoint
//! resolves the same rules the write path enforces (branch scope, pipeline
//! stage row, required fields) and returns everything the side panel needs in
//! one round trip, so the UI never invents a number.

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

use crate::models::{stage_probability, XrmPipelineStage};
use crate::schema::{
    xrm_accounts, xrm_categories, xrm_contacts, xrm_deals, xrm_pipeline_stages,
};
use crate::CrateState;

#[derive(Debug, Deserialize)]
pub struct StagePreviewQuery {
    pub stage: String,
}

#[derive(Debug, Serialize)]
pub struct StagePreviewContact {
    pub name: String,
    pub email: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct StagePreview {
    pub deal_id: Uuid,
    pub title: String,
    pub from_stage: String,
    pub to_stage: String,
    pub value: f64,
    pub currency: String,
    pub probability_before: i32,
    pub probability_after: i32,
    pub expected_close: Option<String>,
    pub weighted_before: f64,
    pub weighted_after: f64,
    pub weighted_delta: f64,
    pub required_fields: Vec<String>,
    pub missing_fields: Vec<String>,
    pub account: Option<String>,
    pub contact: Option<StagePreviewContact>,
    pub same_stage: bool,
    pub can_move: bool,
}

/// Resolves the category pipeline attached to a deal: the explicit
/// `custom_fields.pipeline_id` first, then the category default. Mirrors the
/// rule `update_lead_stage` already applies before enforcing required fields.
pub(crate) fn pipeline_id_for(
    conn: &mut diesel::PgConnection,
    custom_fields: Option<&serde_json::Value>,
    category_slug: Option<&str>,
) -> Option<Uuid> {
    custom_fields
        .and_then(|value| value.get("pipeline_id"))
        .and_then(|value| value.as_str())
        .and_then(|value| Uuid::parse_str(value).ok())
        .or_else(|| {
            category_slug.and_then(|slug| crate::categories::default_pipeline_id(conn, slug))
        })
}

/// Branch-aware pipeline lookup used by preview, write and forecast. A
/// branch-specific category row shadows the global catalogue row of the same
/// slug, matching `GET /api/xrm/categories`.
pub(crate) fn pipeline_id_for_branch(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    custom_fields: Option<&serde_json::Value>,
    category_slug: Option<&str>,
) -> Option<Uuid> {
    custom_fields
        .and_then(|value| value.get("pipeline_id"))
        .and_then(|value| value.as_str())
        .and_then(|value| Uuid::parse_str(value).ok())
        .or_else(|| {
            category_slug.and_then(|slug| {
                crate::categories::default_pipeline_id_for(conn, slug, branch_id)
            })
        })
}

/// One stage row for a branch, scoped to a pipeline when the deal belongs to
/// one. `pipeline_id = NULL` addresses the legacy global stages.
pub(crate) fn stage_row(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    stage: &str,
    pipeline_id: Option<Uuid>,
) -> Option<XrmPipelineStage> {
    let query = xrm_pipeline_stages::table
        .filter(xrm_pipeline_stages::branch_id.eq(branch_id))
        .filter(xrm_pipeline_stages::name.eq(stage))
        .into_boxed();
    let query = match pipeline_id {
        Some(id) => query.filter(xrm_pipeline_stages::pipeline_id.eq(id)),
        None => query.filter(xrm_pipeline_stages::pipeline_id.is_null()),
    };
    query.first::<XrmPipelineStage>(conn).ok()
}

#[derive(Debug, Clone)]
struct StageDefinition {
    pipeline_id: Option<Uuid>,
    name: String,
    probability: i32,
    is_won: bool,
    is_lost: bool,
}

/// Branch-scoped stage catalogue and category pipeline map, loaded once per
/// aggregate so forecast calculation never queries per deal and never lets a
/// different pipeline's stage override a branch or built-in fallback.
#[derive(Debug, Default)]
pub(crate) struct StageCatalog {
    stages: Vec<StageDefinition>,
    category_pipelines: HashMap<String, Option<Uuid>>,
}

pub(crate) fn load_stage_catalog(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
) -> diesel::result::QueryResult<StageCatalog> {
    let stage_rows: Vec<(Option<Uuid>, String, i32, bool, bool)> =
        xrm_pipeline_stages::table
            .filter(xrm_pipeline_stages::branch_id.eq(branch_id))
            .select((
                xrm_pipeline_stages::pipeline_id,
                xrm_pipeline_stages::name,
                xrm_pipeline_stages::probability,
                xrm_pipeline_stages::is_won,
                xrm_pipeline_stages::is_lost,
            ))
            .load(conn)?;
    let branch_categories: Vec<(String, Option<Uuid>)> = xrm_categories::table
        .filter(xrm_categories::branch_id.eq(branch_id))
        .select((xrm_categories::slug, xrm_categories::default_pipeline_id))
        .load(conn)?;
    let global_categories: Vec<(String, Option<Uuid>)> = xrm_categories::table
        .filter(xrm_categories::branch_id.eq(Uuid::nil()))
        .select((xrm_categories::slug, xrm_categories::default_pipeline_id))
        .load(conn)?;
    let mut category_pipelines = HashMap::new();
    for (slug, pipeline_id) in global_categories {
        category_pipelines.insert(slug, pipeline_id);
    }
    for (slug, pipeline_id) in branch_categories {
        category_pipelines.insert(slug, pipeline_id);
    }
    let stages = stage_rows
        .into_iter()
        .map(
            |(pipeline_id, name, probability, is_won, is_lost)| StageDefinition {
                pipeline_id,
                name,
                probability,
                is_won,
                is_lost,
            },
        )
        .collect();
    Ok(StageCatalog {
        stages,
        category_pipelines,
    })
}

impl StageCatalog {
    pub(crate) fn pipeline_for(
        &self,
        custom_fields: Option<&serde_json::Value>,
        category_slug: Option<&str>,
    ) -> Option<Uuid> {
        custom_fields
            .and_then(|value| value.get("pipeline_id"))
            .and_then(|value| value.as_str())
            .and_then(|value| Uuid::parse_str(value).ok())
            .or_else(|| {
                category_slug
                    .and_then(|slug| self.category_pipelines.get(slug).copied().flatten())
            })
    }

    fn definition_for(&self, stage: &str, pipeline_id: Option<Uuid>) -> Option<&StageDefinition> {
        if let Some(id) = pipeline_id {
            if let Some(row) = self.stages.iter().find(|row| {
                row.pipeline_id == Some(id) && row.name.eq_ignore_ascii_case(stage)
            }) {
                return Some(row);
            }
        }
        self.stages.iter().find(|row| {
            row.pipeline_id.is_none() && row.name.eq_ignore_ascii_case(stage)
        })
    }

    pub(crate) fn has_definition(&self, stage: &str, pipeline_id: Option<Uuid>) -> bool {
        self.definition_for(stage, pipeline_id).is_some()
    }

    pub(crate) fn probability_for(&self, stage: &str, pipeline_id: Option<Uuid>) -> i32 {
        self.definition_for(stage, pipeline_id)
            .map(|row| row.probability)
            .unwrap_or_else(|| stage_probability(stage))
    }

    pub(crate) fn is_terminal_for(&self, stage: &str, pipeline_id: Option<Uuid>) -> bool {
        match self.definition_for(stage, pipeline_id) {
            Some(row) => row.is_won || row.is_lost,
            None => is_builtin_terminal_stage(stage),
        }
    }
}

pub(crate) fn is_builtin_terminal_stage(stage: &str) -> bool {
    ["won", "lost", "converted"]
        .iter()
        .any(|name| name.eq_ignore_ascii_case(stage))
}

/// The probability the branch configured for a stage, falling back to the
/// hardcoded default only when neither the pipeline nor the global catalog
/// carries a row. The write path uses this so the persisted deal probability
/// matches the number the preview showed.
pub(crate) fn stage_probability_for(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    stage: &str,
    pipeline_id: Option<Uuid>,
) -> i32 {
    match load_stage_catalog(conn, branch_id) {
        Ok(catalog) => catalog.probability_for(stage, pipeline_id),
        Err(error) => {
            log::warn!("XRM stage catalogue failed for probability lookup: {error}");
            stage_probability(stage)
        }
    }
}

fn is_default_stage(stage: &str) -> bool {
    crate::stages::DEFAULT_STAGES
        .iter()
        .any(|(name, _, _)| name.eq_ignore_ascii_case(stage))
}

pub(crate) fn required_fields_for(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    stage: &str,
    pipeline_id: Option<Uuid>,
) -> Vec<String> {
    let Some(pipeline_id) = pipeline_id else {
        return Vec::new();
    };
    match stage_row(conn, branch_id, stage, Some(pipeline_id)) {
        Some(row) => row
            .required_fields
            .as_array()
            .map(|fields| {
                fields
                    .iter()
                    .filter_map(|value| value.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        None => Vec::new(),
    }
}

fn contact_for(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    contact_id: Option<Uuid>,
) -> Option<StagePreviewContact> {
    let contact_id = contact_id?;
    let row: Option<(Option<String>, Option<String>, Option<String>)> = xrm_contacts::table
        .filter(xrm_contacts::branch_id.eq(branch_id))
        .filter(xrm_contacts::id.eq(contact_id))
        .select((
            xrm_contacts::first_name,
            xrm_contacts::last_name,
            xrm_contacts::email,
        ))
        .first(conn)
        .ok();
    let (first, last, email) = row?;
    let name = [first, last]
        .into_iter()
        .flatten()
        .map(|part| part.trim().to_string())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let name = if name.is_empty() {
        email.clone().unwrap_or_default()
    } else {
        name
    };
    Some(StagePreviewContact { name, email })
}

/// `GET /api/xrm/leads/:id/stage-preview?stage=` — value, probability,
/// expected close and the weighted forecast delta of a pending move.
pub async fn preview_lead_stage(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Query(query): Query<StagePreviewQuery>,
) -> Result<Json<StagePreview>, (StatusCode, String)> {
    let to_stage = query.stage.trim().to_string();
    if to_stage.is_empty() || to_stage.len() > 60 {
        return Err((
            StatusCode::BAD_REQUEST,
            "stage must be 1..60 chars".to_string(),
        ));
    }

    let mut conn = state
        .db_pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| state.get_bot_context());

    let lead: crate::models::XrmDeal = xrm_deals::table
        .filter(xrm_deals::id.eq(id))
        .filter(xrm_deals::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Lead not found".to_string()))?;

    let from_stage = lead.stage.clone().unwrap_or_else(|| "new".to_string());
    let pipeline_id = pipeline_id_for_branch(
        &mut conn,
        branch_id,
        lead.custom_fields.as_ref(),
        lead.category_slug.as_deref(),
    );
    let catalog = match load_stage_catalog(&mut conn, branch_id) {
        Ok(catalog) => catalog,
        Err(error) => {
            log::warn!("XRM stage catalogue failed for preview: {error}");
            StageCatalog::default()
        }
    };
    let has_stage =
        catalog.has_definition(&to_stage, pipeline_id) || is_default_stage(&to_stage);
    if !has_stage {
        return Err((StatusCode::NOT_FOUND, "Stage not found".to_string()));
    }

    let probability_after =
        stage_probability_for(&mut conn, branch_id, &to_stage, pipeline_id);
    let probability_before = lead
        .probability
        .unwrap_or_else(|| stage_probability_for(&mut conn, branch_id, &from_stage, pipeline_id));
    let value = lead.value.unwrap_or(0.0);
    let deal_open =
        lead.closed_at.is_none() && !catalog.is_terminal_for(&from_stage, pipeline_id);
    let weighted_before = if deal_open {
        value * f64::from(probability_before) / 100.0
    } else {
        0.0
    };
    // A terminal target leaves the open pipeline on commit, so its open
    // forecast contribution is zero while the deal keeps its win probability.
    let weighted_after = if catalog.is_terminal_for(&to_stage, pipeline_id) {
        0.0
    } else {
        value * f64::from(probability_after) / 100.0
    };

    let required_fields = required_fields_for(&mut conn, branch_id, &to_stage, pipeline_id);
    let stored = lead.custom_fields.as_ref().and_then(|value| value.as_object());
    let missing_fields: Vec<String> = required_fields
        .iter()
        .filter(|key| stored.map(|map| !map.contains_key(*key)).unwrap_or(true))
        .cloned()
        .collect();

    let account = lead.account_id.and_then(|account_id| {
        xrm_accounts::table
            .filter(xrm_accounts::branch_id.eq(branch_id))
            .filter(xrm_accounts::id.eq(account_id))
            .select(xrm_accounts::name)
            .first::<String>(&mut conn)
            .ok()
    });
    let contact = contact_for(&mut conn, branch_id, lead.contact_id);
    let same_stage = from_stage.eq_ignore_ascii_case(&to_stage);
    let title = lead
        .title
        .clone()
        .or_else(|| lead.name.clone())
        .filter(|title| !title.trim().is_empty())
        .unwrap_or_else(|| "Deal".to_string());

    Ok(Json(StagePreview {
        deal_id: lead.id,
        title,
        from_stage,
        to_stage,
        value,
        currency: lead.currency.unwrap_or_else(|| "USD".to_string()),
        probability_before,
        probability_after,
        expected_close: lead
            .expected_close_date
            .map(|date| date.format("%Y-%m-%d").to_string()),
        weighted_before,
        weighted_after,
        weighted_delta: weighted_after - weighted_before,
        required_fields,
        missing_fields: missing_fields.clone(),
        account,
        contact,
        same_stage,
        can_move: !same_stage && missing_fields.is_empty(),
    }))
}
