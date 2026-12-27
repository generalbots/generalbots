//! Writing endpoints for the translation workspace (#3096): starting a job,
//! editing one segment, approving the result into a version and restoring an
//! older version.
//!
//! A start is idempotent: the request is fingerprinted (owner, text, target,
//! mode and terminology), so sending it twice answers the job the first call
//! created instead of translating — and charging — a second time. The typed
//! refusals of a start live in `job`; the run itself lives in `handlers::run`.

use axum::extract::{Path, State};
use axum::response::Json;
use axum::Extension;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use botcore::shared::state::AppState;

use super::{internal, not_found, owner_key, refused, store_error, unauthorized, ApiError};
use crate::main_module::translation::detect;
use crate::main_module::translation::glossary;
use crate::main_module::translation::job;
use crate::main_module::translation::sanitize;
use crate::main_module::translation::segments;
use crate::main_module::translation::store;
use crate::main_module::translation::store_glossary;
use crate::main_module::translation::store_job;
use crate::main_module::translation::store_versions;
use crate::main_module::translation::strategy;
use crate::main_module::translation::types::{
    status, MAX_SEGMENTS, MAX_SOURCE_CHARS, MAX_TITLE_CHARS,
};
use crate::security::auth::AuthenticatedUser;

/// How a job is started: a document body, a chat turn, or both.
#[derive(Debug, Deserialize)]
pub struct StartBody {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub source_language: Option<String>,
    #[serde(default)]
    pub target_language: Option<String>,
    /// `fast` (default) or `faithful`; `faithful` needs terminology.
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub strategy: Option<String>,
    #[serde(default)]
    pub bot_id: Option<Uuid>,
    /// The bot whose LLM settings answer the run; the shell sends its name.
    #[serde(default)]
    pub bot_name: Option<String>,
    #[serde(default)]
    pub glossary_ids: Vec<String>,
    /// Terminology for this request only; nothing is written to a glossary.
    #[serde(default)]
    pub overrides: Vec<glossary::GlossaryTerm>,
    /// Per-run cost cap in micro-USD, stricter than the deployment default.
    #[serde(default)]
    pub max_cost_micro: Option<i64>,
}


/// The bot a draft belongs to when the caller did not name one.
///
/// A nil UUID used to be the answer, and it is not a bot: the LLM resolver then
/// looked up `llm-url`/`llm-key` for an id that owns nothing, fell back to the
/// deployment value and the provider answered 401 — proven live on #3096, where
/// `POST /jobs/:id/translate` failed as `translation_failed` while chat on the
/// same deployment worked. The active bot owns the Vault path.
async fn default_bot_id(state: &Arc<AppState>) -> Uuid {
    let pool = state.conn.clone();
    let looked_up = tokio::task::spawn_blocking(move || {
        use diesel::prelude::*;
        use diesel::sql_types::Uuid as SqlUuid;

        #[derive(diesel::QueryableByName)]
        struct BotRow {
            #[diesel(sql_type = SqlUuid)]
            id: Uuid,
        }

        let mut conn = pool.get().ok()?;
        diesel::sql_query("SELECT id FROM bots WHERE is_active = true ORDER BY created_at LIMIT 1")
            .get_result::<BotRow>(&mut conn)
            .ok()
            .map(|row| row.id)
    })
    .await;
    match looked_up {
        Ok(Some(id)) => id,
        Ok(None) => {
            log::warn!("translation: no active bot to own the draft");
            Uuid::nil()
        }
        Err(error) => {
            log::warn!("translation: default bot lookup failed: {error}");
            Uuid::nil()
        }
    }
}


/// The bot id for a name or slug, so a draft carries the identity whose Vault
/// path holds `llm-url`/`llm-key` instead of whichever bot happens to be oldest.
async fn lookup_bot_id(state: &Arc<AppState>, name: &str) -> Uuid {
    let pool = state.conn.clone();
    let name = name.to_string();
    let looked_up = tokio::task::spawn_blocking(move || {
        use diesel::prelude::*;
        use diesel::sql_types::{Text, Uuid as SqlUuid};

        #[derive(diesel::QueryableByName)]
        struct BotRow {
            #[diesel(sql_type = SqlUuid)]
            id: Uuid,
        }

        let mut conn = pool.get().ok()?;
        diesel::sql_query("SELECT id FROM bots WHERE name = $1 OR slug = $1 ORDER BY created_at LIMIT 1")
            .bind::<Text, _>(&name)
            .get_result::<BotRow>(&mut conn)
            .ok()
            .map(|row| row.id)
    })
    .await;
    match looked_up {
        Ok(Some(id)) => id,
        _ => default_bot_id(state).await,
    }
}

