//! Writing endpoints for the translation workspace (#3096): creating a draft
//! from a document or a chat turn, translating it, editing one segment,
//! approving the result into a version and restoring an older version.
//!
//! Every write is scoped to the caller, charges its cost to the caller's budget
//! and answers a sanitized error when the model or the database refuses.

use axum::extract::{Path, State};
use axum::response::Json;
use axum::Extension;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use botcore::shared::state::AppState;

use super::{
    bad_request, budget_exhausted, internal, model_failed, not_found, owner_key,
    provider_unavailable, unauthorized, ApiError,
};
use crate::main_module::translation::budget;
use crate::main_module::translation::detect;
use crate::main_module::translation::engine;
use crate::main_module::translation::glossary;
use crate::main_module::translation::sanitize;
use crate::main_module::translation::segments;
use crate::main_module::translation::store;
use crate::main_module::translation::store_glossary;
use crate::main_module::translation::store_spend;
use crate::main_module::translation::store_versions;
use crate::main_module::translation::strategy;
use crate::main_module::translation::types::{
    status, MAX_SEGMENTS, MAX_SOURCE_CHARS, MAX_TITLE_CHARS,
};
use crate::security::auth::AuthenticatedUser;

/// How a draft is created: a document body, a chat turn, or both.
#[derive(Debug, Deserialize)]
pub struct CreateDraftBody {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub source_language: Option<String>,
    #[serde(default)]
    pub target_language: Option<String>,
    #[serde(default)]
    pub strategy: Option<String>,
    #[serde(default)]
    pub bot_id: Option<Uuid>,
    #[serde(default)]
    pub session_id: Option<Uuid>,
    #[serde(default)]
    pub glossary_ids: Vec<String>,
    /// Terminology for this request only; nothing is written to a glossary.
    #[serde(default)]
    pub overrides: Vec<glossary::GlossaryTerm>,
    /// Per-run cost cap in micro-USD, stricter than the deployment default.
    #[serde(default)]
    pub max_cost_micro: Option<i64>,
}

/// `POST /api/translation/jobs` — turn a document or a chat turn into a
/// segmented draft.
pub async fn create_draft(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(body): Json<CreateDraftBody>,
) -> Result<Json<Value>, ApiError> {
    let owner = owner_key(&user).ok_or_else(unauthorized)?;
    let text = sanitize::sanitize_text(&body.text);
    if sanitize::is_blank(&text) {
        return Err(bad_request(
            "translation_empty_source",
            "The text to translate is empty",
        ));
    }
    if text.chars().count() > MAX_SOURCE_CHARS {
        return Err(bad_request(
            "translation_source_too_long",
            "The text to translate is too long",
        ));
    }
    let chosen = match body.strategy.as_deref() {
        Some(label) => strategy::Strategy::from_label(label).ok_or_else(|| {
            bad_request(
                "translation_unknown_strategy",
                "This translation strategy does not exist",
            )
        })?,
        None => strategy::Strategy::default(),
    };
    let detected = detect::detect(&text);
    let source_language = body
        .source_language
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(detected.language.as_str())
        .to_string();
    let target_language = body
        .target_language
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or("en")
        .to_string();
    let slices: Vec<String> = segments::split(&text);
    if slices.len() > MAX_SEGMENTS {
        return Err(bad_request(
            "translation_too_many_segments",
            "The text splits into too many segments to review",
        ));
    }
    let bot_id = body.bot_id.unwrap_or_else(Uuid::nil).to_string();
    let title = if body.title.trim().is_empty() {
        let head: String = text.chars().take(60).collect();
        head.trim().to_string()
    } else {
        body.title.chars().take(MAX_TITLE_CHARS).collect()
    };
    let mut conn = state
        .conn
        .get()
        .map_err(|error| internal(error, "translation draft create: pool"))?;
    // The glossary selection is validated here, so a draft can never reference a
    // glossary the caller does not own.
    let owned = store_glossary::count_owned(&mut conn, &owner, &body.glossary_ids)
        .map_err(|error| internal(error, "translation draft create: glossary"))?;
    if owned != body.glossary_ids.len() {
        return Err(bad_request(
            "translation_glossary_not_found",
            "One of the selected glossaries does not exist",
        ));
    }
    let new = store::NewDraft {
        owner_id: owner,
        bot_id,
        title,
        source_language,
        target_language,
        strategy: chosen,
        glossary_ids: body.glossary_ids,
    };
    let job_id = store::insert_draft(&mut conn, &new, &slices)
        .map_err(|error| internal(error, "translation draft create"))?;
    let draft = store::load_draft(&mut conn, &new.owner_id, &job_id)
        .map_err(|error| internal(error, "translation draft create: read back"))?;
    match draft {
        Some(draft) => Ok(Json(json!({
            "draft": draft,
            "detected": {
                "language": detected.language,
                "label": detected.label,
                "confidence": detected.confidence,
            },
        }))),
        None => Err(not_found()),
    }
}

