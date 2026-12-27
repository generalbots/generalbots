use crate::state::PaperState;
use crate::PAPER_BY_ID;
use crate::PAPER_LIST;
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
    Json,
};
use chrono::Utc;
use serde_json::json;
use std::sync::Arc;
use uuid::Uuid;

use super::auth::PaperUser;
use super::models::{
    Document, DocumentResponse, SaveRequest,
};
use super::storage::{
    delete_document_from_drive, list_documents_from_drive, load_document_from_drive,
    save_document_to_drive, search_documents_from_drive,
};
use super::utils::{
    format_document_content_with_id, format_document_list_item, format_error,
    format_relative_time, html_escape,
};

pub(crate) fn wants_json(headers: &HeaderMap) -> bool {
    headers
        .get(axum::http::header::ACCEPT)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.contains("application/json"))
        .unwrap_or(false)
}

pub(crate) fn error_response(headers: &HeaderMap, status: StatusCode, key: &str, message: &str) -> Response {
    if wants_json(headers) {
        (status, Json(json!({ "error_key": key, "error": message }))).into_response()
    } else {
        (status, Html(format_error(message))).into_response()
    }
}

fn storage_type(doc: &Document) -> &'static str {
    if doc.storage_path.contains("/named/") {
        "named"
    } else {
        "current"
    }
}

pub(crate) fn document_response(doc: &Document) -> DocumentResponse {
    DocumentResponse::from_document(doc, storage_type(doc))
}

pub(crate) fn created_document_response(headers: &HeaderMap, doc: &Document) -> Response {
    if wants_json(headers) {
        return (StatusCode::OK, Json(document_response(doc))).into_response();
    }
    let id_json = serde_json::to_string(&doc.id).unwrap_or_else(|_| "\"\"".to_string());
    let id_escaped = html_escape(&doc.id);
    let mut html = String::new();
    html.push_str("<div class=\"paper-new-created\" data-id=\"");
    html.push_str(&id_escaped);
    html.push_str("\">");
    html.push_str(&format_document_list_item(&doc.id, &doc.title, "just now", true));
    html.push_str("<script>(function(){var id=");
    html.push_str(&id_json);
    html.push_str(";if(window.__gbPaper&&window.__gbPaper.openDocument){window.__gbPaper.openDocument(id);}else if(window.htmx){htmx.ajax('GET','");
    html.push_str(&PAPER_BY_ID.replace("{id}", &id_escaped));
    html.push_str("',{target:'#editor-content',swap:'innerHTML'});}if(window.htmx){htmx.ajax('GET','");
    html.push_str(PAPER_LIST);
    html.push_str("',{target:'#paper-list',swap:'innerHTML'});}})();</script></div>");
    Html(html).into_response()
}

fn created_document(id: &str, title: &str, content: &str) -> Document {
    let now = Utc::now();
    Document {
        id: id.to_string(),
        title: title.to_string(),
        content: content.to_string(),
        owner_id: String::new(),
        storage_path: String::new(),
        created_at: now,
        updated_at: now,
    }
}

pub async fn handle_new_document(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    headers: HeaderMap,
) -> Response {
    let owner = user.owner_id().to_string();
    let doc_id = Uuid::new_v4().to_string();
    let title = "Untitled".to_string();
    let content = String::new();

    if let Err(error) =
        save_document_to_drive(&state, &owner, &doc_id, &title, &content, false).await
    {
        log::error!("Failed to save new document: {error}");
        return error_response(
            &headers,
            StatusCode::INTERNAL_SERVER_ERROR,
            "paper-save-failed",
            "Could not save the document.",
        );
    }
    log::info!("New document created: {doc_id} for owner {}", user.owner_id());
    created_document_response(&headers, &created_document(&doc_id, &title, &content))
}

fn render_list_empty() -> String {
    "<div class=\"paper-empty\"><p data-i18n=\"paper-empty-title\">No documents yet</p><button class=\"btn-new\" type=\"button\" data-paper-new=\"1\" data-i18n=\"paper-empty-cta\">Create your first document</button></div>".to_string()
}

pub async fn handle_list_documents(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
) -> impl IntoResponse {
    let owner = user.owner_id().to_string();
    let documents = match list_documents_from_drive(&state, &owner).await {
        Ok(docs) => docs,
        Err(error) => {
            log::error!("Failed to list documents: {error}");
            return Html("<div class=\"paper-list\"><div class=\"gb-state gb-state-error\" role=\"alert\"><span data-i18n=\"paper-load-failed\">Could not load documents.</span></div></div>".to_string());
        }
    };

    let mut html = String::new();
    html.push_str("<div class=\"paper-list\">");
    if documents.is_empty() {
        html.push_str(&render_list_empty());
    } else {
        for doc in documents {
            let time_str = format_relative_time(doc.updated_at);
            let badge = if doc.storage_type == "named" { " 📁" } else { "" };
            html.push_str(&format_document_list_item(
                &doc.id,
                &format!("{}{}", doc.title, badge),
                &time_str,
                false,
            ));
        }
    }
    html.push_str("</div>");
    Html(html)
}

pub async fn handle_search_documents(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    Query(params): Query<super::models::SearchQuery>,
) -> impl IntoResponse {
    let owner = user.owner_id().to_string();
    let query = params.q.unwrap_or_default();
    let documents = match search_documents_from_drive(&state, &owner, &query).await {
        Ok(docs) => docs,
        Err(error) => {
            log::error!("Failed to search documents: {error}");
            return Html("<div class=\"paper-search-results\"><div class=\"gb-state gb-state-error\" role=\"alert\"><span data-i18n=\"paper-load-failed\">Could not load documents.</span></div></div>".to_string());
        }
    };
    let mut html = String::new();
    html.push_str("<div class=\"paper-search-results\">");
    if documents.is_empty() {
        html.push_str("<div class=\"paper-empty\"><p data-i18n=\"paper-search-empty\">No documents found</p></div>");
    } else {
        for doc in documents {
            let time_str = format_relative_time(doc.updated_at);
            html.push_str(&format_document_list_item(
                &doc.id,
                &doc.title,
                &time_str,
                false,
            ));
        }
    }
    html.push_str("</div>");
    Html(html)
}