/// `POST /api/translation/jobs` — start a job: sanitize and segment the source,
/// detect its language, queue the run and answer the job a client polls.
pub async fn create_draft(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(body): Json<StartBody>,
) -> Result<Json<Value>, ApiError> {
    let owner = owner_key(&user).ok_or_else(unauthorized)?;
    let mode = job::JobMode::parse(body.mode.as_deref()).map_err(refused)?;
    let text = sanitize::sanitize_text(&body.text);
    if sanitize::is_blank(&text) {
        return Err(refused(job::Refusal::bad(
            job::reason::EMPTY_SOURCE,
            "The text to translate is empty",
        )));
    }
    if text.chars().count() > MAX_SOURCE_CHARS {
        return Err(refused(job::Refusal::bad(
            job::reason::SOURCE_TOO_LONG,
            "The text to translate is too long",
        )));
    }
    let target_language =
        job::validate_target(body.target_language.as_deref().unwrap_or("en")).map_err(refused)?;
    let chosen = match body.strategy.as_deref() {
        Some(label) => strategy::Strategy::from_label(label).ok_or_else(|| {
            refused(job::Refusal::bad(
                job::reason::UNKNOWN_STRATEGY,
                "This translation strategy does not exist",
            ))
        })?,
        None => mode.default_strategy(),
    };
    // A faithful run exists to protect terminology, so starting one without a
    // glossary would deliver something the caller did not ask for.
    let has_terms = !body.glossary_ids.is_empty() || !body.overrides.is_empty();
    if mode.requires_terms() && !has_terms {
        return Err(refused(job::Refusal::unsupported(
            job::reason::GLOSSARY_REQUIRED,
            "A faithful translation needs a glossary or at least one term",
            Vec::new(),
        )));
    }
    let detected = detect::detect(&text);
    let source_language = body
        .source_language
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(detected.language.as_str())
        .to_string();
    let slices: Vec<String> = segments::split(&text);
    if slices.len() > MAX_SEGMENTS {
        return Err(refused(job::Refusal::bad(
            job::reason::TOO_MANY_SEGMENTS,
            "The text splits into too many segments to review",
        )));
    }
    let bot_id = match body.bot_id {
        Some(id) => id,
        None => match body.bot_name.as_deref().map(str::trim) {
            Some(name) if !name.is_empty() => lookup_bot_id(&state, name).await,
            _ => default_bot_id(&state).await,
        },
    }
    .to_string();
    let title = if body.title.trim().is_empty() {
        let head: String = text.chars().take(60).collect();
        head.trim().to_string()
    } else {
        body.title.chars().take(MAX_TITLE_CHARS).collect()
    };
    let idempotency_key = job::fingerprint(
        &owner,
        &text,
        &target_language,
        mode,
        chosen,
        &body.glossary_ids,
        &body.overrides,
    );
    let mut conn = state
        .conn
        .get()
        .map_err(|error| internal(error, "translation job start: pool"))?;
    // The glossary selection is validated here, so a job can never reference a
    // glossary the caller does not own.
    let owned = store_glossary::count_owned(&mut conn, &owner, &body.glossary_ids)
        .map_err(|error| internal(error, "translation job start: glossary"))?;
    if owned != body.glossary_ids.len() {
        return Err(refused(job::Refusal::bad(
            job::reason::GLOSSARY_NOT_FOUND,
            "One of the selected glossaries does not exist",
        )));
    }
    let new = store_job::NewRun {
        owner_id: owner.clone(),
        bot_id,
        title,
        source_language,
        target_language,
        mode,
        strategy: chosen,
        glossary_ids: body.glossary_ids,
        idempotency_key,
    };
    let started = store_job::start(&mut conn, &new, &slices)
        .map_err(|error| internal(error, "translation job start"))?;
    let mut draft = store::load_draft(&mut conn, &owner, &started.job_id)
        .map_err(|error| internal(error, "translation job start: read back"))?
        .ok_or_else(not_found)?;
    store::annotate_draft(&mut conn, &owner, &mut draft, &body.overrides);
    let run = store_job::load_run(&mut conn, &owner, &started.job_id)
        .map_err(|error| internal(error, "translation job start: state"))?
        .ok_or_else(not_found)?;
    Ok(Json(json!({
        "draft": draft,
        "job": run,
        "created": started.created,
        "detected": {
            "language": detected.language,
            "label": detected.label,
            "confidence": detected.confidence,
        },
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
        Some(mut draft) => {
            glossary::annotate(&mut draft.segments, &terms);
            Ok(Json(json!({
                "segment": {
                    "id": segment_id,
                    "target": enforced,
                    "status": status::EDITED,
                    "glossary_hits": report.applied,
                    "glossary_misses": report.misses,
                    "glossary_differences": glossary::differences(&source, &enforced, &terms),
                },
                "draft": draft,
            })))
        }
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
        .map_err(|error| store_error(error, "translation approve"))?;
    let draft = store::load_draft(&mut conn, &owner, &job_id)
        .map_err(|error| store_error(error, "translation approve: read back"))?;
    match draft {
        Some(mut draft) => {
            store::annotate_draft(&mut conn, &owner, &mut draft, &[]);
            Ok(Json(json!({ "version": version, "draft": draft })))
        }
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
        .map_err(|error| store_error(error, "translation restore"))?;
    let draft = store::load_draft(&mut conn, &owner, &job_id)
        .map_err(|error| store_error(error, "translation restore: read back"))?;
    match draft {
        Some(mut draft) => {
            store::annotate_draft(&mut conn, &owner, &mut draft, &[]);
            Ok(Json(json!({ "version": restored, "draft": draft })))
        }
        None => Err(not_found()),
    }
}
