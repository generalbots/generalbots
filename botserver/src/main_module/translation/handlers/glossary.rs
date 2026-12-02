//! Glossary upload (#3096).
//!
//! A terminologist pastes a CSV, a TSV, a JSON array or a `source = target`
//! list; the workspace detects which one it is, keeps the terms it can read and
//! reports how many lines it skipped. Only the owner of a glossary may read or
//! extend it, and a glossary never travels outside its owner's drafts.

use axum::extract::{Path, State};
use axum::response::Json;
use axum::Extension;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

use botcore::shared::state::AppState;

use super::{bad_request, internal, not_found, owner_key, unauthorized, ApiError};
use crate::main_module::translation::glossary;
use crate::main_module::translation::store_glossary;
use crate::main_module::translation::types::MAX_TITLE_CHARS;
use crate::security::auth::AuthenticatedUser;

/// A glossary upload.
#[derive(Debug, Deserialize)]
pub struct CreateGlossaryBody {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub format: String,
}

/// `POST /api/translation/glossaries` — create a glossary from an upload.
pub async fn create_glossary(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(body): Json<CreateGlossaryBody>,
) -> Result<Json<Value>, ApiError> {
    let owner = owner_key(&user).ok_or_else(unauthorized)?;
    let parsed = glossary::parse_upload(&body.text, upload_format(&body.format));
    if parsed.terms.is_empty() {
        return Err(bad_request(
            "translation_glossary_empty",
            "No terminology pair could be read from the upload",
        ));
    }
    let name = if body.name.trim().is_empty() {
        "Terminology".to_string()
    } else {
        body.name.chars().take(MAX_TITLE_CHARS).collect()
    };
    let description: String = body.description.chars().take(MAX_TITLE_CHARS).collect();
    let mut conn = state
        .conn
        .get()
        .map_err(|error| internal(error, "translation glossary create: pool"))?;
    let new = store_glossary::NewGlossary {
        owner_id: owner.clone(),
        name,
        description,
        terms: parsed.terms,
    };
    let id = store_glossary::insert_glossary(&mut conn, &new)
        .map_err(|error| internal(error, "translation glossary create"))?;
    let glossaries = store_glossary::load_glossaries(&mut conn, &owner)
        .map_err(|error| internal(error, "translation glossary create: read back"))?;
    let glossary = glossaries
        .into_iter()
        .find(|glossary| glossary.id == id)
        .ok_or_else(not_found)?;
    Ok(Json(json!({
        "glossary": glossary,
        "skipped": parsed.skipped,
    })))
}

/// The requested upload format. An unknown name falls back to detection rather
/// than failing the upload.
fn upload_format(requested: &str) -> glossary::Format {
    match requested.trim().to_ascii_lowercase().as_str() {
        "csv" => glossary::Format::Csv,
        "tsv" | "tab" => glossary::Format::Tsv,
        "json" => glossary::Format::Json,
        "lines" | "text" => glossary::Format::Lines,
        _ => glossary::Format::Auto,
    }
}

/// `GET /api/translation/glossaries/:glossary_id` — one glossary, for the
/// picker to show what a draft enforces.
pub async fn get_glossary(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(glossary_id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let owner = owner_key(&user).ok_or_else(unauthorized)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| internal(error, "translation glossary read: pool"))?;
    let glossaries = store_glossary::load_glossaries(&mut conn, &owner)
        .map_err(|error| internal(error, "translation glossary read"))?;
    match glossaries
        .into_iter()
        .find(|glossary| glossary.id == glossary_id)
    {
        Some(glossary) => Ok(Json(json!({ "glossary": glossary }))),
        None => Err(not_found()),
    }
}
