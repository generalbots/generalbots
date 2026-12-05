//! Attachment lifecycle for meet messages (#3149): append Drive objects to a
//! message the caller wrote, and pin. Split from `conversation_messages` for
//! the file-size budget; shares the row mapping and SQL prefix.

use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Jsonb, Uuid as DieselUuid};
use uuid::Uuid;

use crate::conversation_attachments::validate_attachments;
use crate::conversation_errors::ConversationError;
use crate::conversation_messages::{internal, load_row, row_to_response};
use crate::conversation_store::DbPool;
use crate::conversation_types::MessageResponse;

pub async fn append_attachments(
    pool: &DbPool,
    conversation_id: Uuid,
    message_id: Uuid,
    files: &[String],
    author_id: Uuid,
) -> Result<MessageResponse, ConversationError> {
    let validated = validate_attachments(files)?;
    if validated.is_empty() {
        return Err(ConversationError::InvalidAttachment("empty"));
    }
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    let row = load_row(&mut conn, conversation_id, message_id)?;
    if row.sender_id != Some(author_id) {
        return Err(ConversationError::NotAuthor);
    }
    let mut current: Vec<String> = serde_json::from_value(row.attachments).unwrap_or_default();
    for file in validated {
        if !current.contains(&file) {
            current.push(file);
        }
    }
    let value = serde_json::to_value(&current).map_err(|e| internal(&e))?;
    sql_query(
        "UPDATE meet_conversation_messages SET attachments = $1, updated_at = NOW()
         WHERE id = $2 AND conversation_id = $3",
    )
    .bind::<Jsonb, _>(&value)
    .bind::<DieselUuid, _>(message_id)
    .bind::<DieselUuid, _>(conversation_id)
    .execute(&mut conn)
    .map_err(|e| internal(&e))?;
    let row = load_row(&mut conn, conversation_id, message_id)?;
    Ok(row_to_response(row, conversation_id))
}

pub async fn pin_message(
    pool: &DbPool,
    conversation_id: Uuid,
    message_id: Uuid,
) -> Result<(), ConversationError> {
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    sql_query(
        "UPDATE meet_conversation_messages SET is_pinned = TRUE, updated_at = NOW()
         WHERE id = $1 AND conversation_id = $2",
    )
    .bind::<DieselUuid, _>(message_id)
    .bind::<DieselUuid, _>(conversation_id)
    .execute(&mut conn)
    .map_err(|e| internal(&e))?;
    Ok(())
}
