//! Read-only workspace endpoints (#3096): the strategy picker's options,
//! language detection, the draft list, one draft, its versions, the glossaries
//! and the caller's budget.

use axum::extract::{Path, Query, State};
use axum::response::Json;
use axum::Extension;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

use botcore::shared::state::AppState;

use super::{internal, not_found, owner_key, unauthorized, ApiError};
use crate::main_module::translation::budget;
use crate::main_module::translation::detect;
use crate::main_module::translation::sanitize;
use crate::main_module::translation::store;
use crate::main_module::translation::store_glossary;
use crate::main_module::translation::store_spend;
use crate::main_module::translation::store_versions;
use crate::main_module::translation::strategy;
use crate::main_module::translation::types::BudgetReport;
use crate::security::auth::AuthenticatedUser;

/// `GET /api/translation/strategies` — the picker options and the target
/// languages, in plain language and without a model id anywhere.
pub async fn strategies() -> Json<Value> {
    let languages: Vec<Value> = detect::catalog()
        .into_iter()
        .map(|(id, label)| json!({ "id": id, "label": label }))
        .collect();
    Json(json!({
        "strategies": strategy::Strategy::all(),
        "languages": languages,
    }))
}

#[derive(Debug, Deserialize)]
pub struct DetectBody {
    #[serde(default)]
    pub text: String,
}

/// `POST /api/translation/detect` — names the language of the text sent.
pub async fn detect_language(Json(body): Json<DetectBody>) -> Result<Json<Value>, ApiError> {
    let text = sanitize::sanitize_text(&body.text);
    let detected = detect::detect(&text);
    Ok(Json(json!({
        "language": detected.language,
        "label": detected.label,
        "confidence": detected.confidence,
        "matched": detected.matched,
    })))
}

#[derive(Debug, Deserialize)]
pub struct PageQuery {
    #[serde(default)]
    pub limit: Option<i64>,
}

/// `GET /api/translation/jobs` — the caller's drafts.
pub async fn list_drafts(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(query): Query<PageQuery>,
) -> Result<Json<Value>, ApiError> {
    let owner = owner_key(&user).ok_or_else(unauthorized)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| internal(error, "translation draft list: pool"))?;
    let drafts = store::list_drafts(&mut conn, &owner, query.limit.unwrap_or(50))
        .map_err(|error| internal(error, "translation draft list"))?;
    Ok(Json(json!({ "drafts": drafts })))
}

/// `GET /api/translation/jobs/:job_id` — one draft with its segments.
pub async fn get_draft(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let owner = owner_key(&user).ok_or_else(unauthorized)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| internal(error, "translation draft read: pool"))?;
    let draft = store::load_draft(&mut conn, &owner, &job_id)
        .map_err(|error| internal(error, "translation draft read"))?;
    match draft {
        Some(mut draft) => {
            store::annotate_draft(&mut conn, &owner, &mut draft, &[]);
            Ok(Json(json!({ "draft": draft })))
        }
        None => Err(not_found()),
    }
}

/// `GET /api/translation/jobs/:job_id/versions` — the approved snapshots.
pub async fn list_versions(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let owner = owner_key(&user).ok_or_else(unauthorized)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| internal(error, "translation versions: pool"))?;
    let owned = store::load_draft(&mut conn, &owner, &job_id)
        .map_err(|error| internal(error, "translation versions: draft read"))?;
    if owned.is_none() {
        return Err(not_found());
    }
    let versions = store_versions::list_versions(&mut conn, &job_id)
        .map_err(|error| internal(error, "translation versions"))?;
    Ok(Json(json!({ "versions": versions })))
}

/// `GET /api/translation/jobs/:job_id/versions/:version` — one approved
/// snapshot with its segments, so a reviewer can read what was approved.
pub async fn get_version(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((job_id, version)): Path<(String, i32)>,
) -> Result<Json<Value>, ApiError> {
    let owner = owner_key(&user).ok_or_else(unauthorized)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| internal(error, "translation version read: pool"))?;
    let Some(owned) = store::load_draft(&mut conn, &owner, &job_id)
        .map_err(|error| internal(error, "translation version read: draft read"))?
    else {
        return Err(not_found());
    };
    let detail = store_versions::load_version_detail(&mut conn, &owner, &job_id, version)
        .map_err(|error| internal(error, "translation version read"))?;
    match detail {
        Some(mut detail) => {
            store::annotate_segments(
                &mut conn,
                &owner,
                &owned.glossary_ids,
                &mut detail.segments,
                &[],
            );
            Ok(Json(json!({ "version": detail })))
        }
        None => Err(not_found()),
    }
}

/// `GET /api/translation/glossaries` — the caller's glossaries and terms.
pub async fn list_glossaries(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<Value>, ApiError> {
    let owner = owner_key(&user).ok_or_else(unauthorized)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| internal(error, "translation glossaries: pool"))?;
    let glossaries = store_glossary::load_glossaries(&mut conn, &owner)
        .map_err(|error| internal(error, "translation glossaries"))?;
    Ok(Json(json!({ "glossaries": glossaries })))
}

/// `GET /api/translation/budget` — the caller's cap, today's spend and what is
/// left, so the workspace shows the budget instead of hiding it.
pub async fn budget(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<Value>, ApiError> {
    let owner = owner_key(&user).ok_or_else(unauthorized)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| internal(error, "translation budget: pool"))?;
    let spent = store_spend::spend_today(&mut conn, &owner)
        .map_err(|error| internal(error, "translation budget: spend"))?;
    let cap = budget::cap_from_env();
    let report = BudgetReport {
        cap_micro: cap,
        spent_micro: spent,
        remaining_micro: if cap == 0 {
            0
        } else {
            cap.saturating_sub(spent)
        },
        cap_reached: cap > 0 && spent >= cap,
    };
    Ok(Json(json!({ "budget": report })))
}
