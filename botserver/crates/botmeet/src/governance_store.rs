//! Governance for Meet rooms and channels (#3152).
//!
//! Moderation, guest policy, retention/legal hold, compliance export, bot
//! members, reports/blocks, abuse rate limits and analytics. Audit rows carry
//! ids and actions, never message bodies.

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Bool, Int4, Int8, Jsonb, Nullable, Text, Timestamptz, Uuid as DieselUuid};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::conversation_access::{MemberRole, RoomMembership};
use crate::conversation_errors::ConversationError;
use crate::conversation_store::{DbPool, PgConnection};

fn internal(error: impl std::fmt::Display) -> ConversationError {
    log::error!("meet governance: {error}");
    ConversationError::Internal
}

// ---------------------------------------------------------------------------
// Pure policy helpers
// ---------------------------------------------------------------------------

/// True when the room's guest policy accepts an e-mail domain.
pub fn guest_domain_allowed(domains: &[String], email: Option<&str>) -> bool {
    if domains.is_empty() {
        return true;
    }
    let Some(email) = email else {
        return false;
    };
    let Some((_, domain)) = email.rsplit_once('@') else {
        return false;
    };
    let domain = domain.to_ascii_lowercase();
    domains.iter().any(|allowed| {
        let allowed = allowed.trim().trim_start_matches('@').to_ascii_lowercase();
        domain == allowed || domain.ends_with(&format!(".{allowed}"))
    })
}

/// A guest membership expires at the room policy date or the member override.
pub fn guest_expired(expires_at: Option<DateTime<Utc>>, now: DateTime<Utc>) -> bool {
    matches!(expires_at, Some(at) if at <= now)
}

/// Retention: no policy means purge is a no-op; a hold always wins.
pub fn retention_decision(
    room_hold: bool,
    channel_hold: bool,
    retention_days: Option<i32>,
) -> Result<Option<i32>, ConversationError> {
    if room_hold || channel_hold {
        return Err(ConversationError::LegalHold);
    }
    Ok(retention_days.filter(|days| *days >= 0))
}

/// Sliding-window limiter shared by posts and uploads.
#[derive(Default)]
pub struct SlidingWindow {
    events: VecDeque<Instant>,
}

impl SlidingWindow {
    pub fn check(&mut self, now: Instant, window: Duration, limit: usize) -> bool {
        while let Some(front) = self.events.front() {
            if now.duration_since(*front) > window {
                self.events.pop_front();
            } else {
                break;
            }
        }
        if self.events.len() >= limit {
            return false;
        }
        self.events.push_back(now);
        true
    }
}

static POST_LIMITER: OnceLock<Mutex<HashMap<(Uuid, Uuid), SlidingWindow>>> = OnceLock::new();
static UPLOAD_LIMITER: OnceLock<Mutex<HashMap<(Uuid, Uuid), SlidingWindow>>> = OnceLock::new();

/// 20 messages / 10 seconds per user+room.
pub fn post_allowed(room: Uuid, user: Uuid) -> bool {
    let map = POST_LIMITER.get_or_init(|| Mutex::new(HashMap::new()));
    let Ok(mut map) = map.lock() else {
        return true;
    };
    map.entry((room, user))
        .or_default()
        .check(Instant::now(), Duration::from_secs(10), 20)
}

/// 10 attachment batches / minute per user+room.
pub fn upload_allowed(room: Uuid, user: Uuid) -> bool {
    let map = UPLOAD_LIMITER.get_or_init(|| Mutex::new(HashMap::new()));
    let Ok(mut map) = map.lock() else {
        return true;
    };
    map.entry((room, user))
        .or_default()
        .check(Instant::now(), Duration::from_secs(60), 10)
}

pub fn token_hash(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

pub fn new_bot_token() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

/// Slow mode: seconds since the author's last message in the room, used by the
/// send path. A missing history returns a large value.
pub async fn seconds_since_last_post(
    pool: &DbPool,
    room: Uuid,
    user: Uuid,
) -> Result<i64, ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = Int8)]
        seconds: i64,
    }
    Ok(sql_query(
        "SELECT COALESCE(EXTRACT(EPOCH FROM (NOW() - MAX(created_at)))::bigint, 31536000)
                AS seconds
         FROM meet_conversation_messages
         WHERE conversation_id = $1 AND sender_id = $2 AND is_deleted = FALSE",
    )
    .bind::<DieselUuid, _>(room)
    .bind::<DieselUuid, _>(user)
    .get_result::<Row>(&mut conn)
    .map_err(internal)?
    .seconds)
}

// ---------------------------------------------------------------------------
// Moderation
// ---------------------------------------------------------------------------

#[derive(Debug, serde::Deserialize)]
pub struct ModerateMemberRequest {
    /// `mute`, `suspend`, `clear`, `block` or `unblock`.
    pub action: String,
    pub seconds: Option<i64>,
    pub reason: Option<String>,
}

