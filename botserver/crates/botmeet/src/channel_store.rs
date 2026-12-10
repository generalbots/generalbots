//! Channels inside persistent Meet rooms (#3148).
//!
//! A channel is a topic stream owned by one room. Public channels are visible
//! to every room member; private channels require a `meet_channel_members` row
//! even for a room moderator. The default `general` channel is created with the
//! room, has `is_default = TRUE`, and cannot be deleted or archived.

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Bool, Int4, Int8, Nullable, Text, Timestamptz, Uuid as DieselUuid};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::conversation_access::MemberRole;
use crate::conversation_errors::ConversationError;
use crate::conversation_store::{DbPool, PgConnection};

pub const GENERAL_NAME: &str = "general";
pub const GENERAL_SLUG: &str = "general";

pub fn valid_posting_policy(value: &str) -> bool {
    matches!(value, "everyone" | "moderator")
}

/// Role + channel policy + archive state decide whether a message may be
/// written. Reactions do not use this rule; they only require read access.
pub fn can_post(role: MemberRole, posting_policy: &str, archived: bool) -> bool {
    if archived || role == MemberRole::Guest {
        return false;
    }
    if posting_policy == "moderator" {
        return role.can_moderate();
    }
    true
}

#[derive(Debug, Serialize)]
pub struct ChannelResponse {
    pub id: Uuid,
    pub room_id: Uuid,
    pub name: String,
    pub slug: String,
    pub topic: Option<String>,
    pub is_private: bool,
    pub posting_policy: String,
    pub position: i32,
    pub is_default: bool,
    pub archived_at: Option<DateTime<Utc>>,
    pub member_count: u32,
    pub unread_count: u32,
    pub is_member: bool,
}

#[derive(Debug, Clone)]
pub struct ChannelAccess {
    pub id: Uuid,
    pub room_id: Uuid,
    pub name: String,
    pub slug: String,
    pub topic: Option<String>,
    pub is_private: bool,
    pub posting_policy: String,
    pub is_default: bool,
    pub archived: bool,
    pub is_member: bool,
}

impl ChannelAccess {
    pub fn can_post(&self, role: MemberRole) -> bool {
        can_post(role, &self.posting_policy, self.archived)
    }
}

#[derive(diesel::QueryableByName)]
struct ChannelRow {
    #[diesel(sql_type = DieselUuid)]
    id: Uuid,
    #[diesel(sql_type = DieselUuid)]
    room_id: Uuid,
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Text)]
    slug: String,
    #[diesel(sql_type = Nullable<Text>)]
    topic: Option<String>,
    #[diesel(sql_type = Bool)]
    is_private: bool,
    #[diesel(sql_type = Text)]
    posting_policy: String,
    #[diesel(sql_type = Int4)]
    position: i32,
    #[diesel(sql_type = Bool)]
    is_default: bool,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    archived_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Int8)]
    member_count: i64,
    #[diesel(sql_type = Int8)]
    unread_count: i64,
    #[diesel(sql_type = Bool)]
    is_member: bool,
}

impl From<ChannelRow> for ChannelResponse {
    fn from(row: ChannelRow) -> Self {
        Self {
            id: row.id,
            room_id: row.room_id,
            name: row.name,
            slug: row.slug,
            topic: row.topic,
            is_private: row.is_private,
            posting_policy: row.posting_policy,
            position: row.position,
            is_default: row.is_default,
            archived_at: row.archived_at,
            member_count: row.member_count.max(0) as u32,
            unread_count: row.unread_count.max(0) as u32,
            is_member: row.is_member,
        }
    }
}

const CHANNEL_SELECT: &str = "ch.id, ch.room_id, ch.name, ch.slug, ch.topic, ch.is_private,
    ch.posting_policy, ch.position, ch.is_default, ch.archived_at,
    (SELECT COUNT(*)::bigint FROM meet_channel_members cm
        WHERE cm.channel_id = ch.id) AS member_count,
    (SELECT COUNT(*)::bigint FROM meet_conversation_messages m
        LEFT JOIN meet_channel_reads r
            ON r.channel_id = ch.id AND r.user_id = $2
        WHERE m.channel_id = ch.id AND m.is_deleted = FALSE
          AND (m.sender_id IS NULL OR m.sender_id <> $2)
          AND (r.last_read_at IS NULL OR m.created_at > r.last_read_at)
    ) AS unread_count,
    EXISTS (SELECT 1 FROM meet_channel_members me
        WHERE me.channel_id = ch.id AND me.user_id = $2) AS is_member";

