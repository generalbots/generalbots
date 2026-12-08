//! DB-backed store for standalone meet group conversations.
//!
//! Backs the `/conversations/*` endpoints. Each operation is a small bound
//! SQL statement scoped by `conversation_id`; callers pass a `DbPool` and run
//! the async fns inside `tokio::task::spawn_blocking`.

use anyhow::Result;
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Bool, Nullable, Text, Timestamptz, Uuid as DieselUuid};
use uuid::Uuid;

use crate::conversations::{
    ConversationResponse, CreateConversationRequest, JoinConversationRequest,
    LeaveConversationRequest, ParticipantResponse, SuccessResponse,
};
use crate::conversation_errors::ConversationError;
use crate::conversation_types::PostingPolicyResponse;

pub use botlib::db_pool::DbPool;
pub type PgConnection = diesel::PgConnection;

pub async fn get_posting_policy(
    pool: &DbPool,
    conversation_id: Uuid,
) -> Result<PostingPolicyResponse, ConversationError> {
    let mut conn = pool.get().map_err(|e| {
        log::error!("meet posting policy connection failed: {e}");
        ConversationError::Internal
    })?;
    #[derive(diesel::QueryableByName)]
    struct PolicyRow {
        #[diesel(sql_type = Text)]
        posting_policy: String,
    }
    let row = sql_query("SELECT posting_policy FROM meet_conversations WHERE id = $1")
        .bind::<DieselUuid, _>(conversation_id)
        .get_result::<PolicyRow>(&mut conn)
        .optional()
        .map_err(|e| {
            log::error!("meet posting policy read failed: {e}");
            ConversationError::Internal
        })?
        .ok_or(ConversationError::UnknownRoom)?;
    Ok(PostingPolicyResponse { conversation_id, posting_policy: row.posting_policy })
}

pub async fn set_posting_policy(
    pool: &DbPool,
    conversation_id: Uuid,
    policy: &str,
) -> Result<PostingPolicyResponse, ConversationError> {
    if policy != "everyone" && policy != "moderators" {
        return Err(ConversationError::InvalidJoinPolicy);
    }
    let mut conn = pool.get().map_err(|e| {
        log::error!("meet posting policy connection failed: {e}");
        ConversationError::Internal
    })?;
    let updated = sql_query("UPDATE meet_conversations SET posting_policy = $2 WHERE id = $1")
        .bind::<DieselUuid, _>(conversation_id)
        .bind::<Text, _>(policy)
        .execute(&mut conn)
        .map_err(|e| {
            log::error!("meet posting policy update failed: {e}");
            ConversationError::Internal
        })?;
    if updated == 0 { return Err(ConversationError::UnknownRoom); }
    Ok(PostingPolicyResponse { conversation_id, posting_policy: policy.to_string() })
}

/// Resolves a nil bot id to the default bot so requests without an explicit
/// bot still persist to a real row (mirrors the pattern in botautotask).
pub fn resolve_effective_bot_id(pool: &DbPool, bot_id: Uuid) -> Uuid {
    if bot_id != Uuid::nil() {
        return bot_id;
    }
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(_) => return bot_id,
    };
    #[derive(diesel::QueryableByName)]
    struct BotIdRow {
        #[diesel(sql_type = DieselUuid)]
        id: Uuid,
    }
    sql_query("SELECT id FROM bots WHERE name = 'default' AND is_active = true LIMIT 1")
        .get_result::<BotIdRow>(&mut conn)
        .optional()
        .ok()
        .flatten()
        .map(|r| r.id)
        .unwrap_or(bot_id)
}

/// #2782 — cap members at conversation creation. Without this, one request
/// holds a DB connection while issuing one INSERT per participant (tens of
/// thousands of UUIDs fit in axum's JSON body limit).
pub const MAX_PARTICIPANTS_PER_CONVERSATION: usize = 1000;

/// Pure guard so the limit is unit-testable without a database.
pub fn participants_within_limit(count: usize) -> bool {
    count <= MAX_PARTICIPANTS_PER_CONVERSATION
}