pub async fn handle_get_document(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let owner = user.owner_id().to_string();
    match load_document_from_drive(&state, &owner, &id).await {
        Ok(Some(doc)) => {
            if wants_json(&headers) {
                (StatusCode::OK, Json(document_response(&doc))).into_response()
            } else {
                Html(format_document_content_with_id(&doc.id, &doc.title, &doc.content))
                    .into_response()
            }
        }
        Ok(None) => error_response(
            &headers,
            StatusCode::NOT_FOUND,
            "paper-document-not-found",
            "Document not found",
        ),
        Err(error) => {
            log::error!("Failed to load document {id}: {error}");
            error_response(
                &headers,
                StatusCode::INTERNAL_SERVER_ERROR,
                "paper-load-failed",
                "Failed to load document",
            )
        }
    }
}

pub async fn handle_save_document(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    headers: HeaderMap,
    Json(payload): Json<SaveRequest>,
) -> Response {
    let owner = user.owner_id().to_string();
    let doc_id = payload.id.unwrap_or_else(|| Uuid::new_v4().to_string());
    let title = payload.title.unwrap_or_else(|| "Untitled".to_string());
    let content = payload.content.unwrap_or_default();
    let is_named = payload.save_as_named.unwrap_or(false);

    match save_document_to_drive(&state, &owner, &doc_id, &title, &content, is_named).await {
        Ok(path) => {
            log::info!("Document saved: {doc_id} at {path}");
            if wants_json(&headers) {
                let mut doc = created_document(&doc_id, &title, &content);
                doc.storage_path = path;
                (StatusCode::OK, Json(document_response(&doc))).into_response()
            } else {
                let mut html = String::new();
                html.push_str("<div class=\"save-success\" data-id=\"");
                html.push_str(&html_escape(&doc_id));
                html.push_str("\"><span class=\"save-icon\">*</span><span data-i18n=\"paper-saved\">Saved</span></div>");
                Html(html).into_response()
            }
        }
        Err(error) => {
            log::error!("Failed to save document: {error}");
            error_response(
                &headers,
                StatusCode::INTERNAL_SERVER_ERROR,
                "paper-save-failed",
                "Could not save the document.",
            )
        }
    }
}

pub async fn handle_paper_import(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    headers: HeaderMap,
    Json(payload): Json<SaveRequest>,
) -> Response {
    let owner = user.owner_id().to_string();
    let doc_id = Uuid::new_v4().to_string();
    let title = payload.title.unwrap_or_else(|| "Imported from Research".to_string());
    let content = payload.content.unwrap_or_default();
    match save_document_to_drive(&state, &owner, &doc_id, &title, &content, false).await {
        Ok(path) => {
            log::info!("Document imported to Paper: {doc_id} at {path}");
            created_document_response(&headers, &created_document(&doc_id, &title, &content))
        }
        Err(error) => {
            log::error!("Failed to import document: {error}");
            error_response(
                &headers,
                StatusCode::INTERNAL_SERVER_ERROR,
                "paper-save-failed",
                "Failed to import document",
            )
        }
    }
}

pub async fn handle_autosave(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    headers: HeaderMap,
    Json(payload): Json<SaveRequest>,
) -> Response {
    let owner = user.owner_id().to_string();
    let doc_id = payload.id.unwrap_or_else(|| Uuid::new_v4().to_string());
    let title = payload.title.unwrap_or_else(|| "Untitled".to_string());
    let content = payload.content.unwrap_or_default();

    match save_document_to_drive(&state, &owner, &doc_id, &title, &content, false).await {
        Ok(path) => {
            if wants_json(&headers) {
                let mut doc = created_document(&doc_id, &title, &content);
                doc.storage_path = path;
                (StatusCode::OK, Json(document_response(&doc))).into_response()
            } else {
                Html("<span class=\"autosave-indicator\" data-i18n=\"paper-saved\">Auto-saved</span>".to_string())
                    .into_response()
            }
        }
        Err(error) => {
            log::warn!("Autosave failed for {doc_id}: {error}");
            error_response(
                &headers,
                StatusCode::INTERNAL_SERVER_ERROR,
                "paper-save-failed",
                "Could not save the document.",
            )
        }
    }
}

pub async fn handle_delete_document(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let owner = user.owner_id().to_string();
    match delete_document_from_drive(&state, &owner, &id).await {
        Ok(()) => {
            log::info!("Document deleted: {id}");
            if wants_json(&headers) {
                (StatusCode::OK, Json(json!({ "ok": true }))).into_response()
            } else {
                Html(format!(
                    "<div class=\"delete-success\" hx-trigger=\"load\" hx-get=\"{}\" hx-target=\"#paper-list\" hx-swap=\"innerHTML\"></div>",
                    PAPER_LIST
                ))
                .into_response()
            }
        }
        Err(error) if error == "Document not found" => error_response(
            &headers,
            StatusCode::NOT_FOUND,
            "paper-document-not-found",
            "Document not found",
        ),
        Err(error) => {
            log::error!("Failed to delete document {id}: {error}");
            error_response(
                &headers,
                StatusCode::INTERNAL_SERVER_ERROR,
                "paper-save-failed",
                "Failed to delete document",
            )
        }
    }
}
