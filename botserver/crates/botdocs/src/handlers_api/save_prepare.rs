//! #4833 — single-load save preparation for the Docs save/autosave routes.
//!
//! Ownership resolution, title fallback, append body resolution and block-patch
//! base all need the same stored document. Loading it once here keeps the save
//! path from repeating body/metadata reads and the guarded table-upgrade check.

use crate::auth::DocUser;
use crate::state::DocState;
use crate::storage::load_document_from_drive;
use crate::types_core::DocsSaveRequest;
use crate::Document;

/// #3010/#3014/#4833 — resolve the namespace a save writes to and reuse the
/// own-document load the ownership check already performed.
pub(super) async fn save_namespace_with_stored(
    state: &DocState,
    user: &DocUser,
    doc_id: &str,
) -> Option<(String, Option<Document>)> {
    let user_id = user.id().to_string();
    if let Ok(Some(doc)) = load_document_from_drive(state, &user_id, doc_id).await {
        return Some((user_id, Some(doc)));
    }
    let role = super::export::export_acl::shared_write_role(state, user, doc_id)?;
    if role.satisfies(crate::access_control::Action::Edit) {
        super::export::export_acl::shared_owner_namespace(state, user, doc_id)
            .await
            .map(|owner| (owner, None))
    } else {
        None
    }
}

/// Resolution of the title stored with a save. The editor autosave sends only
/// `{id, content}`; an empty title must keep the existing one instead of
/// renaming the document to "Untitled Document" on every keystroke.
pub(super) fn effective_title(stored: Option<&Document>, requested: &str) -> String {
    if !requested.trim().is_empty() {
        return requested.to_string();
    }
    match stored {
        Some(doc) if !doc.title.trim().is_empty() => doc.title.clone(),
        // #3014 — a body-only autosave must not downgrade the stored title
        // just because the read failed or was slow: hand the storage layer
        // an empty title so it keeps the sidecar's value.
        _ => String::new(),
    }
}

/// Resolution of the body stored with a save. `append` keeps the existing body
/// and adds the new content after it; any other mode replaces it (#2143).
pub(super) fn effective_content(
    stored: Option<&Document>,
    requested: &str,
    mode: Option<&str>,
) -> String {
    if mode != Some("append") {
        return requested.to_string();
    }
    match stored {
        Some(doc) => format!("{}{}", doc.content, requested),
        None => requested.to_string(),
    }
}

/// #4833 — only read the stored body when the request actually needs it (a
/// block patch, an append or an empty title). A shared full-body save with a
/// title does not pay an extra body read.
pub(super) async fn saved_stored_document(
    state: &DocState,
    namespace: &str,
    doc_id: &str,
    req: &DocsSaveRequest,
    preloaded: Option<Document>,
) -> Option<Document> {
    let needs_body = req.block_patch.is_some()
        || req.mode.as_deref() == Some("append")
        || req.title.trim().is_empty();
    if !needs_body {
        return preloaded;
    }
    match preloaded {
        Some(doc) => Some(doc),
        None => load_document_from_drive(state, namespace, doc_id)
            .await
            .ok()
            .flatten(),
    }
}