pub async fn moderate_member(
    pool: &DbPool,
    room: Uuid,
    target: Uuid,
    req: &ModerateMemberRequest,
    actor: &RoomMembership,
) -> Result<serde_json::Value, ConversationError> {
    if !actor.role.can_moderate() {
        return Err(ConversationError::NotAllowed);
    }
    if target == actor.user_id {
        return Err(ConversationError::NotAllowed);
    }
    let reason = req.reason.as_deref().unwrap_or("moderation");
    if reason.len() > 500 {
        return Err(ConversationError::InvalidRoomSetting);
    }
    let seconds = req.seconds.unwrap_or(3600).clamp(1, 30 * 24 * 3600);
    let mut conn = pool.get().map_err(internal)?;

    #[derive(diesel::QueryableByName)]
    struct TargetRow {
        #[diesel(sql_type = Text)]
        role: String,
    }
    let target_role = sql_query(
        "SELECT role FROM meet_conversation_members
         WHERE conversation_id = $1 AND user_id = $2 AND status = 'active'",
    )
    .bind::<DieselUuid, _>(room)
    .bind::<DieselUuid, _>(target)
    .get_result::<TargetRow>(&mut conn)
    .optional()
    .map_err(internal)?
    .ok_or(ConversationError::NotMember)?
    .role;
    if MemberRole::from_raw(&target_role) == MemberRole::Owner {
        return Err(ConversationError::NotAllowed);
    }

    let action = req.action.as_str();
    match action {
        "mute" => {
            sql_query(
                "UPDATE meet_conversation_members SET
                    muted_until = NOW() + make_interval(secs => $3),
                    moderation_reason = $4, moderated_by = $5, moderated_at = NOW()
                 WHERE conversation_id = $1 AND user_id = $2",
            )
            .bind::<DieselUuid, _>(room)
            .bind::<DieselUuid, _>(target)
            .bind::<Int4, _>(seconds as i32)
            .bind::<Text, _>(reason)
            .bind::<DieselUuid, _>(actor.user_id)
            .execute(&mut conn)
            .map_err(internal)?;
        }
        "suspend" => {
            sql_query(
                "UPDATE meet_conversation_members SET
                    suspended_until = NOW() + make_interval(secs => $3),
                    moderation_reason = $4, moderated_by = $5, moderated_at = NOW()
                 WHERE conversation_id = $1 AND user_id = $2",
            )
            .bind::<DieselUuid, _>(room)
            .bind::<DieselUuid, _>(target)
            .bind::<Int4, _>(seconds as i32)
            .bind::<Text, _>(reason)
            .bind::<DieselUuid, _>(actor.user_id)
            .execute(&mut conn)
            .map_err(internal)?;
        }
        "clear" | "unblock" => {
            sql_query(
                "UPDATE meet_conversation_members SET
                    muted_until = NULL, suspended_until = NULL,
                    moderation_reason = $3, moderated_by = $4, moderated_at = NOW()
                 WHERE conversation_id = $1 AND user_id = $2",
            )
            .bind::<DieselUuid, _>(room)
            .bind::<DieselUuid, _>(target)
            .bind::<Text, _>(reason)
            .bind::<DieselUuid, _>(actor.user_id)
            .execute(&mut conn)
            .map_err(internal)?;
            if action == "unblock" {
                sql_query(
                    "DELETE FROM meet_room_bans WHERE conversation_id = $1 AND user_id = $2",
                )
                .bind::<DieselUuid, _>(room)
                .bind::<DieselUuid, _>(target)
                .execute(&mut conn)
                .map_err(internal)?;
            }
        }
        "block" => {
            sql_query(
                "INSERT INTO meet_room_bans (conversation_id, user_id, reason, blocked_by)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT (conversation_id, user_id)
                 DO UPDATE SET reason = EXCLUDED.reason, blocked_by = EXCLUDED.blocked_by,
                               created_at = NOW(), expires_at = NULL",
            )
            .bind::<DieselUuid, _>(room)
            .bind::<DieselUuid, _>(target)
            .bind::<Text, _>(reason)
            .bind::<DieselUuid, _>(actor.user_id)
            .execute(&mut conn)
            .map_err(internal)?;
        }
        _ => return Err(ConversationError::InvalidRoomSetting),
    }

    crate::room_store::record_event(
        &mut conn,
        room,
        Some(actor.user_id),
        &format!("member.{}", action),
        Some(target),
        serde_json::json!({ "reason": reason, "seconds": req.seconds }),
    )?;
    Ok(serde_json::json!({
        "success": true,
        "action": action,
        "user_id": target,
        "reason": reason,
    }))
}

#[derive(Debug, serde::Deserialize)]
pub struct ReportRequest {
    pub message_id: Option<Uuid>,
    pub channel_id: Option<Uuid>,
    pub reason: String,
}

