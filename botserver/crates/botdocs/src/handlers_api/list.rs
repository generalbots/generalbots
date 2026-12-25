//! Document listing and search handlers.
//!
//! Split from `crud.rs` to keep every file under the 450-line limit; both
//! handlers share the caller-namespace listing and the `#3014` shared-document
//! merge.

use crate::auth::DocUser;
use crate::state::DocState;
use crate::storage::{list_documents_from_drive, load_document_from_drive};
use crate::types::{DocumentMetadata, SearchQuery};
use axum::{
    extract::{Query, State},
    http::StatusCode,
    Json,
};
use std::sync::Arc;

pub async fn handle_list_documents(
    State(state): State<Arc<DocState>>,
    user: DocUser,
) -> Result<Json<Vec<DocumentMetadata>>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = user.id().to_string();

    let mut docs = match list_documents_from_drive(&state, &user_id).await {
        Ok(docs) => docs,
        Err(e) => {
            log::error!("Failed to list documents: {e}");
            Vec::new()
        }
    };

    // #3014 — append the documents shared with this caller so a collaborator
    // has a UI path to open them; the list used to be caller-namespace only.
    // Each id resolves through the same shared-owner check the load handler
    // uses, so an unreadable document never reaches the sidebar. The
    // resolutions run concurrently: every one costs a Drive read, and a
    // sequential loop made the sidebar wait once per shared document.
    let doc_ids = super::export::export_acl::shared_document_ids(&state, user.display_name());
    let mut handles = Vec::with_capacity(doc_ids.len());
    for doc_id in doc_ids {
        let state = Arc::clone(&state);
        let user = user.clone();
        handles.push(tokio::spawn(async move {
            // #4129 — one ACL read yields both the owner namespace and the
            // caller's effective role, so the sidebar can label the share.
            let (owner_id, role) =
                super::export::export_acl::shared_owner_and_role(&state, &user, &doc_id).await?;
            if owner_id == user.id().to_string() {
                return None;
            }
            let doc = load_document_from_drive(&state, &owner_id, &doc_id)
                .await
                .ok()
                .flatten()?;
            let owner_name = super::export::export_acl::owner_display_name(&state, &owner_id);
            Some(DocumentMetadata {
                id: doc.id,
                title: doc.title,
                owner_id,
                created_at: doc.created_at,
                updated_at: doc.updated_at,
                word_count: crate::storage_core::count_words(&doc.content),
                storage_type: "html".to_string(),
                shared: true,
                owner_name,
                shared_role: role
                    .map(|role| super::export::export_acl::role_token(role).to_string()),
            })
        }));
    }
    for handle in handles {
        if let Ok(Some(meta)) = handle.await {
            docs.push(meta);
        }
    }
    // One entry per document: the caller's own copy wins over the shared one,
    // so a document the caller both owns and holds a grant on lists once.
    let mut seen = std::collections::HashSet::new();
    docs.retain(|doc| seen.insert(doc.id.clone()));
    docs.sort_by_key(|doc| std::cmp::Reverse(doc.updated_at));
    Ok(Json(docs))
}

pub async fn handle_search_documents(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Query(query): Query<SearchQuery>,
) -> Result<Json<Vec<DocumentMetadata>>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = user.id().to_string();

    let docs = match list_documents_from_drive(&state, &user_id).await {
        Ok(docs) => docs,
        Err(e) => {
            log::warn!("Failed to list documents for search: {e}");
            Vec::new()
        }
    };

    let filtered = if let Some(q) = query.q {
        let q_lower = q.to_lowercase();
        docs.into_iter()
            .filter(|d| d.title.to_lowercase().contains(&q_lower))
            .collect()
    } else {
        docs
    };

    Ok(Json(filtered))
}
