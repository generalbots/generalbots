//! Room moderation actions and metadata-only audit records (#3152).

use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Nullable, Text, Uuid as DieselUuid};
use uuid::Uuid;

use crate::conversation_access::MemberRole;
use crate::conversation_attachments::retained_attachments;
use crate::conversation_errors::ConversationError;
use crate::conversation_messages::internal;
use crate::conversation_store::DbPool;
use crate::conversation_types::DeleteMessageResponse;

#[derive(diesel::QueryableByName)]
struct AttachmentRow {
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    attachments: serde_json::Value,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    sender_id: Option<Uuid>,
}

/// Tombstones a message and records the actor and supplied reason atomically.
/// Message content is deliberately excluded from the audit row.
pub async fn delete_message(
    pool: &DbPool,
    conversation_id: Uuid,
    message_id: Uuid,
    actor_id: Uuid,
    role: MemberRole,
    reason: &str,
) -> Result<DeleteMessageResponse, ConversationError> {
    let reason = reason.trim();
    if reason.is_empty() || reason.len() > 500 {
        return Err(ConversationError::EmptyBody);
    }
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    conn.transaction::<DeleteMessageResponse, ConversationError, _>(|conn| {
        let row = sql_query(
            "SELECT attachments, sender_id FROM meet_conversation_messages
             WHERE id = $1 AND conversation_id = $2 AND is_deleted = FALSE FOR UPDATE",
        )
        .bind::<DieselUuid, _>(message_id)
        .bind::<DieselUuid, _>(conversation_id)
        .get_result::<AttachmentRow>(conn)
        .optional()
        .map_err(|e| internal(&e))?
        .ok_or(ConversationError::UnknownMessage)?;

        let author = row.sender_id;
        if author != Some(actor_id) && !role.can_moderate() {
            return Err(ConversationError::NotAuthor);
        }
        diesel::sql_query(
            "UPDATE meet_conversation_messages SET content = '', is_deleted = TRUE,
             deleted_at = NOW(), deleted_by = $1, is_pinned = FALSE, updated_at = NOW()
             WHERE id = $2 AND conversation_id = $3",
        )
        .bind::<DieselUuid, _>(actor_id)
        .bind::<DieselUuid, _>(message_id)
        .bind::<DieselUuid, _>(conversation_id)
        .execute(conn)
        .map_err(|e| internal(&e))?;
        sql_query(
            "INSERT INTO meet_moderation_audit
             (conversation_id, actor_id, target_id, message_id, action, reason)
             VALUES ($1, $2, $3, $4, 'message_deleted', $5)",
        )
        .bind::<DieselUuid, _>(conversation_id)
        .bind::<DieselUuid, _>(actor_id)
        .bind::<Nullable<DieselUuid>, _>(author)
        .bind::<DieselUuid, _>(message_id)
        .bind::<Text, _>(reason)
        .execute(conn)
        .map_err(|e| internal(&e))?;
        let files: Vec<String> = serde_json::from_value(row.attachments).unwrap_or_default();
        Ok(DeleteMessageResponse {
            success: true,
            message_key: "meet-message-deleted".to_string(),
            retained_attachments: retained_attachments(&files),
        })
    })
}