fn internal(error: impl std::fmt::Display) -> ConversationError {
    log::error!("meet channels: {error}");
    ConversationError::Internal
}

/// Creates `general` for a room when it is missing. Idempotent and safe to call
/// on every room create/list, which also repairs rooms that predate #3148.
pub async fn ensure_general(
    pool: &DbPool,
    room_id: Uuid,
    created_by: Option<Uuid>,
) -> Result<Uuid, ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    sql_query(
        "INSERT INTO meet_channels
            (room_id, name, slug, topic, is_private, posting_policy, position,
             is_default, created_by)
         SELECT $1, $2, $3, 'General conversation', FALSE, 'everyone', 0, TRUE, $4
         WHERE NOT EXISTS (SELECT 1 FROM meet_channels WHERE room_id = $1)",
    )
    .bind::<DieselUuid, _>(room_id)
    .bind::<Text, _>(GENERAL_NAME)
    .bind::<Text, _>(GENERAL_SLUG)
    .bind::<Nullable<DieselUuid>, _>(created_by)
    .execute(&mut conn)
    .map_err(internal)?;

    #[derive(diesel::QueryableByName)]
    struct IdRow {
        #[diesel(sql_type = DieselUuid)]
        id: Uuid,
    }
    sql_query("SELECT id FROM meet_channels WHERE room_id = $1 AND is_default LIMIT 1")
        .bind::<DieselUuid, _>(room_id)
        .get_result::<IdRow>(&mut conn)
        .map_err(internal)
        .map(|row| row.id)
}

pub async fn list_for_user(
    pool: &DbPool,
    room_id: Uuid,
    user_id: Uuid,
    include_archived: bool,
) -> Result<Vec<ChannelResponse>, ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    let rows: Vec<ChannelRow> = sql_query(format!(
        "SELECT {CHANNEL_SELECT}
         FROM meet_channels ch
         WHERE ch.room_id = $1
           AND ($3::boolean OR ch.archived_at IS NULL)
           AND (NOT ch.is_private OR EXISTS (
               SELECT 1 FROM meet_channel_members cm
               WHERE cm.channel_id = ch.id AND cm.user_id = $2))
         ORDER BY ch.position, ch.created_at"
    ))
    .bind::<DieselUuid, _>(room_id)
    .bind::<DieselUuid, _>(user_id)
    .bind::<Bool, _>(include_archived)
    .get_results(&mut conn)
    .map_err(internal)?;
    Ok(rows.into_iter().map(ChannelResponse::from).collect())
}

fn channel_row(
    conn: &mut PgConnection,
    room_id: Uuid,
    user_id: Uuid,
    channel_id: Uuid,
) -> Result<Option<ChannelRow>, ConversationError> {
    sql_query(format!(
        "SELECT {CHANNEL_SELECT}
         FROM meet_channels ch
         WHERE ch.room_id = $1 AND ch.id = $3"
    ))
    .bind::<DieselUuid, _>(room_id)
    .bind::<DieselUuid, _>(user_id)
    .bind::<DieselUuid, _>(channel_id)
    .get_result::<ChannelRow>(conn)
    .optional()
    .map_err(internal)
}

