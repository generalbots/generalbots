//! #3718 — attach the source classification to a Docs document.

use crate::auth::DocUser;
use crate::state::DocState;
use axum::{extract::State, http::StatusCode, Json};
use std::sync::Arc;

/// #3718 — body for `POST /api/docs/classification`.
#[derive(serde::Deserialize)]
pub struct SetClassificationRequest {
    pub id: String,
    /// Shared classifier object (`level`, `label`, `watermark`,
    /// `exportAuthorized`, `shareable`, `audience`, `expiresAt`, ...).
    pub classification: serde_json::Value,
}

/// `POST /api/docs/classification` — attach the source label to a document.
///
/// Only a caller who may write the document may classify it. The value is
/// validated by the shared policy first; a missing or unknown level is a typed
/// `422`, never stored. This is the source of truth previews and exports read.
pub async fn handle_set_classification(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Json(req): Json<SetClassificationRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    super::reject_current_doc_id(Some(req.id.as_str()))?;
    let Some(namespace) = super::save_namespace(&state, &user, &req.id).await else {
        return Err(crate::handlers_api::export::export_acl::write_denied(
            crate::handlers_api::export::export_acl::shared_write_role(&state, &user, &req.id)
                .unwrap_or(crate::access_control::Role::Viewer),
        ));
    };
    let classification = botsecurity_core::artifact_classification::Classification::from_metadata(
        &req.classification,
    )
    .map_err(|error| {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({
                "error": error.to_string(),
                "code": error.code(),
            })),
        )
    })?;
    crate::storage::set_document_classification(
        &state,
        &namespace,
        &req.id,
        &req.classification,
    )
    .await
    .map_err(|error| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({
                "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(
                    &error,
                    "botdocs::crud::classification",
                    None
                ),
                "code": "docs_classification_not_persisted",
            })),
        )
    })?;
    // #4542 — reclassification immediately updates search visibility: a
    // confidential/restricted document is removed; a lower level is re-projected.
    if crate::search_visibility::classification_blocks_search(Some(&req.classification)) {
        state.remove_from_kb(&req.id);
    } else if let Ok(Some(document)) =
        crate::storage::load_document_from_drive(&state, &namespace, &req.id).await
    {
        state.project_to_kb_classified(
            &namespace,
            &document.id,
            &document.title,
            &document.content,
            Some(&req.classification),
        );
    }
    Ok(Json(serde_json::json!({
        "ok": true,
        "classification": classification,
    })))
}
