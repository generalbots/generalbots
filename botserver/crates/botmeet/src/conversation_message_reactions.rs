//! Reaction toggling for meet messages (#3149). One row per
//! (message, user, reaction): the same call adds or removes, so a double click
//! can never inflate a count.

use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Int8, Text, Uuid as DieselUuid};
use uuid::Uuid;

use crate::conversation_errors::ConversationError;
use crate::conversation_messages::{internal, load_row};
use crate::conversation_store::DbPool;
use crate::conversation_threads::reaction_summaries;
use crate::conversation_types::{ReactionResponse, ReactionSummary};

/// Matches the reaction column width in migration `6.5.58`.
pub const MAX_REACTION_LEN: usize = 64;

#[derive(diesel::QueryableByName)]
struct CountRow {
    #[diesel(sql_type = Int8)]
    c: i64,
}

/// Toggles one reaction and returns the fresh per-emoji counts.
pub async fn toggle_reaction(
    pool: &DbPool,
    conversation_id: Uuid,
    message_id: Uuid,
    user_id: Uuid,
    reaction: &str,
) -> Result<Vec<ReactionSummary>, ConversationError> {
    let reaction = reaction.trim();
    if reaction.is_empty() || reaction.len() > MAX_REACTION_LEN {
        return Err(ConversationError::InvalidReaction);
    }
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    let exists: i64 = sql_query(
        "SELECT COUNT(*)::bigint AS c FROM meet_conversation_messages \
         WHERE id = $1 AND conversation_id = $2 AND is_deleted = FALSE",
    )
    .bind::<DieselUuid, _>(message_id)
    .bind::<DieselUuid, _>(conversation_id)
    .get_result::<CountRow>(&mut conn)
    .map_err(|e| internal(&e))?
    .c;
    if exists == 0 {
        return Err(ConversationError::UnknownMessage);
    }
    let mine: i64 = sql_query(
        "SELECT COUNT(*)::bigint AS c FROM meet_conversation_reactions
         WHERE message_id = $1 AND user_id = $2 AND reaction = $3",
    )
    .bind::<DieselUuid, _>(message_id)
    .bind::<DieselUuid, _>(user_id)
    .bind::<Text, _>(reaction)
    .get_result::<CountRow>(&mut conn)
    .map_err(|e| internal(&e))?
    .c;
    if mine > 0 {
        sql_query(
            "DELETE FROM meet_conversation_reactions
             WHERE message_id = $1 AND user_id = $2 AND reaction = $3",
        )
        .bind::<DieselUuid, _>(message_id)
        .bind::<DieselUuid, _>(user_id)
        .bind::<Text, _>(reaction)
        .execute(&mut conn)
        .map_err(|e| internal(&e))?;
    } else {
        sql_query(
            "INSERT INTO meet_conversation_reactions (message_id, user_id, reaction)
             VALUES ($1, $2, $3) ON CONFLICT (message_id, user_id, reaction) DO NOTHING",
        )
        .bind::<DieselUuid, _>(message_id)
        .bind::<DieselUuid, _>(user_id)
        .bind::<Text, _>(reaction)
        .execute(&mut conn)
        .map_err(|e| internal(&e))?;
    }
    let row = load_row(&mut conn, conversation_id, message_id)?;
    let reactions: Vec<ReactionResponse> =
        serde_json::from_value(row.reactions).unwrap_or_default();
    Ok(reaction_summaries(&reactions))
}
