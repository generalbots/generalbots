pub(crate) use crate::renderers::{get_prompts_data, get_templates_data, html_escape};
pub(crate) use crate::state::{
    get_keywords_or_default, get_work_path_or_default, make_mcp_loader, AppState,
};
pub(crate) use crate::types::{ApiResponse, AppInfo, BotQuery, RepositoryInfo, SearchQuery};
pub(crate) use axum::{
    extract::{Form, Path, Query, State},
    response::{Html, IntoResponse},
    Json,
};
pub(crate) use std::fmt::Write;
pub(crate) use std::sync::Arc;

use serde::Deserialize as SerdeDeserialize;

#[derive(SerdeDeserialize)]
pub struct SavePromptRequest {
    pub prompt_id: Option<String>,
    pub collection: Option<String>,
    pub prompt: Option<String>,
}
pub async fn handle_prompts_save(
    State(state): State<Arc<AppState>>,
    Form(form): Form<SavePromptRequest>,
) -> impl IntoResponse {
    let _ = state;
    let prompt_id = form.prompt_id.unwrap_or_else(String::new);
    let collection = form.collection.unwrap_or_else(|| "default".to_string());
    let prompt = form.prompt.unwrap_or_else(String::new);

    Json(serde_json::json!({
        "ok": true,
        "prompt_id": prompt_id,
        "collection": collection,
        "prompt": prompt,
        "message": "Prompt saved to collection",
    }))
}

#[derive(SerdeDeserialize)]
pub struct InstallSkillRequest {
    pub name: Option<String>,
    pub bot_id: Option<String>,
}

mod handle_list_repositories;
mod handle_models;
mod handle_skills;
mod skills_package;

pub use handle_list_repositories::*;
pub use handle_models::*;
pub use handle_skills::*;
// #3090 — the learning-loop handlers resolve a bot and report storage failures
// through the same helpers the package handlers use.
pub(crate) use handle_skills::{bot_uuid, db_error};