pub async fn create_conversation(
    pool: &DbPool,
    bot_id: Uuid,
    req: &CreateConversationRequest,
    creator_id: Uuid,
    caller_org: Option<Uuid>,
) -> Result<ConversationResponse> {
    if !participants_within_limit(req.participants.len()) {
        return Err(anyhow::anyhow!(
            "too many participants: {} (max {MAX_PARTICIPANTS_PER_CONVERSATION})",
            req.participants.len()
        ));
    }
    let bot_id = resolve_effective_bot_id(pool, bot_id);
    let now = Utc::now();
    let conversation_id = Uuid::new_v4();

    let conversation_type = req
        .conversation_type
        .clone()
        .unwrap_or_else(|| "group".to_string());
    let is_private = req.is_private.unwrap_or(false);

    let mut conn = pool.get()?;
    // `org_id`/`branch_id` come from the bot that owns the room, so every
    // later read can filter on the tenant (#3149).
    sql_query(
        "INSERT INTO meet_conversations
            (id, bot_id, name, description, conversation_type, is_private, created_by,
             org_id, branch_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7,
            COALESCE($8, (SELECT org_id FROM bots WHERE id = $2)),
            CASE WHEN $8 IS NULL THEN (SELECT branch_id FROM bots WHERE id = $2) ELSE NULL END)",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(bot_id)
    .bind::<Text, _>(&req.name)
    .bind::<Nullable<Text>, _>(req.description.as_deref())
    .bind::<Text, _>(&conversation_type)
    .bind::<Bool, _>(is_private)
    .bind::<Nullable<DieselUuid>, _>(Some(creator_id))
    .bind::<Nullable<DieselUuid>, _>(caller_org)
    .execute(&mut conn)?;

    // The creator is always a member, including the nil principal used by a
    // single-user desktop install.
    sql_query(
        "INSERT INTO meet_conversation_members (conversation_id, user_id, role)
         VALUES ($1, $2, 'owner') ON CONFLICT (conversation_id, user_id) DO NOTHING",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(creator_id)
    .execute(&mut conn)?;

    for participant in &req.participants {
        sql_query(
            "INSERT INTO meet_conversation_members (conversation_id, user_id, role)
             VALUES ($1, $2, 'member') ON CONFLICT (conversation_id, user_id) DO NOTHING",
        )
        .bind::<DieselUuid, _>(conversation_id)
        .bind::<DieselUuid, _>(*participant)
        .execute(&mut conn)?;
    }

    let mut member_ids: Vec<Uuid> = req.participants.clone();
    if !member_ids.contains(&creator_id) {
        member_ids.push(creator_id);
    }

    Ok(ConversationResponse {
        id: conversation_id,
        name: req.name.clone(),
        description: req.description.clone(),
        conversation_type,
        is_private,
        participant_count: member_ids.len() as u32,
        unread_count: 0,
        mention_count: 0,
        created_by: creator_id,
        created_at: now,
        updated_at: now,
        last_message: None,
    })
}

#[derive(diesel::QueryableByName)]
struct ConversationListRow {
    #[diesel(sql_type = DieselUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Nullable<Text>)]
    description: Option<String>,
    #[diesel(sql_type = Text)]
    conversation_type: String,
    #[diesel(sql_type = Bool)]
    is_private: bool,
    #[diesel(sql_type = DieselUuid)]
    created_by: Uuid,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
    #[diesel(sql_type = Timestamptz)]
    updated_at: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Int8)]
    participant_count: i64,
    #[diesel(sql_type = diesel::sql_types::Int8)]
    unread_count: i64,
    #[diesel(sql_type = diesel::sql_types::Int8)]
    mention_count: i64,
    #[diesel(sql_type = Nullable<diesel::sql_types::Jsonb>)]
    last_message: Option<serde_json::Value>,
}

/// Whether a room is private; `None` when the id is unknown.
pub async fn room_privacy(pool: &DbPool, conversation_id: Uuid) -> Result<Option<bool>> {
    let mut conn = pool.get()?;
    #[derive(diesel::QueryableByName)]
    struct PrivacyRow {
        #[diesel(sql_type = Bool)]
        is_private: bool,
    }
    let row = sql_query("SELECT is_private FROM meet_conversations WHERE id = $1")
        .bind::<DieselUuid, _>(conversation_id)
        .get_result::<PrivacyRow>(&mut conn)
        .optional()?;
    Ok(row.map(|row| row.is_private))
}

