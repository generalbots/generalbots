//! Unified inbox: every mailbox the caller owns, one row per conversation
//! (#3232).
//!
//! The unified view spans accounts as well as folders, so it renders the same
//! grouped rows the per-folder list uses — grouping stays per account, which
//! is why a conversation never leaks from one mailbox into another.

use axum::{
    extract::State,
    response::IntoResponse,
    Json,
};
use diesel::prelude::*;
use std::sync::Arc;

use crate::conversation::{build_conversations, MessageFacts};
use crate::conversation_render::{empty_state, list_rows, styles_from};
use crate::conversation_store::{
    account_rows, load_user_messages, StoredMessage, CONVERSATION_SCAN_LIMIT,
};
use crate::models::{extract_user_from_session, AppState};

// `normalize_subject` used to live here; the conversation module owns it now.
// The re-export keeps `crate::unified_inbox::normalize_subject` valid for the
// poller, the Sent store and the reply-header lookup.
pub(crate) use crate::conversation::normalize_subject;

#[derive(QueryableByName)]
struct InboxStatsRow {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    total: i64,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    unread: i64,
}

pub async fn list_unified_inbox(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> Result<axum::response::Html<String>, UnifiedInboxError> {
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| UnifiedInboxError("Authentication required".into()))?;

    let pool = state.pool.clone();
    let loaded = tokio::task::spawn_blocking(move || -> Result<_, String> {
        let messages = load_user_messages(&pool, user_id, CONVERSATION_SCAN_LIMIT)?;
        let accounts = account_rows(&pool, user_id)?;
        Ok((messages, accounts))
    })
    .await;

    let (messages, accounts) = loaded
        .map_err(|error| UnifiedInboxError(format!("Task error: {error}")))?
        .map_err(UnifiedInboxError)?;

    let facts: Vec<MessageFacts<'_>> = messages.iter().map(StoredMessage::facts).collect();
    let conversations: Vec<_> = build_conversations(&facts)
        .into_iter()
        // The unified view is a mailbox view: trashed and archived
        // conversations stay in their folder views.
        .filter(|conversation| {
            conversation.has_folder("INBOX") || conversation.has_folder("Sent")
        })
        .collect();
    let styles = styles_from(&accounts);

    if conversations.is_empty() {
        return Ok(axum::response::Html(empty_state(
            "mail-conversation-empty",
            "No conversations yet",
        )));
    }

    let empty_labels = std::collections::HashMap::new();
    let rows = list_rows(&conversations, &styles, "unified", &empty_labels);
    Ok(axum::response::Html(format!(
        r#"<div class="unified-inbox">{rows}</div>"#
    )))
}

pub async fn unified_stats(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> Result<Json<serde_json::Value>, UnifiedInboxError> {
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| UnifiedInboxError("Authentication required".into()))?;

    let pool = state.pool.clone();
    let stats_result = tokio::task::spawn_blocking(move || {
        let mut db = pool.get().map_err(|e| format!("DB pool error: {e}"))?;
        let row: InboxStatsRow = diesel::sql_query(
            "SELECT COUNT(*) as total, \
             COUNT(*) FILTER (WHERE is_read = false) as unread \
             FROM email_messages \
             WHERE account_id IN ( \
               SELECT id FROM user_email_accounts WHERE user_id = $1 AND is_active = true \
             )",
        )
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .get_result(&mut db)
        .map_err(|e| format!("Stats query failed: {e}"))?;
        Ok::<_, String>(row)
    })
    .await;

    let row = stats_result
        .map_err(|e| UnifiedInboxError(format!("Task error: {e}")))?
        .map_err(UnifiedInboxError)?;

    Ok(Json(serde_json::json!({
        "total": row.total,
        "unread": row.unread,
    })))
}

pub struct UnifiedInboxError(pub String);

impl IntoResponse for UnifiedInboxError {
    fn into_response(self) -> axum::response::Response {
        (axum::http::StatusCode::INTERNAL_SERVER_ERROR, self.0).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::normalize_subject;

    /// #3206 — the subject fallback lives in `conversation` now; this guards
    /// the re-export the poller and the reply lookup still use.
    #[test]
    fn the_subject_normaliser_is_still_reachable_from_here() {
        assert_eq!(normalize_subject("Re: Re: UAT email"), "UAT email");
        assert_eq!(normalize_subject("AW: Re: UAT email"), "UAT email");
    }
}
