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

use crate::conversation_errors::ConversationError;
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
) -> std::result::Result<ConversationResponse, ConversationError> {
    if !participants_within_limit(req.participants.len()) {
        return Err(ConversationError::InvalidRoomSetting);
    }
    let name = req.name.trim();
    if name.is_empty() {
        return Err(ConversationError::InvalidRoomSetting);
    }
    let visibility = match req.visibility.as_deref() {
        Some(value) if crate::room_store::valid_visibility(value) => value,
        Some(_) => return Err(ConversationError::InvalidRoomSetting),
        None if req.is_private.unwrap_or(false) => "private",
        None => "public",
    };
    let join_policy = match req.join_policy.as_deref() {
        Some(value) if crate::room_store::valid_join_policy(value) => {
            crate::room_store::normalized_join_policy(visibility, value)
        }
        Some(_) => return Err(ConversationError::InvalidRoomSetting),
        None => crate::room_store::normalized_join_policy(visibility, "open"),
    };
    let bot_id = resolve_effective_bot_id(pool, bot_id);
    let org_id = caller_org.or_else(|| bot_org(pool, bot_id));
    let slug = room_slug(pool, org_id, req.slug.as_deref(), name);
    let conversation_id = Uuid::new_v4();
    let now = Utc::now();
    let conversation_type = req
        .conversation_type
        .clone()
        .unwrap_or_else(|| "group".to_string());
    let is_private = visibility == "private";
    let default_channel = req
        .default_channel
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("general");

    let mut conn = pool.get().map_err(db_conv_error)?;

    // Name uniqueness per org. Archived rooms do not reserve their name.
    #[derive(diesel::QueryableByName)]
    struct DuplicateRow {
        #[diesel(sql_type = DieselUuid)]
        id: Uuid,
    }
    let duplicate = sql_query(
        "SELECT id FROM meet_conversations
         WHERE archived_at IS NULL AND lower(name) = lower($1)
           AND COALESCE(org_id, '00000000-0000-0000-0000-000000000000'::uuid)
               = COALESCE($2, '00000000-0000-0000-0000-000000000000'::uuid)
         LIMIT 1",
    )
    .bind::<Text, _>(name)
    .bind::<Nullable<DieselUuid>, _>(org_id)
    .get_result::<DuplicateRow>(&mut conn)
    .optional()
    .map_err(db_conv_error)?;
    if duplicate.is_some() {
        return Err(ConversationError::RoomNameTaken);
    }

    // `org_id`/`branch_id` come from the bot that owns the room, so every
    // later read can filter on the tenant (#3149).
    sql_query(
        "INSERT INTO meet_conversations
            (id, bot_id, name, slug, description, icon, color, conversation_type,
             is_private, visibility, join_policy, default_channel, owner_id,
             created_by, org_id, branch_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14,
            COALESCE($15, (SELECT org_id FROM bots WHERE id = $2)),
            CASE WHEN $15 IS NULL THEN (SELECT branch_id FROM bots WHERE id = $2) ELSE NULL END)",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(bot_id)
    .bind::<Text, _>(name)
    .bind::<Nullable<Text>, _>(slug.as_deref())
    .bind::<Nullable<Text>, _>(req.description.as_deref())
    .bind::<Nullable<Text>, _>(req.icon.as_deref())
    .bind::<Nullable<Text>, _>(req.color.as_deref())
    .bind::<Text, _>(&conversation_type)
    .bind::<Bool, _>(is_private)
    .bind::<Text, _>(visibility)
    .bind::<Text, _>(join_policy)
    .bind::<Text, _>(default_channel)
    .bind::<Nullable<DieselUuid>, _>(Some(creator_id))
    .bind::<Nullable<DieselUuid>, _>(Some(creator_id))
    .bind::<Nullable<DieselUuid>, _>(org_id)
    .execute(&mut conn)
    .map_err(db_conv_error)?;

    // The creator is always a member, including the nil principal used by a
    // single-user desktop install.
    sql_query(
        "INSERT INTO meet_conversation_members (conversation_id, user_id, role)
         VALUES ($1, $2, 'owner') ON CONFLICT (conversation_id, user_id) DO NOTHING",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(creator_id)
    .execute(&mut conn)
    .map_err(db_conv_error)?;

    let mut member_ids: Vec<Uuid> = Vec::new();
    for participant in &req.participants {
        if *participant == creator_id || member_ids.contains(participant) {
            continue;
        }
        sql_query(
            "INSERT INTO meet_conversation_members (conversation_id, user_id, role)
             VALUES ($1, $2, 'member') ON CONFLICT (conversation_id, user_id) DO NOTHING",
        )
        .bind::<DieselUuid, _>(conversation_id)
        .bind::<DieselUuid, _>(*participant)
        .execute(&mut conn)
        .map_err(db_conv_error)?;
        member_ids.push(*participant);
    }
    // #3147 — initial directory groups expand to their current members. The
    // group remains the source of truth for later sync, not a snapshot rule.
    for group_id in &req.group_ids {
        sql_query(
            "INSERT INTO meet_conversation_members (conversation_id, user_id, role)
             SELECT $1, ug.user_id, 'member' FROM rbac_user_groups ug
             WHERE ug.group_id = $2
             ON CONFLICT (conversation_id, user_id) DO NOTHING",
        )
        .bind::<DieselUuid, _>(conversation_id)
        .bind::<DieselUuid, _>(*group_id)
        .execute(&mut conn)
        .map_err(db_conv_error)?;
    }

    drop(conn);
    crate::channel_store::ensure_general(pool, conversation_id, Some(creator_id)).await?;
    crate::room_store::record_room_created(
        pool,
        conversation_id,
        creator_id,
        serde_json::json!({
            "name": name,
            "visibility": visibility,
            "join_policy": join_policy,
            "default_channel": default_channel,
            "group_ids": req.group_ids,
        }),
    )
    .await?;

    let participant_count = sql_query(
        "SELECT COUNT(*)::bigint AS count FROM meet_conversation_members
         WHERE conversation_id = $1 AND status = 'active'",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .get_result::<CountRow>(&mut pool.get().map_err(db_conv_error)?)
    .map(|row| row.count.max(0) as u32)
    .unwrap_or(0);

    Ok(ConversationResponse {
        id: conversation_id,
        name: name.to_string(),
        description: req.description.clone(),
        conversation_type,
        is_private,
        participant_count,
        unread_count: 0,
        mention_count: 0,
        created_by: creator_id,
        created_at: now,
        updated_at: now,
        last_message: None,
        slug,
        icon: req.icon.clone(),
        color: req.color.clone(),
        visibility: visibility.to_string(),
        join_policy: join_policy.to_string(),
        default_channel: default_channel.to_string(),
        owner_id: Some(creator_id),
        archived_at: None,
        post_policy: "everyone".to_string(),
        invite_policy: "moderator".to_string(),
        channel_policy: "moderator".to_string(),
        retention_days: None,
        notification_default: "mentions".to_string(),
    })
}

#[derive(diesel::QueryableByName)]
struct CountRow {
    #[diesel(sql_type = diesel::sql_types::Int8)]
    count: i64,
}

fn db_conv_error(error: impl std::fmt::Display) -> ConversationError {
    log::error!("meet conversation store error: {error}");
    ConversationError::Internal
}

fn bot_org(pool: &DbPool, bot_id: Uuid) -> Option<Uuid> {
    let mut conn = pool.get().ok()?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = Nullable<DieselUuid>)]
        org_id: Option<Uuid>,
    }
    sql_query("SELECT org_id FROM bots WHERE id = $1")
        .bind::<DieselUuid, _>(bot_id)
        .get_result::<Row>(&mut conn)
        .optional()
        .ok()
        .flatten()
        .and_then(|row| row.org_id)
}