/// Rooms the caller is an active member of, newest activity first.
///
/// `scope` carries the tenant; a room from another org/branch is not listed,
/// and the membership join means a non-member never sees the row at all.
pub async fn list_conversations_for_user(
    pool: &DbPool,
    user_id: Uuid,
    org_id: Option<Uuid>,
    branch_id: Option<Uuid>,
) -> Result<Vec<ConversationResponse>> {
    let mut conn = pool.get()?;
    let rows: Vec<ConversationListRow> = sql_query(
        "SELECT c.id, c.name, c.description, c.conversation_type, c.is_private,
                COALESCE(c.created_by, $1) AS created_by, c.created_at, c.updated_at,
            (SELECT COUNT(*)::bigint FROM meet_conversation_members cm
                WHERE cm.conversation_id = c.id AND cm.status = 'active') AS participant_count,
            (SELECT COUNT(*)::bigint FROM meet_conversation_messages msg
                LEFT JOIN meet_conversation_reads rd
                    ON rd.conversation_id = msg.conversation_id AND rd.user_id = $1
                WHERE msg.conversation_id = c.id AND msg.is_deleted = FALSE
                    AND (msg.sender_id IS NULL OR msg.sender_id <> $1)
                    AND (rd.last_read_at IS NULL OR msg.created_at > rd.last_read_at)
            ) AS unread_count,
            (SELECT COUNT(*)::bigint FROM meet_mentions mn
                WHERE mn.conversation_id = c.id AND mn.user_id = $1
                    AND mn.read_at IS NULL AND mn.kind = 'mention'
            ) AS mention_count,
            (SELECT jsonb_build_object(
                        'id', lm.id,
                        'sender_id', COALESCE(lm.sender_id, '00000000-0000-0000-0000-000000000000'::uuid),
                        'content', lm.content,
                        'timestamp', lm.created_at)
                FROM meet_conversation_messages lm
                WHERE lm.conversation_id = c.id AND lm.is_deleted = FALSE
                ORDER BY lm.created_at DESC LIMIT 1) AS last_message
         FROM meet_conversations c
         JOIN meet_conversation_members m
           ON m.conversation_id = c.id AND m.user_id = $1 AND m.status = 'active'
         WHERE ($2::uuid IS NULL OR c.org_id IS NULL OR c.org_id = $2)
           AND ($3::uuid IS NULL OR c.branch_id IS NULL OR c.branch_id = $3)
         ORDER BY c.updated_at DESC LIMIT 100",
    )
    .bind::<DieselUuid, _>(user_id)
    .bind::<Nullable<DieselUuid>, _>(org_id)
    .bind::<Nullable<DieselUuid>, _>(branch_id)
    .get_results(&mut conn)?;

    Ok(rows
        .into_iter()
        .map(|row| ConversationResponse {
            id: row.id,
            name: row.name,
            description: row.description,
            conversation_type: row.conversation_type,
            is_private: row.is_private,
            participant_count: row.participant_count.max(0) as u32,
            unread_count: row.unread_count.max(0) as u32,
            mention_count: row.mention_count.max(0) as u32,
            created_by: row.created_by,
            created_at: row.created_at,
            updated_at: row.updated_at,
            last_message: row
                .last_message
                .and_then(|value| serde_json::from_value(value).ok()),
        })
        .collect())
}