pub async fn create_report(
    pool: &DbPool,
    room: Uuid,
    reporter: Uuid,
    req: &ReportRequest,
) -> Result<serde_json::Value, ConversationError> {
    let reason = req.reason.trim();
    if reason.is_empty() || reason.len() > 1000 {
        return Err(ConversationError::InvalidRoomSetting);
    }
    let mut conn = pool.get().map_err(internal)?;
    #[derive(diesel::QueryableByName)]
    struct IdRow {
        #[diesel(sql_type = DieselUuid)]
        id: Uuid,
    }
    let id = sql_query(
        "INSERT INTO meet_moderation_reports
            (conversation_id, channel_id, message_id, reporter_id, reason)
         VALUES ($1, $2, $3, $4, $5) RETURNING id",
    )
    .bind::<DieselUuid, _>(room)
    .bind::<Nullable<DieselUuid>, _>(req.channel_id)
    .bind::<Nullable<DieselUuid>, _>(req.message_id)
    .bind::<DieselUuid, _>(reporter)
    .bind::<Text, _>(reason)
    .get_result::<IdRow>(&mut conn)
    .map_err(internal)?
    .id;
    crate::room_store::record_event(
        &mut conn,
        room,
        Some(reporter),
        "report.create",
        None,
        serde_json::json!({ "report_id": id, "channel_id": req.channel_id,
                            "message_id": req.message_id }),
    )?;
    Ok(serde_json::json!({ "success": true, "report_id": id }))
}

pub async fn list_reports(
    pool: &DbPool,
    room: Uuid,
    actor: &RoomMembership,
) -> Result<Vec<serde_json::Value>, ConversationError> {
    if !actor.role.can_moderate() {
        return Err(ConversationError::NotAllowed);
    }
    let mut conn = pool.get().map_err(internal)?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = DieselUuid)]
        id: Uuid,
        #[diesel(sql_type = Nullable<DieselUuid>)]
        channel_id: Option<Uuid>,
        #[diesel(sql_type = Nullable<DieselUuid>)]
        message_id: Option<Uuid>,
        #[diesel(sql_type = DieselUuid)]
        reporter_id: Uuid,
        #[diesel(sql_type = Text)]
        reason: String,
        #[diesel(sql_type = Text)]
        status: String,
        #[diesel(sql_type = Timestamptz)]
        created_at: DateTime<Utc>,
    }
    let rows: Vec<Row> = sql_query(
        "SELECT id, channel_id, message_id, reporter_id, reason, status, created_at
         FROM meet_moderation_reports WHERE conversation_id = $1
         ORDER BY created_at DESC LIMIT 200",
    )
    .bind::<DieselUuid, _>(room)
    .get_results(&mut conn)
    .map_err(internal)?;
    Ok(rows
        .into_iter()
        .map(|row| {
            serde_json::json!({
                "id": row.id,
                "channel_id": row.channel_id,
                "message_id": row.message_id,
                "reporter_id": row.reporter_id,
                "reason": row.reason,
                "status": row.status,
                "created_at": row.created_at,
            })
        })
        .collect())
}

// ---------------------------------------------------------------------------
// Room policy: guests, slow mode, links/attachments, retention, hold
// ---------------------------------------------------------------------------

#[derive(Debug, serde::Deserialize, Default)]
pub struct RoomPolicyRequest {
    pub guests_allowed: Option<bool>,
    pub guest_domains: Option<Vec<String>>,
    pub guest_access_expires_at: Option<DateTime<Utc>>,
    pub slow_mode_seconds: Option<i32>,
    pub block_attachments: Option<bool>,
    pub block_links: Option<bool>,
    pub retention_days: Option<i32>,
    pub legal_hold: Option<bool>,
    pub channel_id: Option<Uuid>,
}