/// One translation run.
#[derive(Debug, Deserialize)]
pub struct TranslateBody {
    #[serde(default)]
    pub overrides: Vec<glossary::GlossaryTerm>,
    #[serde(default)]
    pub session_id: Option<Uuid>,
    #[serde(default)]
    pub max_cost_micro: Option<i64>,
}

/// `POST /api/translation/jobs/:job_id/translate` — translate every segment
/// still waiting, charging the run against the caller's budget.
pub async fn translate_draft(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<String>,
    Json(body): Json<TranslateBody>,
) -> Result<Json<Value>, ApiError> {
    let owner = owner_key(&user).ok_or_else(unauthorized)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| internal(error, "translation run: pool"))?;
    let draft = store::load_draft(&mut conn, &owner, &job_id)
        .map_err(|error| internal(error, "translation run: draft read"))?;
    let Some(draft) = draft else {
        return Err(not_found());
    };
    let pending = store::load_pending(&mut conn, &owner, &job_id)
        .map_err(|error| internal(error, "translation run: segments"))?;
    if pending.is_empty() {
        return Ok(Json(json!({
            "draft": draft,
            "cost_micro": 0,
            "latency_ms": 0,
            "glossary_applied": [],
            "glossary_misses": [],
            "translated": 0,
        })));
    }
    let terms =
        store_glossary::load_job_terms(&mut conn, &owner, &draft.glossary_ids, &body.overrides)
            .map_err(|error| internal(error, "translation run: glossary"))?;
    let plan = engine::Plan {
        job_id: draft.id.clone(),
        owner_id: owner.clone(),
        bot_id: Uuid::parse_str(&draft.bot_id).unwrap_or_else(|_| Uuid::nil()),
        user_id: user.user_id,
        session_id: body.session_id.unwrap_or_else(Uuid::nil),
        source_language: draft.source_language.clone(),
        target_language: draft.target_language.clone(),
        strategy: draft.strategy,
        terms,
    };
    let pricing = budget::Pricing::from_env();
    let cap = budget::cap_for(body.max_cost_micro.unwrap_or(0), budget::cap_from_env());
    let mut ledger = budget::CostLedger::new(cap);
    let report = match engine::translate(&state, &plan, &pending, &mut ledger, &pricing).await {
        Ok(report) => report,
        Err(error) => return Err(run_error(error)),
    };
    let mut applied: Vec<String> = Vec::new();
    let mut misses: Vec<String> = Vec::new();
    for segment in &report.segments {
        store::save_translation(&mut conn, &job_id, segment)
            .map_err(|error| internal(error, "translation run: save"))?;
        for term in &segment.glossary_hits {
            if !applied.contains(term) {
                applied.push(term.clone());
            }
        }
        for term in &segment.glossary_misses {
            if !misses.contains(term) {
                misses.push(term.clone());
            }
        }
    }
    store::add_job_cost(&mut conn, &job_id, report.cost_micro)
        .map_err(|error| internal(error, "translation run: cost"))?;
    store_spend::charge_spend(&mut conn, &owner, report.cost_micro)
        .map_err(|error| internal(error, "translation run: budget"))?;
    let draft = store::load_draft(&mut conn, &owner, &job_id)
        .map_err(|error| internal(error, "translation run: read back"))?
        .ok_or_else(not_found)?;
    Ok(Json(json!({
        "draft": draft,
        "cost_micro": report.cost_micro,
        "latency_ms": report.latency_ms,
        "glossary_applied": applied,
        "glossary_misses": misses,
        "translated": report.segments.len(),
    })))
}