/// Resolves a channel for a read/write. `manage` lets an owner/moderator manage
/// a private channel without being a member; ordinary reads never set it.
pub async fn resolve(
    pool: &DbPool,
    room_id: Uuid,
    requested: Option<Uuid>,
    user_id: Uuid,
    role: MemberRole,
    manage: bool,
) -> Result<ChannelAccess, ConversationError> {
    let channel_id = match requested {
        Some(id) => id,
        None => ensure_general(pool, room_id, None).await?,
    };
    let mut conn = pool.get().map_err(internal)?;
    let row = channel_row(&mut conn, room_id, user_id, channel_id)?
        .ok_or(ConversationError::UnknownChannel)?;
    let is_member = row.is_member;
    if row.is_private && !is_member && !(manage && role.can_moderate()) {
        return Err(ConversationError::NotChannelMember);
    }
    Ok(ChannelAccess {
        id: row.id,
        room_id: row.room_id,
        name: row.name,
        slug: row.slug,
        topic: row.topic,
        is_private: row.is_private,
        posting_policy: row.posting_policy,
        is_default: row.is_default,
        archived: row.archived_at.is_some(),
        is_member,
    })
}

#[derive(Debug, Deserialize)]
pub struct CreateChannelRequest {
    pub name: String,
    pub topic: Option<String>,
    pub is_private: Option<bool>,
    pub posting_policy: Option<String>,
}

pub async fn create_channel(
    pool: &DbPool,
    room_id: Uuid,
    req: &CreateChannelRequest,
    actor_id: Uuid,
) -> Result<ChannelResponse, ConversationError> {
    let name = req.name.trim();
    if name.is_empty() || name.chars().count() > 120 {
        return Err(ConversationError::InvalidRoomSetting);
    }
    let posting_policy = req.posting_policy.as_deref().unwrap_or("everyone");
    if !valid_posting_policy(posting_policy) {
        return Err(ConversationError::InvalidRoomSetting);
    }
    let slug = crate::room_store::slugify(name);
    let is_private = req.is_private.unwrap_or(false);
    let mut conn = pool.get().map_err(internal)?;

    #[derive(diesel::QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = Int8)]
        count: i64,
    }
    let taken = sql_query(
        "SELECT COUNT(*)::bigint AS count FROM meet_channels
         WHERE room_id = $1 AND lower(slug) = lower($2)",
    )
    .bind::<DieselUuid, _>(room_id)
    .bind::<Text, _>(&slug)
    .get_result::<CountRow>(&mut conn)
    .map_err(internal)?
    .count;
    if taken > 0 {
        return Err(ConversationError::ChannelSlugTaken);
    }

    let id = Uuid::new_v4();
    sql_query(
        "INSERT INTO meet_channels
            (id, room_id, name, slug, topic, is_private, posting_policy, position,
             is_default, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7,
            COALESCE((SELECT MAX(position) + 1 FROM meet_channels WHERE room_id = $2), 0),
            FALSE, $8)",
    )
    .bind::<DieselUuid, _>(id)
    .bind::<DieselUuid, _>(room_id)
    .bind::<Text, _>(name)
    .bind::<Text, _>(&slug)
    .bind::<Nullable<Text>, _>(req.topic.as_deref())
    .bind::<Bool, _>(is_private)
    .bind::<Text, _>(posting_policy)
    .bind::<DieselUuid, _>(actor_id)
    .execute(&mut conn)
    .map_err(internal)?;

    if is_private {
        sql_query(
            "INSERT INTO meet_channel_members (channel_id, user_id, role)
             VALUES ($1, $2, 'owner') ON CONFLICT (channel_id, user_id) DO NOTHING",
        )
        .bind::<DieselUuid, _>(id)
        .bind::<DieselUuid, _>(actor_id)
        .execute(&mut conn)
        .map_err(internal)?;
    }

    crate::room_store::record_event(
        &mut conn,
        room_id,
        Some(actor_id),
        "channel.create",
        Some(actor_id),
        serde_json::json!({
            "channel_id": id,
            "name": name,
            "slug": slug,
            "private": is_private,
            "posting_policy": posting_policy,
        }),
    )?;
    let row = channel_row(&mut conn, room_id, actor_id, id)?
        .ok_or(ConversationError::UnknownChannel)?;
    Ok(ChannelResponse::from(row))
}

#[derive(Debug, Deserialize, Default)]
pub struct UpdateChannelRequest {
    pub name: Option<String>,
    pub topic: Option<String>,
    pub is_private: Option<bool>,
    pub posting_policy: Option<String>,
    pub position: Option<i32>,
}