pub async fn update_room_policy(
    pool: &DbPool,
    room: Uuid,
    req: &RoomPolicyRequest,
    actor: &RoomMembership,
    admin: bool,
) -> Result<serde_json::Value, ConversationError> {
    if !actor.role.can_moderate() && !admin {
        return Err(ConversationError::NotAllowed);
    }
    if req.legal_hold.is_some() || req.retention_days.is_some() {
        if !admin && actor.role != MemberRole::Owner {
            return Err(ConversationError::NotAllowed);
        }
    }
    let mut conn = pool.get().map_err(internal)?;
    if let Some(channel) = req.channel_id {
        sql_query(
            "UPDATE meet_channels SET
                retention_days = COALESCE($3, retention_days),
                legal_hold = COALESCE($4, legal_hold), updated_at = NOW()
             WHERE id = $1 AND room_id = $2",
        )
        .bind::<DieselUuid, _>(channel)
        .bind::<DieselUuid, _>(room)
        .bind::<Nullable<Int4>, _>(req.retention_days)
        .bind::<Nullable<Bool>, _>(req.legal_hold)
        .execute(&mut conn)
        .map_err(internal)?;
    } else {
        let domains = req
            .guest_domains
            .as_ref()
            .map(|domains| serde_json::to_value(domains))
            .transpose()
            .map_err(internal)?;
        sql_query(
            "UPDATE meet_conversations SET
                guests_allowed = COALESCE($2, guests_allowed),
                guest_domains = COALESCE($3, guest_domains),
                guest_access_expires_at = CASE WHEN $4::boolean THEN NULL
                    ELSE COALESCE($5, guest_access_expires_at) END,
                slow_mode_seconds = COALESCE($6, slow_mode_seconds),
                block_attachments = COALESCE($7, block_attachments),
                block_links = COALESCE($8, block_links),
                retention_days = COALESCE($9, retention_days),
                legal_hold = COALESCE($10, legal_hold),
                updated_at = NOW()
             WHERE id = $1",
        )
        .bind::<DieselUuid, _>(room)
        .bind::<Nullable<Bool>, _>(req.guests_allowed)
        .bind::<Nullable<Jsonb>, _>(domains)
        .bind::<Bool, _>(req.guest_access_expires_at.is_none())
        .bind::<Nullable<Timestamptz>, _>(req.guest_access_expires_at)
        .bind::<Nullable<Int4>, _>(req.slow_mode_seconds)
        .bind::<Nullable<Bool>, _>(req.block_attachments)
        .bind::<Nullable<Bool>, _>(req.block_links)
        .bind::<Nullable<Int4>, _>(req.retention_days)
        .bind::<Nullable<Bool>, _>(req.legal_hold)
        .execute(&mut conn)
        .map_err(internal)?;
    }
    crate::room_store::record_event(
        &mut conn,
        room,
        Some(actor.user_id),
        "retention.update",
        None,
        serde_json::json!({
            "channel_id": req.channel_id,
            "retention_days": req.retention_days,
            "legal_hold": req.legal_hold,
            "slow_mode_seconds": req.slow_mode_seconds,
        }),
    )?;
    Ok(serde_json::json!({ "success": true }))
}

/// Current room policy, used by the admin panel and by UAT to verify writes.
pub async fn get_room_policy(
    pool: &DbPool,
    room: Uuid,
) -> Result<serde_json::Value, ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = Bool)]
        guests_allowed: bool,
        #[diesel(sql_type = Jsonb)]
        guest_domains: serde_json::Value,
        #[diesel(sql_type = Nullable<Timestamptz>)]
        guest_access_expires_at: Option<DateTime<Utc>>,
        #[diesel(sql_type = Int4)]
        slow_mode_seconds: i32,
        #[diesel(sql_type = Bool)]
        block_attachments: bool,
        #[diesel(sql_type = Bool)]
        block_links: bool,
        #[diesel(sql_type = Nullable<Int4>)]
        retention_days: Option<i32>,
        #[diesel(sql_type = Bool)]
        legal_hold: bool,
    }
    let row = sql_query(
        "SELECT guests_allowed, guest_domains, guest_access_expires_at, slow_mode_seconds,
                block_attachments, block_links, retention_days, legal_hold
         FROM meet_conversations WHERE id = $1",
    )
    .bind::<DieselUuid, _>(room)
    .get_result::<Row>(&mut conn)
    .optional()
    .map_err(internal)?
    .ok_or(ConversationError::UnknownRoom)?;
    Ok(serde_json::json!({
        "guests_allowed": row.guests_allowed,
        "guest_domains": row.guest_domains,
        "guest_access_expires_at": row.guest_access_expires_at,
        "slow_mode_seconds": row.slow_mode_seconds,
        "block_attachments": row.block_attachments,
        "block_links": row.block_links,
        "retention_days": row.retention_days,
        "legal_hold": row.legal_hold,
    }))
}

/// Enforces the guest policy when a guest is added. Returns the expiry to
/// persist on the membership.
pub async fn check_guest_admission(
    pool: &DbPool,
    room: Uuid,
    user_id: Uuid,
) -> Result<Option<DateTime<Utc>>, ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    #[derive(diesel::QueryableByName)]
    struct PolicyRow {
        #[diesel(sql_type = Bool)]
        guests_allowed: bool,
        #[diesel(sql_type = Jsonb)]
        guest_domains: serde_json::Value,
        #[diesel(sql_type = Nullable<Timestamptz>)]
        guest_access_expires_at: Option<DateTime<Utc>>,
    }
    let policy = sql_query(
        "SELECT guests_allowed, guest_domains, guest_access_expires_at
         FROM meet_conversations WHERE id = $1",
    )
    .bind::<DieselUuid, _>(room)
    .get_result::<PolicyRow>(&mut conn)
    .optional()
    .map_err(internal)?
    .ok_or(ConversationError::UnknownRoom)?;
    if !policy.guests_allowed {
        return Err(ConversationError::NotAllowed);
    }
    if let Some(expires) = policy.guest_access_expires_at {
        if expires <= Utc::now() {
            return Err(ConversationError::NotAllowed);
        }
    }
    let domains: Vec<String> = serde_json::from_value(policy.guest_domains).unwrap_or_default();
    if domains.is_empty() {
        return Ok(policy.guest_access_expires_at);
    }
    #[derive(diesel::QueryableByName)]
    struct EmailRow {
        #[diesel(sql_type = Nullable<Text>)]
        email: Option<String>,
    }
    let email = sql_query("SELECT email FROM users WHERE id = $1")
        .bind::<DieselUuid, _>(user_id)
        .get_result::<EmailRow>(&mut conn)
        .optional()
        .map_err(internal)?
        .and_then(|row| row.email);
    if !guest_domain_allowed(&domains, email.as_deref()) {
        return Err(ConversationError::NotAllowed);
    }
    Ok(policy.guest_access_expires_at)
}

