//! `GET /api/docs/docx/stories` (#4681 / #4792).
//!
//! Read-only story-map discovery over the stored DOCX package. Reuses the
//! owner/shared-aware namespace authorization of the save routes and returns
//! typed handles, summaries, boundaries and protected status without writing
//! any object.

use crate::auth::DocUser;
use crate::docx_fidelity::{
    StoryBoundary, StoryBoundaryKind, StoryHandle, StoryKind, StoryNode, StoryNodeKind,
};
use crate::state::DocState;
use crate::storage_docx_story_map::{self, DocxStoryMapError, StoryMapRead};
use axum::{
    extract::{Query, State},
    http::StatusCode,
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;

/// Query for `GET /api/docs/docx/stories?id=...`.
#[derive(Debug, Clone, Deserialize)]
pub struct DocxStoryMapQuery {
    #[serde(alias = "doc_id", alias = "file_id")]
    pub id: Option<String>,
}

/// Stable handle shape shared with the story-patch target contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocxStoryHandleResponse {
    pub part: String,
    pub story: String,
    pub kind: String,
    pub node: usize,
    pub path: Vec<usize>,
    pub paragraph_id: Option<String>,
}

/// One indexed story node (table, row, cell, paragraph, run or text).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocxStoryNodeResponse {
    pub handle: DocxStoryHandleResponse,
    pub parent: Option<usize>,
    pub start: usize,
    pub end: usize,
    pub depth: usize,
    pub text: String,
    pub table: Option<usize>,
    pub row: Option<usize>,
    pub cell: Option<usize>,
    pub paragraph: Option<usize>,
    pub run: Option<usize>,
    pub text_node: Option<usize>,
    pub paragraph_id: Option<String>,
    pub editable: bool,
}

/// One protected or informative story boundary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocxStoryBoundaryResponse {
    pub part: String,
    pub story: String,
    pub kind: String,
    pub start: usize,
    pub end: usize,
    pub tag: String,
    pub protected: bool,
}

/// Per-story counts for discovery/UI navigation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocxStorySummaryResponse {
    pub part: String,
    pub story: String,
    pub node_count: usize,
    pub paragraph_count: usize,
    pub editable_paragraph_count: usize,
    pub boundary_count: usize,
    pub protected_boundary_count: usize,
}

/// Read-only story map of one document's stored DOCX package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocxStoryMapResponse {
    pub id: String,
    pub version: u64,
    pub stories: Vec<DocxStorySummaryResponse>,
    pub nodes: Vec<DocxStoryNodeResponse>,
    pub boundaries: Vec<DocxStoryBoundaryResponse>,
    pub protected_node_count: usize,
}

fn story_name(kind: StoryKind) -> &'static str {
    match kind {
        StoryKind::Document => "document",
        StoryKind::Header => "header",
        StoryKind::Footer => "footer",
        StoryKind::Footnote => "footnote",
        StoryKind::Endnote => "endnote",
    }
}

fn node_kind_name(kind: StoryNodeKind) -> &'static str {
    match kind {
        StoryNodeKind::Table => "table",
        StoryNodeKind::Row => "row",
        StoryNodeKind::Cell => "cell",
        StoryNodeKind::Paragraph => "paragraph",
        StoryNodeKind::Run => "run",
        StoryNodeKind::Text => "text",
    }
}

fn boundary_kind_name(kind: StoryBoundaryKind) -> &'static str {
    match kind {
        StoryBoundaryKind::Field => "field",
        StoryBoundaryKind::Bookmark => "bookmark",
        StoryBoundaryKind::ContentControl => "content_control",
        StoryBoundaryKind::TrackedChange => "tracked_change",
        StoryBoundaryKind::AlternateContent => "alternate_content",
        StoryBoundaryKind::Unsupported => "unsupported",
    }
}

fn handle_response(handle: &StoryHandle) -> DocxStoryHandleResponse {
    DocxStoryHandleResponse {
        part: handle.part.clone(),
        story: story_name(handle.story).to_string(),
        kind: node_kind_name(handle.kind).to_string(),
        node: handle.node,
        path: handle.path.clone(),
        paragraph_id: handle.paragraph_id.clone(),
    }
}

fn node_response(node: &StoryNode) -> DocxStoryNodeResponse {
    DocxStoryNodeResponse {
        handle: handle_response(&node.handle),
        parent: node.parent,
        start: node.start,
        end: node.end,
        depth: node.depth,
        text: node.text.clone(),
        table: node.table,
        row: node.row,
        cell: node.cell,
        paragraph: node.paragraph,
        run: node.run,
        text_node: node.text_node,
        paragraph_id: node.paragraph_id.clone(),
        editable: node.editable,
    }
}