pub async fn update_channel(
    pool: &DbPool,
    room_id: Uuid,
    channel_id: Uuid,
    req: &UpdateChannelRequest,
    actor_id: Uuid,
) -> Result<ChannelResponse, ConversationError> {
    if let Some(policy) = req.posting_policy.as_deref() {
        if !valid_posting_policy(policy) {
            return Err(ConversationError::InvalidRoomSetting);
        }
    }
    let mut conn = pool.get().map_err(internal)?;
    let current = sql_query(
        "SELECT name, slug FROM meet_channels WHERE id = $1 AND room_id = $2",
    )
    .bind::<DieselUuid, _>(channel_id)
    .bind::<DieselUuid, _>(room_id)
    .get_result::<NameSlugRow>(&mut conn)
    .optional()
    .map_err(internal)?
    .ok_or(ConversationError::UnknownChannel)?;

    let mut slug = current.slug;
    if let Some(name) = req.name.as_deref() {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 120 {
            return Err(ConversationError::InvalidRoomSetting);
        }
        let candidate = crate::room_store::slugify(name);
        #[derive(diesel::QueryableByName)]
        struct CountRow {
            #[diesel(sql_type = Int8)]
            count: i64,
        }
        let taken = sql_query(
            "SELECT COUNT(*)::bigint AS count FROM meet_channels
             WHERE room_id = $1 AND lower(slug) = lower($2) AND id <> $3",
        )
        .bind::<DieselUuid, _>(room_id)
        .bind::<Text, _>(&candidate)
        .bind::<DieselUuid, _>(channel_id)
        .get_result::<CountRow>(&mut conn)
        .map_err(internal)?
        .count;
        if taken > 0 {
            return Err(ConversationError::ChannelSlugTaken);
        }
        slug = candidate;
    }

    sql_query(
        "UPDATE meet_channels SET
            name = COALESCE($3, name),
            slug = $4,
            topic = CASE WHEN $5::text IS NULL THEN topic ELSE $5 END,
            is_private = COALESCE($6, is_private),
            posting_policy = COALESCE($7, posting_policy),
            position = COALESCE($8, position),
            updated_at = NOW()
         WHERE id = $1 AND room_id = $2",
    )
    .bind::<DieselUuid, _>(channel_id)
    .bind::<DieselUuid, _>(room_id)
    .bind::<Nullable<Text>, _>(req.name.as_deref().map(str::trim))
    .bind::<Text, _>(&slug)
    .bind::<Nullable<Text>, _>(req.topic.as_deref())
    .bind::<Nullable<Bool>, _>(req.is_private)
    .bind::<Nullable<Text>, _>(req.posting_policy.as_deref())
    .bind::<Nullable<Int4>, _>(req.position)
    .execute(&mut conn)
    .map_err(internal)?;

    // A channel made private keeps its creator in the membership set.
    if req.is_private == Some(true) {
        sql_query(
            "INSERT INTO meet_channel_members (channel_id, user_id, role)
             VALUES ($1, $2, 'owner') ON CONFLICT (channel_id, user_id) DO NOTHING",
        )
        .bind::<DieselUuid, _>(channel_id)
        .bind::<DieselUuid, _>(actor_id)
        .execute(&mut conn)
        .map_err(internal)?;
    }
    crate::room_store::record_event(
        &mut conn,
        room_id,
        Some(actor_id),
        "channel.update",
        None,
        serde_json::json!({
            "channel_id": channel_id,
            "name": req.name,
            "private": req.is_private,
            "posting_policy": req.posting_policy,
        }),
    )?;
    let row = channel_row(&mut conn, room_id, actor_id, channel_id)?
        .ok_or(ConversationError::UnknownChannel)?;
    Ok(ChannelResponse::from(row))
}

#[derive(diesel::QueryableByName)]
struct NameSlugRow {
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Text)]
    slug: String,
}

#[derive(Debug, Deserialize)]
pub struct ReorderRequest {
    pub channel_ids: Vec<Uuid>,
}

