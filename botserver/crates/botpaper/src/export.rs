use std::sync::Arc;

use axum::{
    body::Body,
    extract::{Query, State},
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use serde_json::json;

use super::auth::PaperUser;
use super::export_files::{docx_bytes, export_name, pdf_bytes};
use super::models::{Document, ExportQuery};
use super::state::PaperState;
use super::storage::load_document_from_drive;
use super::utils::{document_to_html, html_escape, html_to_markdown, looks_like_html, strip_document_text};

#[derive(Clone, Copy)]
enum ExportFormat {
    Pdf,
    Docx,
    Markdown,
    Html,
    Text,
}

impl ExportFormat {
    fn extension(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Docx => "docx",
            Self::Markdown => "md",
            Self::Html => "html",
            Self::Text => "txt",
        }
    }

    fn content_type(self) -> &'static str {
        match self {
            Self::Pdf => "application/pdf",
            Self::Docx => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            Self::Markdown => "text/markdown; charset=utf-8",
            Self::Html => "text/html; charset=utf-8",
            Self::Text => "text/plain; charset=utf-8",
        }
    }
}

struct ExportFile {
    name: String,
    content_type: &'static str,
    bytes: Vec<u8>,
}

fn failure(status: StatusCode, key: &str, message: &str) -> Response {
    (status, axum::Json(json!({ "error_key": key, "error": message }))).into_response()
}

fn header_name(name: &str) -> String {
    name.chars()
        .map(|ch| {
            if ch.is_ascii() && ch != '"' && ch != '\\' && !ch.is_control() {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

fn download(file: ExportFile) -> Response {
    let mut response = Response::new(Body::from(file.bytes));
    *response.status_mut() = StatusCode::OK;
    let headers = response.headers_mut();
    if let Ok(value) = HeaderValue::from_str(file.content_type) {
        headers.insert(header::CONTENT_TYPE, value);
    }
    let disposition = format!("attachment; filename=\"{}\"", header_name(&file.name));
    if let Ok(value) = HeaderValue::from_str(&disposition) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn build_file(format: ExportFormat, doc: &Document) -> Result<ExportFile, Response> {
    let name = export_name(&doc.title, format.extension());
    let bytes = match format {
        ExportFormat::Pdf => pdf_bytes(&doc.title, &doc.content),
        ExportFormat::Docx => match docx_bytes(&doc.title, &doc.content) {
            Ok(bytes) => bytes,
            Err(error) => {
                log::warn!("paper docx export failed: {error}");
                return Err(failure(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "paper-export-failed",
                    "The Word file could not be built.",
                ));
            }
        },
        ExportFormat::Markdown => {
            if looks_like_html(&doc.content) {
                html_to_markdown(&doc.content).into_bytes()
            } else {
                doc.content.as_bytes().to_vec()
            }
        }
        ExportFormat::Html => format!(
            "<!DOCTYPE html>\n<html>\n<head>\n<title>{}</title>\n<meta charset=\"utf-8\">\n</head>\n<body>\n<article>\n{}\n</article>\n</body>\n</html>",
            html_escape(&doc.title),
            document_to_html(&doc.content)
        )
        .into_bytes(),
        ExportFormat::Text => strip_document_text(&doc.content).into_bytes(),
    };
    Ok(ExportFile {
        name,
        content_type: format.content_type(),
        bytes,
    })
}

async fn persist_export(
    state: &PaperState,
    owner: &str,
    file: &ExportFile,
    extension: &str,
) -> String {
    let owner_dir = crate::export_files::safe_component(owner).to_lowercase();
    let path = format!("users/{owner_dir}/exports/{}", file.name);
    if let Err(error) = (state.s3_put)(
        &state.bucket_name,
        &path,
        file.bytes.clone(),
        Some(file.content_type),
    )
    .await
    {
        log::warn!("paper {extension} export upload failed: {error}");
    }
    path
}

async fn export(
    state: Arc<PaperState>,
    user: PaperUser,
    params: ExportQuery,
    format: ExportFormat,
) -> Response {
    let owner = user.owner_id().to_string();
    let Some(doc_id) = params.id else {
        return failure(
            StatusCode::BAD_REQUEST,
            "paper-export-save-first",
            "Save the document before exporting it.",
        );
    };
    match load_document_from_drive(&state, &owner, &doc_id).await {
        Ok(Some(doc)) => match build_file(format, &doc) {
            Ok(file) => {
                persist_export(&state, &owner, &file, format.extension()).await;
                download(file)
            }
            Err(response) => response,
        },
        Ok(None) => failure(
            StatusCode::NOT_FOUND,
            "paper-export-not-found",
            "Document not found.",
        ),
        Err(error) => {
            log::error!("paper export load failed for {doc_id}: {error}");
            failure(
                StatusCode::INTERNAL_SERVER_ERROR,
                "paper-export-failed",
                "The document could not be loaded.",
            )
        }
    }
}

pub async fn handle_export_pdf(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    Query(params): Query<ExportQuery>,
) -> Response {
    export(state, user, params, ExportFormat::Pdf).await
}

pub async fn handle_export_docx(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    Query(params): Query<ExportQuery>,
) -> Response {
    export(state, user, params, ExportFormat::Docx).await
}

pub async fn handle_export_md(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    Query(params): Query<ExportQuery>,
) -> Response {
    export(state, user, params, ExportFormat::Markdown).await
}

pub async fn handle_export_html(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    Query(params): Query<ExportQuery>,
) -> Response {
    export(state, user, params, ExportFormat::Html).await
}

pub async fn handle_export_txt(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    Query(params): Query<ExportQuery>,
) -> Response {
    export(state, user, params, ExportFormat::Text).await
}