/// One segment edit.
#[derive(Debug, Deserialize)]
pub struct EditSegmentBody {
    #[serde(default)]
    pub target: String,
}

/// `PATCH /api/translation/segments/:segment_id` — save a reviewer's edit. The
/// glossary pass runs on the edited text, so a term cannot be dropped by hand.
pub async fn edit_segment(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(segment_id): Path<String>,
    Json(body): Json<EditSegmentBody>,
) -> Result<Json<Value>, ApiError> {
    let owner = owner_key(&user).ok_or_else(unauthorized)?;
    let target = sanitize::sanitize_text(&body.target);
    let mut conn = state
        .conn
        .get()
        .map_err(|error| internal(error, "translation edit: pool"))?;
    let job = store::segment_job(&mut conn, &owner, &segment_id)
        .map_err(|error| internal(error, "translation edit: draft read"))?;
    let Some(job) = job else {
        return Err(not_found());
    };
    let terms = store_glossary::load_job_terms(&mut conn, &owner, &job.glossary_ids, &[])
        .map_err(|error| internal(error, "translation edit: glossary"))?;
    let source = job.source.clone();
    let (enforced, report) = glossary::enforce(&source, &target, &terms);
    store::save_edit(&mut conn, &owner, &segment_id, &enforced, &report.applied)
        .map_err(|error| internal(error, "translation edit: save"))?;
    let draft = store::load_draft(&mut conn, &owner, &job.job_id)
        .map_err(|error| internal(error, "translation edit: read back"))?;
    match draft {
        Some(draft) => Ok(Json(json!({
            "segment": {
                "id": segment_id,
                "target": enforced,
                "status": status::EDITED,
                "glossary_hits": report.applied,
                "glossary_misses": report.misses,
            },
            "draft": draft,
        }))),
        None => Err(not_found()),
    }
}

/// One approval.
#[derive(Debug, Deserialize)]
pub struct ApproveBody {
    #[serde(default)]
    pub note: String,
}

/// `POST /api/translation/jobs/:job_id/approve` — snapshot the draft into a
/// numbered version. Earlier versions are untouched and stay restorable.
pub async fn approve_draft(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<String>,
    Json(body): Json<ApproveBody>,
) -> Result<Json<Value>, ApiError> {
    let owner = owner_key(&user).ok_or_else(unauthorized)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| internal(error, "translation approve: pool"))?;
    let note: String = body.note.chars().take(MAX_TITLE_CHARS).collect();
    let version = store_versions::approve(&mut conn, &owner, &job_id, &note, None)
        .map_err(|error| internal(error, "translation approve"))?;
    let draft = store::load_draft(&mut conn, &owner, &job_id)
        .map_err(|error| internal(error, "translation approve: read back"))?;
    match draft {
        Some(draft) => Ok(Json(json!({ "version": version, "draft": draft }))),
        None => Err(not_found()),
    }
}

/// `POST /api/translation/jobs/:job_id/versions/:version/restore` — load an
/// earlier version back into the workspace, as a new version of its own.
pub async fn restore_version(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((job_id, version)): Path<(String, i32)>,
) -> Result<Json<Value>, ApiError> {
    let owner = owner_key(&user).ok_or_else(unauthorized)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| internal(error, "translation restore: pool"))?;
    let restored = store_versions::restore(&mut conn, &owner, &job_id, version)
        .map_err(|error| internal(error, "translation restore"))?;
    let draft = store::load_draft(&mut conn, &owner, &job_id)
        .map_err(|error| internal(error, "translation restore: read back"))?;
    match draft {
        Some(draft) => Ok(Json(json!({ "version": restored, "draft": draft }))),
        None => Err(not_found()),
    }
}

/// Maps an engine failure to the response the client receives.
fn run_error(error: engine::EngineError) -> ApiError {
    match error {
        engine::EngineError::NoProvider => provider_unavailable(),
        engine::EngineError::Model => model_failed(),
        engine::EngineError::Budget {
            cap_micro,
            spent_micro,
        } => budget_exhausted(cap_micro, spent_micro),
    }
}