pub async fn reorder_channels(
    pool: &DbPool,
    room_id: Uuid,
    ids: &[Uuid],
    actor_id: Uuid,
) -> Result<Vec<ChannelResponse>, ConversationError> {
    if ids.is_empty() {
        return Err(ConversationError::InvalidRoomSetting);
    }
    let mut conn = pool.get().map_err(internal)?;
    for (position, id) in ids.iter().enumerate() {
        sql_query(
            "UPDATE meet_channels SET position = $1, updated_at = NOW()
             WHERE id = $2 AND room_id = $3",
        )
        .bind::<Int4, _>(position as i32)
        .bind::<DieselUuid, _>(*id)
        .bind::<DieselUuid, _>(room_id)
        .execute(&mut conn)
        .map_err(internal)?;
    }
    crate::room_store::record_event(
        &mut conn,
        room_id,
        Some(actor_id),
        "channel.reorder",
        None,
        serde_json::json!({ "channel_ids": ids }),
    )?;
    let rows: Vec<ChannelRow> = sql_query(format!(
        "SELECT {CHANNEL_SELECT} FROM meet_channels ch
         WHERE ch.room_id = $1 ORDER BY ch.position, ch.created_at"
    ))
    .bind::<DieselUuid, _>(room_id)
    .bind::<DieselUuid, _>(actor_id)
    .get_results(&mut conn)
    .map_err(internal)?;
    Ok(rows.into_iter().map(ChannelResponse::from).collect())
}

pub async fn archive_channel(
    pool: &DbPool,
    room_id: Uuid,
    channel_id: Uuid,
    archived: bool,
    actor_id: Uuid,
) -> Result<ChannelResponse, ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    let default = sql_query(
        "SELECT is_default FROM meet_channels WHERE id = $1 AND room_id = $2",
    )
    .bind::<DieselUuid, _>(channel_id)
    .bind::<DieselUuid, _>(room_id)
    .get_result::<DefaultRow>(&mut conn)
    .optional()
    .map_err(internal)?
    .ok_or(ConversationError::UnknownChannel)?;
    if default.is_default && archived {
        return Err(ConversationError::NotAllowed);
    }
    sql_query(
        "UPDATE meet_channels
         SET archived_at = CASE WHEN $3 THEN NOW() ELSE NULL END, updated_at = NOW()
         WHERE id = $1 AND room_id = $2",
    )
    .bind::<DieselUuid, _>(channel_id)
    .bind::<DieselUuid, _>(room_id)
    .bind::<Bool, _>(archived)
    .execute(&mut conn)
    .map_err(internal)?;
    crate::room_store::record_event(
        &mut conn,
        room_id,
        Some(actor_id),
        if archived { "channel.archive" } else { "channel.unarchive" },
        None,
        serde_json::json!({ "channel_id": channel_id }),
    )?;
    let row = channel_row(&mut conn, room_id, actor_id, channel_id)?
        .ok_or(ConversationError::UnknownChannel)?;
    Ok(ChannelResponse::from(row))
}

#[derive(diesel::QueryableByName)]
struct DefaultRow {
    #[diesel(sql_type = Bool)]
    is_default: bool,
}

#[derive(Debug, Deserialize)]
pub struct ChannelMemberRequest {
    pub user_id: Option<Uuid>,
    pub email: Option<String>,
    pub role: Option<String>,
}

pub async fn add_channel_member(
    pool: &DbPool,
    room_id: Uuid,
    channel_id: Uuid,
    req: &ChannelMemberRequest,
    actor_id: Uuid,
) -> Result<usize, ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    let target = resolve_user(&mut conn, req.user_id, req.email.as_deref())
        .ok_or(ConversationError::InvalidRoomSetting)?;
    let exists: i64 = sql_query(
        "SELECT COUNT(*)::bigint AS count FROM meet_channels WHERE id = $1 AND room_id = $2",
    )
    .bind::<DieselUuid, _>(channel_id)
    .bind::<DieselUuid, _>(room_id)
    .get_result::<CountLong>(&mut conn)
    .map_err(internal)?
    .count;
    if exists == 0 {
        return Err(ConversationError::UnknownChannel);
    }
    sql_query(
        "INSERT INTO meet_channel_members (channel_id, user_id, role)
         VALUES ($1, $2, $3)
         ON CONFLICT (channel_id, user_id) DO UPDATE SET role = EXCLUDED.role",
    )
    .bind::<DieselUuid, _>(channel_id)
    .bind::<DieselUuid, _>(target)
    .bind::<Text, _>(req.role.as_deref().unwrap_or("member"))
    .execute(&mut conn)
    .map_err(internal)?;
    crate::room_store::record_event(
        &mut conn,
        room_id,
        Some(actor_id),
        "channel.member.add",
        Some(target),
        serde_json::json!({ "channel_id": channel_id }),
    )?;
    Ok(1)
}