fn boundary_response(boundary: &StoryBoundary) -> DocxStoryBoundaryResponse {
    DocxStoryBoundaryResponse {
        part: boundary.part.clone(),
        story: story_name(boundary.story).to_string(),
        kind: boundary_kind_name(boundary.kind).to_string(),
        start: boundary.start,
        end: boundary.end,
        tag: boundary.tag.clone(),
        protected: boundary.protected,
    }
}

fn response_from_read(doc_id: &str, read: StoryMapRead) -> DocxStoryMapResponse {
    let nodes = read.map.nodes();
    let boundaries = read.map.boundaries();
    let stories = read
        .parts
        .iter()
        .map(|(part, kind)| {
            let part_nodes: Vec<&StoryNode> = nodes
                .iter()
                .filter(|node| node.handle.part == *part)
                .collect();
            let paragraphs: Vec<&StoryNode> = part_nodes
                .iter()
                .copied()
                .filter(|node| node.handle.kind == StoryNodeKind::Paragraph)
                .collect();
            let part_boundaries: Vec<&StoryBoundary> = boundaries
                .iter()
                .filter(|boundary| boundary.part == *part)
                .collect();
            let editable_paragraph_count = paragraphs
                .iter()
                .filter(|node| node.editable)
                .count();
            DocxStorySummaryResponse {
                part: part.clone(),
                story: story_name(*kind).to_string(),
                node_count: part_nodes.len(),
                paragraph_count: paragraphs.len(),
                editable_paragraph_count,
                boundary_count: part_boundaries.len(),
                protected_boundary_count: part_boundaries
                    .iter()
                    .filter(|boundary| boundary.protected)
                    .count(),
            }
        })
        .collect();
    DocxStoryMapResponse {
        id: doc_id.to_string(),
        version: read.version,
        stories,
        nodes: nodes.iter().map(node_response).collect(),
        boundaries: boundaries.iter().map(boundary_response).collect(),
        protected_node_count: nodes.iter().filter(|node| !node.editable).count(),
    }
}

fn error_response(error: DocxStoryMapError) -> (StatusCode, Json<Value>) {
    let code = error.code();
    match error {
        DocxStoryMapError::DocumentNotFound => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Document not found", "code": code })),
        ),
        DocxStoryMapError::MissingPackage => (
            StatusCode::NOT_FOUND,
            Json(json!({
                "error": "The document has no stored DOCX package",
                "code": code,
            })),
        ),
        DocxStoryMapError::DriveBound { bucket, key } => {
            log::debug!("docs story map refused for drive-bound source {bucket}/{key}");
            (
                StatusCode::CONFLICT,
                Json(json!({
                    "error": "Story discovery only applies to DOCX packages stored in Docs; save this Drive-linked document through the normal save route",
                    "code": code,
                })),
            )
        }
        DocxStoryMapError::CorruptPackage(detail) => {
            log::warn!("docs story map: stored package unreadable: {detail}");
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({
                    "error": "The stored DOCX package could not be read",
                    "code": code,
                })),
            )
        }
        DocxStoryMapError::Store(detail) => {
            log::warn!("docs story map: storage failed: {detail}");
            (
                StatusCode::BAD_GATEWAY,
                Json(json!({
                    "error": "The document package could not be read from storage",
                    "code": code,
                })),
            )
        }
    }
}

/// `GET /api/docs/docx/stories?id=...` — read-only story handles of a stored DOCX.
pub async fn handle_get_docx_stories(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Query(query): Query<DocxStoryMapQuery>,
) -> Result<Json<DocxStoryMapResponse>, (StatusCode, Json<Value>)> {
    let doc_id = query.id.as_deref().map(str::trim).unwrap_or("");
    super::crud::reject_current_doc_id(Some(doc_id))?;
    super::docx_story::validate_doc_id(doc_id)?;
    let state_ref: &DocState = state.as_ref();
    let Some(namespace) = super::crud::save_namespace(state_ref, &user, doc_id).await else {
        return Err(super::export::export_acl::write_denied(
            super::export::export_acl::shared_write_role(state_ref, &user, doc_id)
                .unwrap_or(crate::access_control::Role::Viewer),
        ));
    };
    let read = storage_docx_story_map::read_story_map(state_ref, &namespace, doc_id)
        .await
        .map_err(error_response)?;
    Ok(Json(response_from_read(doc_id, read)))
}

#[cfg(test)]
#[path = "docx_story_map_router_tests.rs"]
mod router_tests;
#[cfg(test)]
#[path = "docx_story_multi_story_router_tests.rs"]
mod multi_story_router_tests;