/// Unique slug per org. A collision adds a short id suffix instead of failing
/// creation; the caller-supplied slug is honoured when it is free.
fn room_slug(pool: &DbPool, org_id: Option<Uuid>, requested: Option<&str>, name: &str) -> Option<String> {
    let base = requested
        .map(crate::room_store::slugify)
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| crate::room_store::slugify(name));
    let mut conn = pool.get().ok()?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Int8)]
        count: i64,
    }
    let exists = |conn: &mut PgConnection, candidate: &str| -> bool {
        sql_query(
            "SELECT COUNT(*)::bigint AS count FROM meet_conversations
             WHERE lower(slug) = lower($1)
               AND COALESCE(org_id, '00000000-0000-0000-0000-000000000000'::uuid)
                   = COALESCE($2, '00000000-0000-0000-0000-000000000000'::uuid)",
        )
        .bind::<Text, _>(candidate)
        .bind::<Nullable<DieselUuid>, _>(org_id)
        .get_result::<Row>(conn)
        .map(|row| row.count > 0)
        .unwrap_or(true)
    };
    if !exists(&mut conn, &base) {
        return Some(base);
    }
    Some(format!("{base}-{}", &Uuid::new_v4().simple().to_string()[..8]))
}

#[derive(diesel::QueryableByName)]
pub struct ConversationListRow {
    #[diesel(sql_type = DieselUuid)]
    pub id: Uuid,
    #[diesel(sql_type = Text)]
    pub name: String,
    #[diesel(sql_type = Nullable<Text>)]
    pub description: Option<String>,
    #[diesel(sql_type = Text)]
    pub conversation_type: String,
    #[diesel(sql_type = Bool)]
    pub is_private: bool,
    #[diesel(sql_type = DieselUuid)]
    pub created_by: Uuid,
    #[diesel(sql_type = Timestamptz)]
    pub created_at: DateTime<Utc>,
    #[diesel(sql_type = Timestamptz)]
    pub updated_at: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Int8)]
    pub participant_count: i64,
    #[diesel(sql_type = diesel::sql_types::Int8)]
    pub unread_count: i64,
    #[diesel(sql_type = diesel::sql_types::Int8)]
    pub mention_count: i64,
    #[diesel(sql_type = Nullable<diesel::sql_types::Jsonb>)]
    pub last_message: Option<serde_json::Value>,
    #[diesel(sql_type = Nullable<Text>)]
    pub slug: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    pub icon: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    pub color: Option<String>,
    #[diesel(sql_type = Text)]
    pub visibility: String,
    #[diesel(sql_type = Text)]
    pub join_policy: String,
    #[diesel(sql_type = Text)]
    pub default_channel: String,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    pub owner_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub archived_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Text)]
    pub post_policy: String,
    #[diesel(sql_type = Text)]
    pub invite_policy: String,
    #[diesel(sql_type = Text)]
    pub channel_policy: String,
    #[diesel(sql_type = Nullable<diesel::sql_types::Int4>)]
    pub retention_days: Option<i32>,
    #[diesel(sql_type = Text)]
    pub notification_default: String,
}