// ---------------------------------------------------------------------------
// Retention purge
// ---------------------------------------------------------------------------

#[derive(Debug, serde::Deserialize, Default)]
pub struct PurgeRequest {
    pub channel_id: Option<Uuid>,
    pub hard: Option<bool>,
}

pub async fn purge_room(
    pool: &DbPool,
    room: Uuid,
    req: &PurgeRequest,
    actor_id: Uuid,
) -> Result<serde_json::Value, ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    #[derive(diesel::QueryableByName)]
    struct RoomRow {
        #[diesel(sql_type = Bool)]
        legal_hold: bool,
        #[diesel(sql_type = Nullable<Int4>)]
        retention_days: Option<i32>,
    }
    let room_policy = sql_query(
        "SELECT legal_hold, retention_days FROM meet_conversations WHERE id = $1",
    )
    .bind::<DieselUuid, _>(room)
    .get_result::<RoomRow>(&mut conn)
    .optional()
    .map_err(internal)?
    .ok_or(ConversationError::UnknownRoom)?;

    let mut channel_hold = false;
    let mut channel_days = None;
    if let Some(channel) = req.channel_id {
        #[derive(diesel::QueryableByName)]
        struct ChannelRow {
            #[diesel(sql_type = Bool)]
            legal_hold: bool,
            #[diesel(sql_type = Nullable<Int4>)]
            retention_days: Option<i32>,
        }
        let channel = sql_query(
            "SELECT legal_hold, retention_days FROM meet_channels
             WHERE id = $1 AND room_id = $2",
        )
        .bind::<DieselUuid, _>(channel)
        .bind::<DieselUuid, _>(room)
        .get_result::<ChannelRow>(&mut conn)
        .optional()
        .map_err(internal)?
        .ok_or(ConversationError::UnknownChannel)?;
        channel_hold = channel.legal_hold;
        channel_days = channel.retention_days;
    }
    let days = retention_decision(
        room_policy.legal_hold,
        channel_hold,
        channel_days.or(room_policy.retention_days),
    )?
    .ok_or(ConversationError::InvalidRoomSetting)?;

    let hard = req.hard.unwrap_or(false);
    let affected = if hard {
        if let Some(channel) = req.channel_id {
            sql_query(
                "DELETE FROM meet_conversation_messages
                 WHERE conversation_id = $1 AND channel_id = $2
                   AND created_at < NOW() - ($3 || ' days')::interval",
            )
            .bind::<DieselUuid, _>(room)
            .bind::<DieselUuid, _>(channel)
            .bind::<Int4, _>(days)
            .execute(&mut conn)
            .map_err(internal)?
        } else {
            sql_query(
                "DELETE FROM meet_conversation_messages
                 WHERE conversation_id = $1 AND created_at < NOW() - ($2 || ' days')::interval",
            )
            .bind::<DieselUuid, _>(room)
            .bind::<Int4, _>(days)
            .execute(&mut conn)
            .map_err(internal)?
        }
    } else if let Some(channel) = req.channel_id {
        sql_query(
            "UPDATE meet_conversation_messages SET content = '', is_deleted = TRUE,
                deleted_at = NOW(), deleted_reason = 'retention', is_pinned = FALSE
             WHERE conversation_id = $1 AND channel_id = $2
               AND created_at < NOW() - ($3 || ' days')::interval
               AND is_deleted = FALSE",
        )
        .bind::<DieselUuid, _>(room)
        .bind::<DieselUuid, _>(channel)
        .bind::<Int4, _>(days)
        .execute(&mut conn)
        .map_err(internal)?
    } else {
        sql_query(
            "UPDATE meet_conversation_messages SET content = '', is_deleted = TRUE,
                deleted_at = NOW(), deleted_reason = 'retention', is_pinned = FALSE
             WHERE conversation_id = $1
               AND created_at < NOW() - ($2 || ' days')::interval
               AND is_deleted = FALSE",
        )
        .bind::<DieselUuid, _>(room)
        .bind::<Int4, _>(days)
        .execute(&mut conn)
        .map_err(internal)?
    };
    crate::room_store::record_event(
        &mut conn,
        room,
        Some(actor_id),
        "retention.purge",
        None,
        serde_json::json!({ "channel_id": req.channel_id, "days": days,
                            "hard": hard, "affected": affected }),
    )?;
    Ok(serde_json::json!({
        "success": true,
        "affected": affected,
        "retention_days": days,
        "hard": hard,
    }))
}

// ---------------------------------------------------------------------------
// Compliance export
// ---------------------------------------------------------------------------