pub async fn remove_channel_member(
    pool: &DbPool,
    room_id: Uuid,
    channel_id: Uuid,
    target: Uuid,
    actor_id: Uuid,
) -> Result<usize, ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    let removed = sql_query(
        "DELETE FROM meet_channel_members WHERE channel_id = $1 AND user_id = $2
           AND EXISTS (SELECT 1 FROM meet_channels WHERE id = $1 AND room_id = $3)",
    )
    .bind::<DieselUuid, _>(channel_id)
    .bind::<DieselUuid, _>(target)
    .bind::<DieselUuid, _>(room_id)
    .execute(&mut conn)
    .map_err(internal)?;
    crate::room_store::record_event(
        &mut conn,
        room_id,
        Some(actor_id),
        "channel.member.remove",
        Some(target),
        serde_json::json!({ "channel_id": channel_id }),
    )?;
    Ok(removed)
}

fn resolve_user(conn: &mut PgConnection, user_id: Option<Uuid>, email: Option<&str>) -> Option<Uuid> {
    if let Some(id) = user_id {
        return Some(id);
    }
    let email = email?.trim();
    if email.is_empty() {
        return None;
    }
    #[derive(diesel::QueryableByName)]
    struct IdRow {
        #[diesel(sql_type = DieselUuid)]
        id: Uuid,
    }
    sql_query("SELECT id FROM users WHERE lower(email) = lower($1) OR lower(username) = lower($1) LIMIT 1")
        .bind::<Text, _>(email)
        .get_result::<IdRow>(conn)
        .optional()
        .ok()
        .flatten()
        .map(|row| row.id)
}

#[derive(diesel::QueryableByName)]
struct CountLong {
    #[diesel(sql_type = Int8)]
    count: i64,
}

#[derive(Debug, Serialize)]
pub struct ChannelMemberView {
    pub user_id: Uuid,
    pub role: String,
    pub display_name: Option<String>,
}

pub async fn list_channel_members(
    pool: &DbPool,
    channel_id: Uuid,
) -> Result<Vec<ChannelMemberView>, ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = DieselUuid)]
        user_id: Uuid,
        #[diesel(sql_type = Text)]
        role: String,
        #[diesel(sql_type = Nullable<Text>)]
        display_name: Option<String>,
    }
    let rows: Vec<Row> = sql_query(
        "SELECT cm.user_id, cm.role,
                COALESCE(NULLIF(split_part(u.email, '@', 1), ''), NULLIF(u.username, ''))
                    AS display_name
         FROM meet_channel_members cm
         LEFT JOIN users u ON u.id = cm.user_id
         WHERE cm.channel_id = $1 ORDER BY cm.created_at",
    )
    .bind::<DieselUuid, _>(channel_id)
    .get_results(&mut conn)
    .map_err(internal)?;
    Ok(rows
        .into_iter()
        .map(|row| ChannelMemberView {
            user_id: row.user_id,
            role: row.role,
            display_name: row.display_name,
        })
        .collect())
}

/// The channel a message belongs to; legacy rows without `channel_id` resolve
/// to the room's default channel.
pub async fn channel_of_message(
    pool: &DbPool,
    room_id: Uuid,
    message_id: Uuid,
) -> Result<Option<Uuid>, ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = Nullable<DieselUuid>)]
        channel_id: Option<Uuid>,
    }
    let row = sql_query(
        "SELECT channel_id FROM meet_conversation_messages
         WHERE id = $1 AND conversation_id = $2",
    )
    .bind::<DieselUuid, _>(message_id)
    .bind::<DieselUuid, _>(room_id)
    .get_result::<Row>(&mut conn)
    .optional()
    .map_err(internal)?
    .ok_or(ConversationError::UnknownMessage)?;
    Ok(row.channel_id)
}

