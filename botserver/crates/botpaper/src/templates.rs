use crate::state::PaperState;
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use chrono::Utc;
use std::fmt::Write;
use std::sync::Arc;
use uuid::Uuid;

use super::auth::PaperUser;
use super::handlers::{created_document_response, error_response, handle_new_document};
use super::models::Document;
use super::storage::save_document_to_drive;

async fn finish_template(
    state: Arc<PaperState>,
    user: PaperUser,
    headers: HeaderMap,
    doc_id: String,
    title: String,
    content: String,
) -> Response {
    let owner = user.owner_id().to_string();
    match save_document_to_drive(&state, &owner, &doc_id, &title, &content, false).await {
        Ok(path) => {
            let now = Utc::now();
            let doc = Document {
                id: doc_id,
                title,
                content,
                owner_id: owner,
                storage_path: path,
                created_at: now,
                updated_at: now,
            };
            created_document_response(&headers, &doc)
        }
        Err(error) => {
            log::warn!("paper template write failed: {error}");
            error_response(
                &headers,
                StatusCode::INTERNAL_SERVER_ERROR,
                "paper-save-failed",
                "Could not save the document.",
            )
        }
    }
}

pub async fn handle_template_blank(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    headers: HeaderMap,
) -> Response {
    handle_new_document(State(state), user, headers)
        .await
        .into_response()
}

pub async fn handle_template_meeting(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    headers: HeaderMap,
) -> Response {
    let doc_id = Uuid::new_v4().to_string();
    let title = "Meeting Notes".to_string();
    let now = Utc::now();
    let mut content = String::new();
    content.push_str("# Meeting Notes\n\n");
    if let Err(error) = writeln!(content, "**Date:** {}\n", now.format("%Y-%m-%d")) {
        log::warn!("paper template write failed: {error}");
    }
    content.push_str("**Attendees:**\n- \n\n## Agenda\n\n1. \n\n## Discussion\n\n\n\n## Action Items\n\n- [ ] \n\n## Next Steps\n\n");
    finish_template(state, user, headers, doc_id, title, content).await
}

pub async fn handle_template_todo(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    headers: HeaderMap,
) -> Response {
    let doc_id = Uuid::new_v4().to_string();
    let title = "To-Do List".to_string();
    let content = "# To-Do List\n\n## High Priority\n\n- [ ] \n\n## Medium Priority\n\n- [ ] \n\n## Low Priority\n\n- [ ] \n\n## Completed\n\n- [x] Example completed task\n".to_string();
    finish_template(state, user, headers, doc_id, title, content).await
}

pub async fn handle_template_research(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    headers: HeaderMap,
) -> Response {
    let doc_id = Uuid::new_v4().to_string();
    let title = "Research Notes".to_string();
    let content = "# Research Notes\n\n## Topic\n\n\n\n## Research Questions\n\n1. \n\n## Sources\n\n- \n\n## Key Findings\n\n\n\n## Analysis\n\n\n\n## Conclusions\n\n\n\n## References\n".to_string();
    finish_template(state, user, headers, doc_id, title, content).await
}

pub async fn handle_template_report(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    headers: HeaderMap,
) -> Response {
    let doc_id = Uuid::new_v4().to_string();
    let title = "Report".to_string();
    let now = Utc::now();
    let mut content = String::new();
    content.push_str("# Report\n\n");
    if let Err(error) = writeln!(content, "**Date:** {}\n", now.format("%Y-%m-%d")) {
        log::warn!("paper template write failed: {error}");
    }
    content.push_str("**Author:**\n\n---\n\n## Executive Summary\n\n\n\n## Introduction\n\n\n\n## Background\n\n\n\n## Findings\n\n### Key Finding 1\n\n\n\n### Key Finding 2\n\n\n\n## Analysis\n\n\n\n## Recommendations\n\n1. \n2. \n3. \n\n## Conclusion\n\n\n\n## Appendix\n\n");
    finish_template(state, user, headers, doc_id, title, content).await
}

pub async fn handle_template_letter(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    headers: HeaderMap,
) -> Response {
    let doc_id = Uuid::new_v4().to_string();
    let title = "Letter".to_string();
    let now = Utc::now();
    let mut content = String::new();
    content.push_str("[Your Name]\n[Your Address]\n[City, State ZIP]\n[Your Email]\n\n");
    if let Err(error) = writeln!(content, "{}\n", now.format("%B %d, %Y")) {
        log::warn!("paper template write failed: {error}");
    }
    content.push_str("[Recipient Name]\n[Recipient Title]\n[Company/Organization]\n[Address]\n[City, State ZIP]\n\nDear [Recipient Name],\n\n[Opening paragraph - State the purpose of your letter]\n\n[Body paragraph(s) - Provide details, explanations, or supporting information]\n\n[Closing paragraph - Summarize, request action, or express appreciation]\n\nSincerely,\n\n\n[Your Signature]\n[Your Typed Name]\n");
    finish_template(state, user, headers, doc_id, title, content).await
}