pub async fn export_room(
    pool: &DbPool,
    room: Uuid,
    channel: Option<Uuid>,
    actor_id: Uuid,
) -> Result<serde_json::Value, ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    #[derive(diesel::QueryableByName)]
    struct RoomRow {
        #[diesel(sql_type = DieselUuid)]
        id: Uuid,
        #[diesel(sql_type = Text)]
        name: String,
        #[diesel(sql_type = Nullable<Text>)]
        description: Option<String>,
        #[diesel(sql_type = Text)]
        visibility: String,
        #[diesel(sql_type = Jsonb)]
        _unused: serde_json::Value,
        #[diesel(sql_type = Timestamptz)]
        created_at: DateTime<Utc>,
    }
    let room_row = sql_query(
        "SELECT id, name, description, visibility, '{}'::jsonb AS _unused, created_at
         FROM meet_conversations WHERE id = $1",
    )
    .bind::<DieselUuid, _>(room)
    .get_result::<RoomRow>(&mut conn)
    .optional()
    .map_err(internal)?
    .ok_or(ConversationError::UnknownRoom)?;

    #[derive(diesel::QueryableByName)]
    struct ChannelRow {
        #[diesel(sql_type = DieselUuid)]
        id: Uuid,
        #[diesel(sql_type = Text)]
        name: String,
        #[diesel(sql_type = Bool)]
        is_private: bool,
        #[diesel(sql_type = Text)]
        posting_policy: String,
    }
    let channels: Vec<ChannelRow> = sql_query(
        "SELECT id, name, is_private, posting_policy FROM meet_channels
         WHERE room_id = $1 AND ($2::uuid IS NULL OR id = $2::uuid)
         ORDER BY position, created_at",
    )
    .bind::<DieselUuid, _>(room)
    .bind::<Nullable<DieselUuid>, _>(channel)
    .get_results(&mut conn)
    .map_err(internal)?;

    #[derive(diesel::QueryableByName)]
    struct MemberRow {
        #[diesel(sql_type = DieselUuid)]
        user_id: Uuid,
        #[diesel(sql_type = Text)]
        role: String,
        #[diesel(sql_type = Text)]
        member_kind: String,
        #[diesel(sql_type = Nullable<Text>)]
        display_name: Option<String>,
    }
    let members: Vec<MemberRow> = sql_query(
        "SELECT user_id, role, member_kind, display_name FROM meet_conversation_members
         WHERE conversation_id = $1 AND status = 'active' ORDER BY joined_at",
    )
    .bind::<DieselUuid, _>(room)
    .get_results(&mut conn)
    .map_err(internal)?;

    #[derive(diesel::QueryableByName)]
    struct MessageRow {
        #[diesel(sql_type = DieselUuid)]
        id: Uuid,
        #[diesel(sql_type = Nullable<DieselUuid>)]
        channel_id: Option<Uuid>,
        #[diesel(sql_type = Nullable<DieselUuid>)]
        sender_id: Option<Uuid>,
        #[diesel(sql_type = Text)]
        sender_name: String,
        #[diesel(sql_type = Text)]
        sender_kind: String,
        #[diesel(sql_type = Text)]
        content: String,
        #[diesel(sql_type = Bool)]
        is_deleted: bool,
        #[diesel(sql_type = Timestamptz)]
        created_at: DateTime<Utc>,
    }
    let messages: Vec<MessageRow> = sql_query(
        "SELECT id, channel_id, sender_id, sender_name, sender_kind, content,
                is_deleted, created_at
         FROM meet_conversation_messages
         WHERE conversation_id = $1 AND ($2::uuid IS NULL OR channel_id = $2::uuid)
         ORDER BY created_at",
    )
    .bind::<DieselUuid, _>(room)
    .bind::<Nullable<DieselUuid>, _>(channel)
    .get_results(&mut conn)
    .map_err(internal)?;

    crate::room_store::record_event(
        &mut conn,
        room,
        Some(actor_id),
        "export.create",
        None,
        serde_json::json!({ "channel_id": channel, "messages": messages.len() }),
    )?;

    Ok(serde_json::json!({
        "format": "meet-room-export/v1",
        "exported_at": Utc::now(),
        "requested_by": actor_id,
        "room": {
            "id": room_row.id,
            "name": room_row.name,
            "description": room_row.description,
            "visibility": room_row.visibility,
            "created_at": room_row.created_at,
        },
        "channels": channels.into_iter().map(|c| serde_json::json!({
            "id": c.id, "name": c.name, "is_private": c.is_private,
            "posting_policy": c.posting_policy,
        })).collect::<Vec<_>>(),
        "members": members.into_iter().map(|m| serde_json::json!({
            "user_id": m.user_id, "role": m.role, "kind": m.member_kind,
            "display_name": m.display_name,
        })).collect::<Vec<_>>(),
        "messages": messages.into_iter().map(|m| serde_json::json!({
            "id": m.id, "channel_id": m.channel_id, "sender_id": m.sender_id,
            "sender_name": m.sender_name, "sender_kind": m.sender_kind,
            "content": m.content, "is_deleted": m.is_deleted, "created_at": m.created_at,
        })).collect::<Vec<_>>(),
    }))
}

