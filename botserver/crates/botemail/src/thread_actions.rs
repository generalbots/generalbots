//! Conversation-wide actions (#3232): read/unread, star and archive.
//!
//! The choice, stated once: an action applied to a conversation applies to
//! every message of it, in every folder of that account. A conversation can
//! therefore never be left half-archived or half-read, and the counts in the
//! list always match the rows in the pane. Opening a conversation marks it
//! read with the same rule. There is no per-message action in the conversation
//! view for that reason.

use axum::{
    extract::{Path, Query, State},
    response::Html,
};
use diesel::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

use crate::conversation_render::empty_state;
use crate::conversation_store::conversation_messages;
use crate::models::{extract_user_from_session, AppState};

/// What to do with every message of the conversation.
#[derive(Debug, Clone, Copy)]
enum ThreadAction {
    Read(bool),
    Flag(bool),
    Archive,
}

fn folder_param(params: &HashMap<String, String>) -> String {
    params
        .get("folder")
        .cloned()
        .unwrap_or_else(|| "inbox".to_string())
}

fn bool_param(params: &HashMap<String, String>, key: &str) -> bool {
    params.get(key).map(|value| value != "false").unwrap_or(true)
}

/// Applies `action` to the whole conversation and answers the refreshed list,
/// so the unread/starred/archive state updates without a second request.
async fn update_conversation(
    state: &Arc<AppState>,
    user_id: Uuid,
    conversation: Uuid,
    action: ThreadAction,
    folder: &str,
) -> Html<String> {
    let pool = state.pool.clone();
    let outcome = tokio::task::spawn_blocking(move || -> Result<bool, String> {
        let Some((summary, _)) = conversation_messages(&pool, user_id, conversation)? else {
            return Ok(false);
        };
        let ids = summary.message_ids;
        let mut conn = pool.get().map_err(|e| format!("DB pool error: {e}"))?;
        match action {
            ThreadAction::Read(read) => diesel::sql_query(
                "UPDATE email_messages SET is_read = $1 \
                 WHERE id = ANY($2) AND account_id = $3",
            )
            .bind::<diesel::sql_types::Bool, _>(read)
            .bind::<diesel::sql_types::Array<diesel::sql_types::Uuid>, _>(&ids)
            .bind::<diesel::sql_types::Uuid, _>(summary.account_id)
            .execute(&mut conn),
            ThreadAction::Flag(flagged) => diesel::sql_query(
                "UPDATE email_messages SET is_flagged = $1 \
                 WHERE id = ANY($2) AND account_id = $3",
            )
            .bind::<diesel::sql_types::Bool, _>(flagged)
            .bind::<diesel::sql_types::Array<diesel::sql_types::Uuid>, _>(&ids)
            .bind::<diesel::sql_types::Uuid, _>(summary.account_id)
            .execute(&mut conn),
            ThreadAction::Archive => diesel::sql_query(
                "UPDATE email_messages SET folder = 'archive' \
                 WHERE id = ANY($1) AND account_id = $2",
            )
            .bind::<diesel::sql_types::Array<diesel::sql_types::Uuid>, _>(&ids)
            .bind::<diesel::sql_types::Uuid, _>(summary.account_id)
            .execute(&mut conn),
        }
        .map_err(|e| format!("Conversation update failed: {e}"))?;
        Ok(true)
    })
    .await;

    match outcome {
        Ok(Ok(true)) => {
            crate::handlers::htmx::render_mail_list(state, user_id, folder).await
        }
        Ok(Ok(false)) => Html(empty_state(
            "mail-thread-empty",
            "No messages in this conversation",
        )),
        Ok(Err(error)) => {
            log::warn!("Conversation action failed: {error}");
            Html(empty_state(
                "mail-thread-action-failed",
                "The conversation could not be updated",
            ))
        }
        Err(error) => {
            log::warn!("Conversation action task failed: {error}");
            Html(empty_state(
                "mail-thread-action-failed",
                "The conversation could not be updated",
            ))
        }
    }
}

fn parse_conversation(raw: &str) -> Option<Uuid> {
    Uuid::parse_str(raw)
        .ok()
        .filter(|id| crate::conversation::is_conversation_id(*id))
}

pub async fn mark_thread_read(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Path(conversation): Path<String>,
    Query(params): Query<HashMap<String, String>>,
) -> Html<String> {
    let user_id = match extract_user_from_session(&headers) {
        Ok(id) => id,
        Err(_) => {
            return Html(empty_state(
                "mail-thread-signin-required",
                "Sign in to change this conversation",
            ))
        }
    };
    let Some(conversation) = parse_conversation(&conversation) else {
        return Html(empty_state(
            "mail-thread-empty",
            "No messages in this conversation",
        ));
    };
    let read = bool_param(&params, "read");
    let folder = folder_param(&params);
    update_conversation(&state, user_id, conversation, ThreadAction::Read(read), &folder).await
}

pub async fn flag_thread(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Path(conversation): Path<String>,
    Query(params): Query<HashMap<String, String>>,
) -> Html<String> {
    let user_id = match extract_user_from_session(&headers) {
        Ok(id) => id,
        Err(_) => {
            return Html(empty_state(
                "mail-thread-signin-required",
                "Sign in to change this conversation",
            ))
        }
    };
    let Some(conversation) = parse_conversation(&conversation) else {
        return Html(empty_state(
            "mail-thread-empty",
            "No messages in this conversation",
        ));
    };
    let flagged = bool_param(&params, "flagged");
    let folder = folder_param(&params);
    update_conversation(
        &state,
        user_id,
        conversation,
        ThreadAction::Flag(flagged),
        &folder,
    )
    .await
}

pub async fn archive_thread(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Path(conversation): Path<String>,
    Query(params): Query<HashMap<String, String>>,
) -> Html<String> {
    let user_id = match extract_user_from_session(&headers) {
        Ok(id) => id,
        Err(_) => {
            return Html(empty_state(
                "mail-thread-signin-required",
                "Sign in to change this conversation",
            ))
        }
    };
    let Some(conversation) = parse_conversation(&conversation) else {
        return Html(empty_state(
            "mail-thread-empty",
            "No messages in this conversation",
        ));
    };
    let folder = folder_param(&params);
    update_conversation(&state, user_id, conversation, ThreadAction::Archive, &folder).await
}

#[cfg(test)]
mod tests {
    use super::{bool_param, folder_param};
    use std::collections::HashMap;

    #[test]
    fn the_defaults_are_read_star_and_the_inbox() {
        let params = HashMap::new();
        assert!(bool_param(&params, "read"));
        assert!(bool_param(&params, "flagged"));
        assert_eq!(folder_param(&params), "inbox");
    }

    #[test]
    fn an_explicit_false_turns_the_action_off() {
        let mut params = HashMap::new();
        params.insert("read".to_string(), "false".to_string());
        params.insert("folder".to_string(), "sent".to_string());
        assert!(!bool_param(&params, "read"));
        assert_eq!(folder_param(&params), "sent");
    }
}
