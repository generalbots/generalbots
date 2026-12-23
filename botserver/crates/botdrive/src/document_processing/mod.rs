pub(crate) use axum::extract::{Extension, State};
pub(crate) use axum::http::StatusCode;
pub(crate) use axum::response::Json;
pub(crate) use botcore::shared::state::AppState;
pub(crate) use botsecurity_auth::auth_api::types::AuthenticatedUser;
pub(crate) use serde::{Deserialize, Serialize};
pub(crate) use std::sync::Arc;

#[derive(Debug, Deserialize)]
pub struct MergeDocumentsRequest {
    pub bucket: String,
    pub source_paths: Vec<String>,
    pub output_path: String,
    pub format: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ConvertDocumentRequest {
    pub bucket: String,
    pub source_path: String,
    pub output_path: String,
    pub from_format: String,
    pub to_format: String,
}

#[derive(Debug, Deserialize)]
pub struct FillDocumentRequest {
    pub bucket: String,
    pub template_path: String,
    pub output_path: String,
    pub data: serde_json::Value,
}

#[derive(Debug, Deserialize)]
pub struct ExportDocumentRequest {
    pub bucket: String,
    pub source_path: String,
    pub format: String,
}

#[derive(Debug, Deserialize)]
pub struct ImportDocumentRequest {
    pub bucket: String,
    pub source_url: Option<String>,
    pub source_data: Option<String>,
    pub output_path: String,
    pub format: String,
}

#[derive(Debug, Serialize)]
pub struct DocumentResponse {
    pub success: bool,
    pub output_path: Option<String>,
    pub message: Option<String>,
    pub metadata: Option<serde_json::Value>,
}

mod export_document;
mod merge_documents;

pub use export_document::*;
pub use merge_documents::*;