// ---------------------------------------------------------------------------
// Bots/apps
// ---------------------------------------------------------------------------

#[derive(Debug, serde::Deserialize)]
pub struct CreateBotRequest {
    pub name: String,
    pub kind: Option<String>,
}

pub async fn create_bot(
    pool: &DbPool,
    room: Uuid,
    req: &CreateBotRequest,
    actor: &RoomMembership,
) -> Result<serde_json::Value, ConversationError> {
    if !actor.role.can_moderate() {
        return Err(ConversationError::NotAllowed);
    }
    let name = req.name.trim();
    if name.is_empty() || name.chars().count() > 120 {
        return Err(ConversationError::InvalidRoomSetting);
    }
    let kind = req.kind.as_deref().unwrap_or("bot");
    if !matches!(kind, "bot" | "app") {
        return Err(ConversationError::InvalidRoomSetting);
    }
    let bot_id = Uuid::new_v4();
    let token = new_bot_token();
    let mut conn = pool.get().map_err(internal)?;
    sql_query(
        "INSERT INTO meet_conversation_members
            (conversation_id, user_id, display_name, role, status, member_kind, badge,
             bot_token_hash)
         VALUES ($1, $2, $3, 'member', 'active', $4, $5, $6)",
    )
    .bind::<DieselUuid, _>(room)
    .bind::<DieselUuid, _>(bot_id)
    .bind::<Text, _>(name)
    .bind::<Text, _>(kind)
    .bind::<Text, _>(if kind == "app" { "APP" } else { "BOT" })
    .bind::<Text, _>(token_hash(&token))
    .execute(&mut conn)
    .map_err(internal)?;

    // A bot is scoped to the channels it was explicitly added to. The default
    // channel is the one place it starts.
    #[derive(diesel::QueryableByName)]
    struct ChannelRow {
        #[diesel(sql_type = DieselUuid)]
        id: Uuid,
    }
    let default_channel = sql_query(
        "SELECT id FROM meet_channels WHERE room_id = $1 AND is_default LIMIT 1",
    )
    .bind::<DieselUuid, _>(room)
    .get_result::<ChannelRow>(&mut conn)
    .optional()
    .map_err(internal)?
    .ok_or(ConversationError::UnknownChannel)?
    .id;
    sql_query(
        "INSERT INTO meet_channel_members (channel_id, user_id, role)
         VALUES ($1, $2, 'member') ON CONFLICT (channel_id, user_id) DO NOTHING",
    )
    .bind::<DieselUuid, _>(default_channel)
    .bind::<DieselUuid, _>(bot_id)
    .execute(&mut conn)
    .map_err(internal)?;
    crate::room_store::record_event(
        &mut conn,
        room,
        Some(actor.user_id),
        "bot.add",
        Some(bot_id),
        serde_json::json!({ "kind": kind, "name": name, "channel_id": default_channel }),
    )?;
    Ok(serde_json::json!({
        "success": true,
        "bot_id": bot_id,
        "name": name,
        "kind": kind,
        "badge": if kind == "app" { "APP" } else { "BOT" },
        "channel_id": default_channel,
        "token": token,
    }))
}

pub struct BotSession {
    pub room: Uuid,
    pub bot_id: Uuid,
    pub name: String,
    pub kind: String,
    pub role: MemberRole,
}

pub async fn bot_from_token(
    pool: &DbPool,
    room: Uuid,
    token: &str,
) -> Result<BotSession, ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = DieselUuid)]
        user_id: Uuid,
        #[diesel(sql_type = Nullable<Text>)]
        display_name: Option<String>,
        #[diesel(sql_type = Text)]
        role: String,
        #[diesel(sql_type = Text)]
        member_kind: String,
    }
    let row = sql_query(
        "SELECT user_id, display_name, role, member_kind
         FROM meet_conversation_members
         WHERE conversation_id = $1 AND bot_token_hash = $2
           AND member_kind IN ('bot', 'app') AND status = 'active'",
    )
    .bind::<DieselUuid, _>(room)
    .bind::<Text, _>(token_hash(token))
    .get_result::<Row>(&mut conn)
    .optional()
    .map_err(internal)?
    .ok_or(ConversationError::NotMember)?;
    Ok(BotSession {
        room,
        bot_id: row.user_id,
        name: row.display_name.unwrap_or_else(|| "Bot".to_string()),
        kind: row.member_kind,
        role: MemberRole::from_raw(&row.role),
    })
}

