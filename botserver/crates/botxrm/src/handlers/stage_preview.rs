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

use crate::handlers::stage_transition::TerminalKind;
use crate::models::stage_probability;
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

/// A pipeline switch changes the meaning of the persisted stage probability.
/// Callers use this to refresh an unchanged stage when a record is moved to a
/// different pipeline without making the user submit a second stage update.
pub(crate) fn pipeline_changed(before: Option<Uuid>, after: Option<Uuid>) -> bool {
    before != after
}

#[derive(Debug, Clone)]
struct StageDefinition {
    branch_id: Uuid,
    pipeline_id: Option<Uuid>,
    name: String,
    probability: i32,
    is_won: bool,
    is_lost: bool,
    required_fields: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StageTarget {
    pub probability: i32,
    pub required_fields: Vec<String>,
    pub terminal_kind: Option<TerminalKind>,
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
    let stage_rows: Vec<(Uuid, Option<Uuid>, String, i32, bool, bool, serde_json::Value)> =
        xrm_pipeline_stages::table
            .filter(
                xrm_pipeline_stages::branch_id
                    .eq(branch_id)
                    .or(xrm_pipeline_stages::branch_id.eq(Uuid::nil())),
            )
            .select((
                xrm_pipeline_stages::branch_id,
                xrm_pipeline_stages::pipeline_id,
                xrm_pipeline_stages::name,
                xrm_pipeline_stages::probability,
                xrm_pipeline_stages::is_won,
                xrm_pipeline_stages::is_lost,
                xrm_pipeline_stages::required_fields,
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
    let stages = stage_rows.into_iter().map(|(branch_id, pipeline_id, name, probability, is_won, is_lost, required_fields)| {
        StageDefinition {
            branch_id, pipeline_id, name, probability, is_won, is_lost,
            required_fields: required_fields.as_array().map(|fields| {
                fields.iter().filter_map(|value| value.as_str().map(str::to_string)).collect()
            }).unwrap_or_default(),
        }
    }).collect();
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
        let matches = |row: &StageDefinition, pipeline: Option<Uuid>| {
            row.pipeline_id == pipeline && row.name.eq_ignore_ascii_case(stage)
        };
        let branch_row = |pipeline: Option<Uuid>| {
            self.stages
                .iter()
                .find(|row| row.branch_id != Uuid::nil() && matches(*row, pipeline))
        };
        let global_row = |pipeline: Option<Uuid>| {
            self.stages
                .iter()
                .find(|row| row.branch_id == Uuid::nil() && matches(*row, pipeline))
        };

        if pipeline_id.is_some() {
            branch_row(pipeline_id).or_else(|| global_row(pipeline_id))
        } else {
            branch_row(None).or_else(|| global_row(None))
        }
    }

    pub(crate) fn has_definition(&self, stage: &str, pipeline_id: Option<Uuid>) -> bool {
        self.definition_for(stage, pipeline_id).is_some()
    }

    pub(crate) fn required_fields_for(
        &self,
        stage: &str,
        pipeline_id: Option<Uuid>,
    ) -> Vec<String> {
        self.definition_for(stage, pipeline_id)
            .map(|row| row.required_fields.clone())
            .unwrap_or_default()
    }

    pub(crate) fn probability_for(&self, stage: &str, pipeline_id: Option<Uuid>) -> i32 {
        self.definition_for(stage, pipeline_id)
            .map(|row| {
                if row.is_won {
                    100
                } else if row.is_lost {
                    0
                } else {
                    row.probability
                }
            })
            .unwrap_or_else(|| stage_probability(stage))
    }

    pub(crate) fn is_terminal_for(&self, stage: &str, pipeline_id: Option<Uuid>) -> bool {
        self.terminal_kind_for(stage, pipeline_id).is_some()
    }

    pub(crate) fn terminal_kind_for(
        &self,
        stage: &str,
        pipeline_id: Option<Uuid>,
    ) -> Option<TerminalKind> {
        match self.definition_for(stage, pipeline_id) {
            Some(row) if row.is_won => Some(TerminalKind::Won),
            Some(row) if row.is_lost => Some(TerminalKind::Lost),
            Some(_) | None => crate::handlers::stage_transition::terminal_kind(stage),
        }
    }

    pub(crate) fn target_for(
        &self,
        stage: &str,
        pipeline_id: Option<Uuid>,
    ) -> Result<StageTarget, (StatusCode, String)> {
        validate_stage_target(stage, self, pipeline_id)?;
        Ok(StageTarget {
            probability: self.probability_for(stage, pipeline_id),
            required_fields: self.required_fields_for(stage, pipeline_id),
            terminal_kind: self.terminal_kind_for(stage, pipeline_id),
        })
    }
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

pub(crate) fn is_default_stage(stage: &str) -> bool {
    // Opportunity creation defaults to "qualification", while the board
    // seeds "qualified". Both spellings are part of the public XRM model.
    crate::models::is_opportunity_stage(Some(stage))
        || crate::stages::DEFAULT_STAGES
            .iter()
            .any(|(name, _, _)| name.eq_ignore_ascii_case(stage))
}

/// Shared target validation for preview and write. Both endpoints must accept
/// the same stage names for the deal's branch pipeline (including built-in
/// defaults) so an unknown stage can never mutate a deal when preview would
/// refuse it (#4404).
pub(crate) fn validate_stage_target(
    stage: &str,
    catalog: &StageCatalog,
    pipeline_id: Option<Uuid>,
) -> Result<(), (StatusCode, String)> {
    if stage.is_empty() || stage.len() > 60 {
        return Err((
            StatusCode::BAD_REQUEST,
            "stage must be 1..60 chars".to_string(),
        ));
    }
    if catalog.has_definition(stage, pipeline_id) || is_default_stage(stage) {
        Ok(())
    } else {
        Err((StatusCode::NOT_FOUND, "Stage not found".to_string()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct PreviewWeights {
    before: f64,
    after: f64,
}

fn preview_weights(
    value: f64,
    probability_before: i32,
    probability_after: i32,
    deal_open: bool,
    target_terminal: bool,
) -> PreviewWeights {
    let before = if deal_open {
        value * f64::from(probability_before) / 100.0
    } else {
        0.0
    };
    let after = if target_terminal {
        0.0
    } else {
        value * f64::from(probability_after) / 100.0
    };
    PreviewWeights { before, after }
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
    validate_stage_target(&to_stage, &catalog, pipeline_id)?;
    let target = catalog.target_for(&to_stage, pipeline_id)?;
    let probability_after = target.probability;
    let probability_before = lead
        .probability
        .unwrap_or_else(|| catalog.probability_for(&from_stage, pipeline_id));
    let value = lead.value.unwrap_or(0.0);
    let deal_open =
        lead.closed_at.is_none() && !catalog.is_terminal_for(&from_stage, pipeline_id);
    // A terminal target leaves the open pipeline on commit, so its open
    // forecast contribution is zero while the deal keeps its win probability.
    let weights = preview_weights(
        value,
        probability_before,
        probability_after,
        deal_open,
        target.terminal_kind.is_some(),
    );

    let required_fields = target.required_fields;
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
        weighted_before: weights.before,
        weighted_after: weights.after,
        weighted_delta: weights.after - weights.before,
        required_fields,
        missing_fields: missing_fields.clone(),
        account,
        contact,
        same_stage,
        can_move: !same_stage && missing_fields.is_empty(),
    }))
}


#[cfg(test)]
mod stage_target_validation_tests {
    use super::*;

    fn catalog() -> StageCatalog {
        StageCatalog {
            stages: vec![
                StageDefinition {
                    branch_id: Uuid::nil(),
                    pipeline_id: None,
                    name: "Proposal".to_string(),
                    probability: 20,
                    is_won: false,
                    is_lost: false,
                    required_fields: vec![],
                },
                StageDefinition {
                    branch_id: Uuid::nil(),
                    pipeline_id: Some(Uuid::nil()),
                    name: "Qualified".to_string(),
                    probability: 50,
                    is_won: false,
                    is_lost: false,
                    required_fields: vec![],
                },
            ],
            category_pipelines: HashMap::new(),
        }
    }

    #[test]
    fn unknown_stage_is_rejected_for_write_preview_parity() {
        let cat = catalog();
        assert_eq!(
            validate_stage_target("__no_such_stage__", &cat, None),
            Err((StatusCode::NOT_FOUND, "Stage not found".to_string()))
        );
    }

    #[test]
    fn opportunity_stage_target_rejects_unknown_stage_and_uses_catalog_weight() {
        let cat = catalog();
        assert_eq!(
            cat.target_for("__no_such_stage__", None),
            Err((StatusCode::NOT_FOUND, "Stage not found".to_string()))
        );
        assert_eq!(
            cat.target_for("proposal", None).unwrap().probability,
            20
        );
    }

    #[test]
    fn empty_or_long_stage_is_bad_request() {
        let cat = catalog();
        assert_eq!(
            validate_stage_target("", &cat, None),
            Err((StatusCode::BAD_REQUEST, "stage must be 1..60 chars".to_string()))
        );
        let long = "x".repeat(61);
        assert_eq!(
            validate_stage_target(&long, &cat, None),
            Err((StatusCode::BAD_REQUEST, "stage must be 1..60 chars".to_string()))
        );
    }

    #[test]
    fn default_opportunity_stage_works_without_seeded_rows() {
        let catalog = StageCatalog::default();
        for stage in ["qualification", "qualified"] {
            let target = catalog.target_for(stage, None).unwrap();
            assert_eq!(target.probability, 25);
            assert_eq!(target.terminal_kind, None);
        }
    }

    #[test]
    fn builtin_and_pipeline_stages_are_accepted_in_their_scope() {
        let cat = catalog();
        assert!(validate_stage_target("qualified", &cat, Some(Uuid::nil())).is_ok());
        assert!(validate_stage_target("won", &cat, None).is_ok());
        assert!(validate_stage_target("proposal", &cat, None).is_ok());
    }

    #[test]
    fn changing_pipeline_context_requires_reweighting_the_current_stage() {
        assert!(!pipeline_changed(None, None));
        assert!(!pipeline_changed(Some(Uuid::nil()), Some(Uuid::nil())));
        assert!(pipeline_changed(None, Some(Uuid::nil())));
        assert!(pipeline_changed(Some(Uuid::nil()), Some(Uuid::new_v4())));
    }

    #[test]
    fn branch_stage_overrides_global_pipeline_stage() {
        let branch_id = Uuid::new_v4();
        let pipeline_id = Uuid::new_v4();
        let catalog = StageCatalog {
            stages: vec![
                StageDefinition {
                    branch_id: Uuid::nil(),
                    pipeline_id: Some(pipeline_id),
                    name: "proposal".to_string(),
                    probability: 20,
                    is_won: false,
                    is_lost: false,
                    required_fields: vec![],
                },
                StageDefinition {
                    branch_id,
                    pipeline_id: Some(pipeline_id),
                    name: "Proposal".to_string(),
                    probability: 70,
                    is_won: false,
                    is_lost: false,
                    required_fields: vec![],
                },
            ],
            category_pipelines: HashMap::new(),
        };

        assert_eq!(catalog.probability_for("proposal", Some(pipeline_id)), 70);
    }

    #[test]
    fn global_pipeline_stage_is_used_when_branch_has_no_override() {
        let pipeline_id = Uuid::new_v4();
        let catalog = StageCatalog {
            stages: vec![StageDefinition {
                branch_id: Uuid::nil(),
                pipeline_id: Some(pipeline_id),
                name: "proposal".to_string(),
                probability: 20,
                is_won: false,
                is_lost: false,
                required_fields: vec![],
            }],
            category_pipelines: HashMap::new(),
        };

        assert_eq!(catalog.probability_for("proposal", Some(pipeline_id)), 20);
    }

    #[test]
    fn pipeline_specific_stage_names_do_not_share_weights() {
        let first = Uuid::new_v4();
        let second = Uuid::new_v4();
        let catalog = StageCatalog {
            stages: vec![
                StageDefinition {
                    branch_id: Uuid::nil(),
                    pipeline_id: Some(first),
                    name: "Proposal".to_string(),
                    probability: 20,
                    is_won: false,
                    is_lost: false,
                    required_fields: vec![],
                },
                StageDefinition {
                    branch_id: Uuid::nil(),
                    pipeline_id: Some(second),
                    name: "Proposal".to_string(),
                    probability: 70,
                    is_won: false,
                    is_lost: false,
                    required_fields: vec![],
                },
            ],
            category_pipelines: HashMap::new(),
        };

        assert_eq!(catalog.target_for("proposal", Some(first)).unwrap().probability, 20);
        assert_eq!(catalog.target_for("proposal", Some(second)).unwrap().probability, 70);
    }

    #[test]
    fn branch_stage_required_fields_are_preserved_without_pipeline_id() {
        let branch_id = Uuid::new_v4();
        let catalog = StageCatalog {
            stages: vec![StageDefinition {
                branch_id,
                pipeline_id: None,
                name: "Proposal".to_string(),
                probability: 20,
                is_won: false,
                is_lost: false,
                required_fields: vec!["budget".to_string()],
            }],
            category_pipelines: HashMap::new(),
        };

        let target = catalog.target_for("proposal", None).unwrap();
        assert_eq!(target.required_fields, vec!["budget".to_string()]);
    }

    #[test]
    fn preview_weights_match_the_move_delta_and_terminal_rule() {
        let weights = preview_weights(1_000.0, 20, 50, true, false);
        assert_eq!(weights.before, 200.0);
        assert_eq!(weights.after, 500.0);
        assert_eq!(weights.after - weights.before, 300.0);

        let closed = preview_weights(1_000.0, 50, 100, true, true);
        assert_eq!(closed.before, 500.0);
        assert_eq!(closed.after, 0.0);

        let already_closed = preview_weights(1_000.0, 100, 50, false, false);
        assert_eq!(already_closed.before, 0.0);
        assert_eq!(already_closed.after, 500.0);
    }

    #[test]
    fn custom_terminal_probability_matches_the_transition_contract() {
        let pipeline_id = Uuid::new_v4();
        let catalog = StageCatalog {
            stages: vec![
                StageDefinition {
                    branch_id: Uuid::nil(),
                    pipeline_id: Some(pipeline_id),
                    name: "closed-won".to_string(),
                    probability: 80,
                    is_won: true,
                    is_lost: false,
                    required_fields: vec![],
                },
                StageDefinition {
                    branch_id: Uuid::nil(),
                    pipeline_id: Some(pipeline_id),
                    name: "closed-lost".to_string(),
                    probability: 10,
                    is_won: false,
                    is_lost: true,
                    required_fields: vec![],
                },
            ],
            category_pipelines: HashMap::new(),
        };

        assert_eq!(catalog.probability_for("closed-won", Some(pipeline_id)), 100);
        assert_eq!(catalog.probability_for("closed-lost", Some(pipeline_id)), 0);
    }
}