/// Row-to-response is shared by the room list and the single-room read so a
/// new field cannot drift between the two surfaces.
pub fn room_response(row: ConversationListRow) -> ConversationResponse {
    ConversationResponse {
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
        slug: row.slug,
        icon: row.icon,
        color: row.color,
        visibility: row.visibility,
        join_policy: row.join_policy,
        default_channel: row.default_channel,
        owner_id: row.owner_id,
        archived_at: row.archived_at,
        post_policy: row.post_policy,
        invite_policy: row.invite_policy,
        channel_policy: row.channel_policy,
        retention_days: row.retention_days,
        notification_default: row.notification_default,
    }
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
            c.slug, c.icon, c.color, c.visibility, c.join_policy, c.default_channel,
            c.owner_id, c.archived_at, c.post_policy, c.invite_policy, c.channel_policy,
            c.retention_days, c.notification_default,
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
         WHERE c.archived_at IS NULL AND c.deleted_at IS NULL
           AND (
             NOT EXISTS (SELECT 1 FROM meet_conversation_members g
                         WHERE g.user_id = $1 AND g.status = 'active' AND g.role = 'guest')
             OR m.role = 'guest'
           )
           AND ($2::uuid IS NULL OR c.org_id IS NULL OR c.org_id = $2)
           AND ($3::uuid IS NULL OR c.branch_id IS NULL OR c.branch_id = $3)
         ORDER BY c.updated_at DESC LIMIT 100",
    )
    .bind::<DieselUuid, _>(user_id)
    .bind::<Nullable<DieselUuid>, _>(org_id)
    .bind::<Nullable<DieselUuid>, _>(branch_id)
    .get_results(&mut conn)?;

    Ok(rows.into_iter().map(room_response).collect())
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
    let changed = sql_query(
        "INSERT INTO meet_conversation_members (conversation_id, user_id, display_name, role, status)
         VALUES ($1, $2, $3, 'member', 'active')
         ON CONFLICT (conversation_id, user_id)
         DO UPDATE SET status = 'active', left_at = NULL, joined_at = NOW()",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(req.user_id)
    .bind::<Nullable<Text>, _>(req.display_name.as_deref())
    .execute(&mut conn)?;
    drop(conn);

    // #3147 — a join is a membership change and belongs in the audit even when
    // it comes from the open-join path rather than an owner's action.
    if changed > 0 {
        crate::room_store::record_member_join(
            pool,
            conversation_id,
            req.user_id,
            serde_json::json!({ "via": "open" }),
        )
        .await
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    }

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
) -> std::result::Result<SuccessResponse, ConversationError> {
    // #3147 — the last owner cannot leave; room_store enforces that and writes
    // the membership audit row.
    crate::room_store::leave_room(pool, conversation_id, req.user_id).await?;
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
        "SELECT cm.user_id,
                COALESCE(NULLIF(cm.display_name, ''),
                         NULLIF(split_part(u.email, '@', 1), ''),
                         NULLIF(u.username, '')) AS display_name,
                cm.role, cm.status, cm.joined_at
         FROM meet_conversation_members cm
         LEFT JOIN users u ON u.id = cm.user_id
         WHERE cm.conversation_id = $1 AND cm.status = 'active'
         ORDER BY cm.joined_at",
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