pub async fn bot_channel_allowed(
    pool: &DbPool,
    room: Uuid,
    channel: Uuid,
    bot: Uuid,
) -> Result<(), ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = Bool)]
        allowed: bool,
    }
    let allowed = sql_query(
        "SELECT EXISTS (
             SELECT 1 FROM meet_channel_members cm
             JOIN meet_channels ch ON ch.id = cm.channel_id
             WHERE cm.channel_id = $1 AND cm.user_id = $2
               AND ch.room_id = $3 AND ch.archived_at IS NULL
         ) AS allowed",
    )
    .bind::<DieselUuid, _>(channel)
    .bind::<DieselUuid, _>(bot)
    .bind::<DieselUuid, _>(room)
    .get_result::<Row>(&mut conn)
    .map_err(internal)?
    .allowed;
    if allowed {
        Ok(())
    } else {
        Err(ConversationError::NotChannelMember)
    }
}

// ---------------------------------------------------------------------------
// Analytics
// ---------------------------------------------------------------------------

#[derive(Debug, Default, serde::Serialize)]
pub struct MeetAnalytics {
    pub room_count: i64,
    pub channel_count: i64,
    pub member_count: i64,
    pub message_count: i64,
    pub call_count: i64,
    pub storage_messages: i64,
}

pub async fn analytics(pool: &DbPool, org_id: Option<Uuid>) -> Result<MeetAnalytics, ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    let scope = org_id.filter(|id| !id.is_nil());
    #[derive(diesel::QueryableByName)]
    struct Count {
        #[diesel(sql_type = Int8)]
        count: i64,
    }
    let one = |sql: &str, conn: &mut PgConnection| -> i64 {
        sql_query(sql)
            .bind::<Nullable<DieselUuid>, _>(scope)
            .get_result::<Count>(conn)
            .map(|r| r.count)
            .unwrap_or(0)
    };
    Ok(MeetAnalytics {
        room_count: one(
            "SELECT COUNT(*)::bigint AS count FROM meet_conversations
             WHERE archived_at IS NULL AND ($1::uuid IS NULL OR org_id = $1)",
            &mut conn,
        ),
        channel_count: one(
            "SELECT COUNT(*)::bigint AS count FROM meet_channels ch
             JOIN meet_conversations c ON c.id = ch.room_id
             WHERE ch.archived_at IS NULL AND ($1::uuid IS NULL OR c.org_id = $1)",
            &mut conn,
        ),
        member_count: one(
            "SELECT COUNT(DISTINCT m.user_id)::bigint AS count
             FROM meet_conversation_members m
             JOIN meet_conversations c ON c.id = m.conversation_id
             WHERE m.status = 'active' AND ($1::uuid IS NULL OR c.org_id = $1)",
            &mut conn,
        ),
        message_count: one(
            "SELECT COUNT(*)::bigint AS count FROM meet_conversation_messages msg
             JOIN meet_conversations c ON c.id = msg.conversation_id
             WHERE msg.is_deleted = FALSE AND ($1::uuid IS NULL OR c.org_id = $1)",
            &mut conn,
        ),
        call_count: one(
            "SELECT COUNT(*)::bigint AS count FROM meet_conversation_calls cal
             JOIN meet_conversations c ON c.id = cal.conversation_id
             WHERE ($1::uuid IS NULL OR c.org_id = $1)",
            &mut conn,
        ),
        storage_messages: one(
            "SELECT COUNT(*)::bigint AS count FROM meet_conversation_messages msg
             JOIN meet_conversations c ON c.id = msg.conversation_id
             WHERE ($1::uuid IS NULL OR c.org_id = $1)",
            &mut conn,
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::{guest_domain_allowed, retention_decision, SlidingWindow};
    use crate::conversation_errors::ConversationError;
    use std::time::{Duration, Instant};

    #[test]
    fn guest_domain_allow_list_is_suffix_aware() {
        let domains = vec!["acme.com".to_string(), "@partner.org".to_string()];
        assert!(guest_domain_allowed(&domains, Some("ana@acme.com")));
        assert!(guest_domain_allowed(&domains, Some("ana@eu.acme.com")));
        assert!(guest_domain_allowed(&domains, Some("ana@partner.org")));
        assert!(!guest_domain_allowed(&domains, Some("ana@evil.com")));
        assert!(!guest_domain_allowed(&domains, None));
        assert!(guest_domain_allowed(&[], None));
    }

    #[test]
    fn legal_hold_always_blocks_purge() {
        assert_eq!(
            retention_decision(true, false, Some(30)),
            Err(ConversationError::LegalHold)
        );
        assert_eq!(
            retention_decision(false, true, Some(30)),
            Err(ConversationError::LegalHold)
        );
        assert_eq!(retention_decision(false, false, Some(30)), Ok(Some(30)));
        assert_eq!(retention_decision(false, false, None), Ok(None));
        assert_eq!(retention_decision(false, false, Some(0)), Ok(Some(0)));
    }

    #[test]
    fn sliding_window_refuses_bursts() {
        let start = Instant::now();
        let mut window = SlidingWindow::default();
        assert!(window.check(start, Duration::from_secs(10), 2));
        assert!(window.check(start, Duration::from_secs(10), 2));
        assert!(!window.check(start, Duration::from_secs(10), 2));
        assert!(window.check(start + Duration::from_secs(11), Duration::from_secs(10), 2));
    }
}