/// Public, active rooms visible in the caller's tenant. Private rooms never
/// enter discovery, and callers do not receive member identities here.
pub async fn discover_public_rooms(
    pool: &DbPool,
    org_id: Uuid,
    branch_id: Option<Uuid>,
    search: &str,
) -> Result<Vec<ConversationResponse>> {
    let mut conn = pool.get()?;
    let rows: Vec<ConversationListRow> = sql_query(
        "SELECT c.id, c.name, c.description, c.conversation_type, c.is_private,
                COALESCE(c.created_by, '00000000-0000-0000-0000-000000000000'::uuid) AS created_by,
                c.created_at, c.updated_at,
                (SELECT COUNT(*)::bigint FROM meet_conversation_members cm
                    WHERE cm.conversation_id = c.id AND cm.status = 'active') AS participant_count,
                0::bigint AS unread_count, 0::bigint AS mention_count,
                NULL::jsonb AS last_message
         FROM meet_conversations c
         WHERE c.is_private = FALSE
           AND c.org_id = $1
           AND (c.branch_id IS NULL OR c.branch_id = $2)
           AND (c.name ILIKE '%' || $3 || '%' OR COALESCE(c.description, '') ILIKE '%' || $3 || '%')
         ORDER BY c.updated_at DESC LIMIT 100",
    )
    .bind::<DieselUuid, _>(org_id)
    .bind::<Nullable<DieselUuid>, _>(branch_id)
    .bind::<Text, _>(search.trim())
    .get_results(&mut conn)?;
    Ok(rows
        .into_iter()
        .map(|row| ConversationResponse {
            id: row.id,
            name: row.name,
            description: row.description,
            conversation_type: row.conversation_type,
            is_private: row.is_private,
            participant_count: row.participant_count.max(0) as u32,
            unread_count: 0,
            mention_count: 0,
            created_by: row.created_by,
            created_at: row.created_at,
            updated_at: row.updated_at,
            last_message: None,
        })
        .collect())
}

pub async fn join_conversation(
    pool: &DbPool,
    conversation_id: Uuid,
    req: &JoinConversationRequest,
) -> Result<SuccessResponse> {
    let mut conn = pool.get()?;
    sql_query(
        "INSERT INTO meet_conversation_members (conversation_id, user_id, display_name, role, status)
         VALUES ($1, $2, $3, 'member', 'active')
         ON CONFLICT (conversation_id, user_id)
         DO UPDATE SET status = 'active', left_at = NULL, joined_at = NOW()",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(req.user_id)
    .bind::<Nullable<Text>, _>(req.display_name.as_deref())
    .execute(&mut conn)?;

    Ok(SuccessResponse {
        success: true,
        message: Some(format!(
            "User {} joined conversation {}",
            req.user_id, conversation_id
        )),
    })
}

pub async fn leave_conversation(
    pool: &DbPool,
    conversation_id: Uuid,
    req: &LeaveConversationRequest,
) -> Result<SuccessResponse> {
    let mut conn = pool.get()?;
    sql_query(
        "UPDATE meet_conversation_members SET status = 'left', left_at = NOW()
         WHERE conversation_id = $1 AND user_id = $2",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(req.user_id)
    .execute(&mut conn)?;

    Ok(SuccessResponse {
        success: true,
        message: Some(format!(
            "User {} left conversation {}",
            req.user_id, conversation_id
        )),
    })
}

#[derive(diesel::QueryableByName)]
struct MemberRow {
    #[diesel(sql_type = DieselUuid)]
    user_id: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    display_name: Option<String>,
    #[diesel(sql_type = Text)]
    role: String,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Timestamptz)]
    joined_at: DateTime<Utc>,
}

pub async fn get_conversation_members(
    pool: &DbPool,
    conversation_id: Uuid,
) -> Result<Vec<ParticipantResponse>> {
    let mut conn = pool.get()?;
    let rows: Vec<MemberRow> = sql_query(
        "SELECT user_id, display_name, role, status, joined_at FROM meet_conversation_members
         WHERE conversation_id = $1 AND status = 'active' ORDER BY joined_at",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .get_results(&mut conn)?;

    Ok(rows
        .into_iter()
        .map(|r| ParticipantResponse {
            user_id: r.user_id,
            username: r
                .display_name
                .clone()
                .unwrap_or_else(|| r.user_id.to_string()),
            display_name: r.display_name,
            role: r.role,
            status: r.status,
            joined_at: r.joined_at,
            is_typing: false,
        })
        .collect())
}

#[cfg(test)]
mod participant_limit_tests {
    use super::{participants_within_limit, MAX_PARTICIPANTS_PER_CONVERSATION};

    #[test]
    fn oversized_participant_list_is_refused() {
        assert!(participants_within_limit(MAX_PARTICIPANTS_PER_CONVERSATION));
        assert!(!participants_within_limit(
            MAX_PARTICIPANTS_PER_CONVERSATION + 1
        ));
        assert!(!participants_within_limit(58_000));
    }
}