#[derive(Debug, Serialize)]
pub struct ChannelReadState {
    pub channel_id: Uuid,
    pub last_read_at: Option<DateTime<Utc>>,
    pub unread_count: u32,
    pub first_unread_message_id: Option<Uuid>,
}

pub async fn mark_read(
    pool: &DbPool,
    channel_id: Uuid,
    user_id: Uuid,
) -> Result<ChannelReadState, ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    sql_query(
        "INSERT INTO meet_channel_reads (channel_id, user_id, last_read_at)
         VALUES ($1, $2, NOW())
         ON CONFLICT (channel_id, user_id) DO UPDATE
         SET last_read_at = GREATEST(meet_channel_reads.last_read_at, EXCLUDED.last_read_at)",
    )
    .bind::<DieselUuid, _>(channel_id)
    .bind::<DieselUuid, _>(user_id)
    .execute(&mut conn)
    .map_err(internal)?;
    drop(conn);
    read_state(pool, channel_id, user_id).await
}

pub async fn read_state(
    pool: &DbPool,
    channel_id: Uuid,
    user_id: Uuid,
) -> Result<ChannelReadState, ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    #[derive(diesel::QueryableByName)]
    struct StateRow {
        #[diesel(sql_type = Nullable<Timestamptz>)]
        last_read_at: Option<DateTime<Utc>>,
        #[diesel(sql_type = Int8)]
        unread_count: i64,
        #[diesel(sql_type = Nullable<DieselUuid>)]
        first_unread_message_id: Option<Uuid>,
    }
    let row = sql_query(
        "SELECT r.last_read_at,
            (SELECT COUNT(*)::bigint FROM meet_conversation_messages m
                WHERE m.channel_id = $1 AND m.is_deleted = FALSE
                  AND (m.sender_id IS NULL OR m.sender_id <> $2)
                  AND (r.last_read_at IS NULL OR m.created_at > r.last_read_at)
            ) AS unread_count,
            (SELECT m.id FROM meet_conversation_messages m
                WHERE m.channel_id = $1 AND m.is_deleted = FALSE
                  AND (m.sender_id IS NULL OR m.sender_id <> $2)
                  AND (r.last_read_at IS NULL OR m.created_at > r.last_read_at)
                ORDER BY m.created_at ASC LIMIT 1
            ) AS first_unread_message_id
         FROM (SELECT 1) AS one
         LEFT JOIN meet_channel_reads r
           ON r.channel_id = $1 AND r.user_id = $2",
    )
    .bind::<DieselUuid, _>(channel_id)
    .bind::<DieselUuid, _>(user_id)
    .get_result::<StateRow>(&mut conn)
    .map_err(internal)?;
    Ok(ChannelReadState {
        channel_id,
        last_read_at: row.last_read_at,
        unread_count: u32::try_from(row.unread_count.max(0)).unwrap_or(u32::MAX),
        first_unread_message_id: row.first_unread_message_id,
    })
}

#[cfg(test)]
mod tests {
    use super::{can_post, valid_posting_policy};
    use crate::conversation_access::MemberRole;

    #[test]
    fn posting_policy_is_a_closed_set() {
        assert!(valid_posting_policy("everyone"));
        assert!(valid_posting_policy("moderator"));
        assert!(!valid_posting_policy("admin"));
        assert!(!valid_posting_policy("owners"));
    }

    #[test]
    fn moderators_only_rejects_members_but_allows_moderators() {
        assert!(can_post(MemberRole::Owner, "moderator", false));
        assert!(can_post(MemberRole::Moderator, "moderator", false));
        assert!(!can_post(MemberRole::Member, "moderator", false));
        assert!(!can_post(MemberRole::Guest, "moderator", false));
        assert!(can_post(MemberRole::Member, "everyone", false));
    }

    #[test]
    fn archived_channels_are_read_only() {
        assert!(!can_post(MemberRole::Owner, "everyone", true));
        assert!(!can_post(MemberRole::Moderator, "moderator", true));
    }
}
