//! `/api/ui/email/thread/:thread_id` — the conversation pane (#3232).
//!
//! The list opens a conversation by its derived id, so the pane is grouped by
//! the same contract the list used: header chain first, normalised subject as
//! the fallback, always scoped to one account. Re-opening the pane after a sync
//! therefore shows the new reply inside the same conversation. Opening marks
//! the whole conversation read — a conversation is read or unread as a unit.

use axum::{
    extract::{Path, State},
    response::IntoResponse,
};
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

use crate::conversation::is_conversation_id;
use crate::conversation_labels::for_messages;
use crate::conversation_render::{detail_html, empty_state, styles_from};
use crate::conversation_store::{
    account_rows, conversation_by_subject, conversation_messages, label_assignments,
    mark_conversation_read,
};
use crate::models::{extract_user_from_session, AppState};

pub async fn get_thread(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Path(thread_id): Path<String>,
    axum::extract::Query(params): axum::extract::Query<HashMap<String, String>>,
) -> Result<axum::response::Html<String>, ThreadError> {
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| ThreadError("Authentication required".into()))?;
    let folder = params
        .get("folder")
        .cloned()
        .unwrap_or_else(|| "inbox".to_string());

    let pool = state.pool.clone();
    let loaded = tokio::task::spawn_blocking(move || -> Result<_, String> {
        let styles = styles_from(&account_rows(&pool, user_id)?);
        let labels = label_assignments(&pool, user_id)?;
        // The id is the canonical address. A legacy link carried the normalised
        // subject instead; both end in the same grouped conversation.
        let conversation = match Uuid::parse_str(&thread_id) {
            Ok(id) if is_conversation_id(id) => conversation_messages(&pool, user_id, id)?,
            _ => conversation_by_subject(&pool, user_id, &thread_id)?,
        };
        // Opening a conversation reads it: the same choice the actions make —
        // the whole conversation, never a single message.
        match conversation {
            Some((mut summary, mut messages)) => {
                if summary.is_unread() {
                    mark_conversation_read(&pool, &summary)?;
                    summary.unread_count = 0;
                    for message in &mut messages {
                        message.is_read = true;
                    }
                }
                let chips = for_messages(&labels, &summary.message_ids);
                // #3827 — the forward quote lists the original files. The
                // names are not stored, so the newest messages with
                // attachments are read here (a bounded number; a mailbox
                // hiccup omits the names, never the thread).
                let mut attachment_names: HashMap<Uuid, Vec<String>> = HashMap::new();
                for message in messages
                    .iter()
                    .rev()
                    .filter(|message| message.has_attachments)
                    .take(12)
                {
                    match crate::attachments::list_for_message(
                        &pool,
                        message.account_id,
                        &message.folder,
                        message.uid,
                    ) {
                        Ok(found) => {
                            let names: Vec<String> = found
                                .into_iter()
                                .map(|attachment| attachment.filename.trim().to_string())
                                .filter(|name| !name.is_empty())
                                .collect();
                            if !names.is_empty() {
                                attachment_names.insert(message.id, names);
                            }
                        }
                        Err(e) => log::warn!(
                            "Could not list attachments for message {}: {e}",
                            message.id
                        ),
                    }
                }
                Ok((styles, Some((summary, messages, chips, attachment_names))))
            }
            None => Ok((styles, None)),
        }
    })
    .await
    .map_err(|e| ThreadError(format!("Task error: {e}")))?
    .map_err(ThreadError)?;

    let (styles, conversation) = loaded;
    match conversation {
        Some((summary, messages, chips, attachment_names)) => Ok(axum::response::Html(detail_html(
            &summary,
            &messages,
            &styles,
            &folder,
            &chips,
            &attachment_names,
        ))),
        None => Ok(axum::response::Html(empty_state(
            "mail-thread-empty",
            "No messages in this conversation",
        ))),
    }
}

pub struct ThreadError(pub String);

impl IntoResponse for ThreadError {
    fn into_response(self) -> axum::response::Response {
        (axum::http::StatusCode::INTERNAL_SERVER_ERROR, self.0).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_conversation_id_is_addressable_and_a_subject_is_not() {
        let conversation = crate::conversation::conversation_id(Uuid::nil(), "h:a@x.com");
        assert!(is_conversation_id(conversation));
        assert!(!is_conversation_id(Uuid::new_v4()));
    }

    #[test]
    fn the_scan_limit_is_positive() {
        assert!(crate::conversation_store::CONVERSATION_SCAN_LIMIT > 0);
    }
}
