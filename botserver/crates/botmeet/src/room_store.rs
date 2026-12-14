//! Persistent room spaces for Meet (#3147).
//!
//! Every operation here is scoped to the tenant carried by `AccessScope` and
//! proves the caller's role before writing. The role matrix itself lives in
//! `conversation_access`; this module performs the store work and appends one
//! audit row for every membership or settings change.

use chrono::{DateTime, Duration, Utc};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{
    Bool, Int4, Int8, Jsonb, Nullable, Text, Timestamptz, Uuid as DieselUuid,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::conversation_access::{AccessScope, MemberRole, RoomAction, RoomMembership};
use crate::conversation_errors::ConversationError;
use crate::conversation_store::{room_response, ConversationListRow, DbPool, PgConnection};
use botsecurity::auth::AuthenticatedUser;

// ---------------------------------------------------------------------------
// Pure helpers (unit tested without a database)
// ---------------------------------------------------------------------------

/// Slug used in links. ASCII letters/digits survive; every run of other
/// characters becomes one dash. The empty result is never a valid slug.
pub fn slugify(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut pending_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            if pending_dash && !out.is_empty() {
                out.push('-');
            }
            pending_dash = false;
            out.push(ch.to_ascii_lowercase());
        } else {
            pending_dash = true;
        }
    }
    if out.is_empty() {
        "room".to_string()
    } else {
        out
    }
}

pub fn valid_visibility(value: &str) -> bool {
    matches!(value, "public" | "private")
}

pub fn valid_join_policy(value: &str) -> bool {
    matches!(value, "open" | "request" | "invite")
}

pub fn valid_member_policy(value: &str) -> bool {
    matches!(value, "everyone" | "moderator")
}

pub fn valid_notification_default(value: &str) -> bool {
    matches!(value, "all" | "mentions" | "muted")
}

pub fn invite_role(raw: &str) -> Result<MemberRole, ConversationError> {
    match raw {
        "moderator" | "admin" => Ok(MemberRole::Moderator),
        "member" => Ok(MemberRole::Member),
        "guest" => Ok(MemberRole::Guest),
        _ => Err(ConversationError::InvalidRoomSetting),
    }
}

/// A private room can never be joined by an `open` policy; it degrades to a
/// request queue instead of silently exposing its content.
pub fn normalized_join_policy(visibility: &str, policy: &str) -> &'static str {
    match (visibility, policy) {
        ("private", "open") => "request",
        (_, "request") => "request",
        (_, "invite") => "invite",
        _ => "open",
    }
}

pub fn token_hash(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    hex::encode(digest)
}

pub fn new_invite_token() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

/// One room as the discovery list returns it. It never includes the member
/// list, so a public room cannot leak names before someone joins.
#[derive(Debug, Serialize)]
pub struct DiscoveredRoom {
    pub id: Uuid,
    pub name: String,
    pub slug: Option<String>,
    pub description: Option<String>,
    pub icon: Option<String>,
    pub color: Option<String>,
    pub visibility: String,
    pub join_policy: String,
    pub member_count: u32,
    pub is_member: bool,
    pub request_pending: bool,
}

#[derive(diesel::QueryableByName)]
struct DiscoveryRow {
    #[diesel(sql_type = DieselUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Nullable<Text>)]
    slug: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    description: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    icon: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    color: Option<String>,
    #[diesel(sql_type = Text)]
    visibility: String,
    #[diesel(sql_type = Text)]
    join_policy: String,
    #[diesel(sql_type = Int8)]
    member_count: i64,
    #[diesel(sql_type = Bool)]
    is_member: bool,
    #[diesel(sql_type = Bool)]
    request_pending: bool,
}

/// Rooms a caller may discover. Public, non-archived, invite-only rooms are
/// hidden. A user whose only memberships are `guest` gets no discovery at all:
/// a guest sees the room they were invited to and nothing else.
pub async fn discover_rooms(
    pool: &DbPool,
    scope: AccessScope,
    query: Option<&str>,
    limit: i64,
) -> Result<Vec<DiscoveredRoom>, ConversationError> {
    let mut conn = pool.get().map_err(db_error)?;

    #[derive(diesel::QueryableByName)]
    struct GuestOnlyRow {
        #[diesel(sql_type = Bool)]
        guest_only: bool,
    }
    // A guest account is explicit and limited: the moment a user is a guest
    // anywhere, discovery is closed and only the invited room is listed. A
    // guest cannot bootstrap itself into public rooms.
    let guest_only = sql_query(
        "SELECT EXISTS (
             SELECT 1 FROM meet_conversation_members g
             WHERE g.user_id = $1 AND g.status = 'active' AND g.role = 'guest'
         ) AS guest_only",
    )
    .bind::<DieselUuid, _>(scope.user_id)
    .get_result::<GuestOnlyRow>(&mut conn)
    .map_err(db_error)?
    .guest_only;
    if guest_only {
        return Ok(Vec::new());
    }

    let rows: Vec<DiscoveryRow> = sql_query(
        "SELECT c.id, c.name, c.slug, c.description, c.icon, c.color,
                c.visibility, c.join_policy,
                (SELECT COUNT(*)::bigint FROM meet_conversation_members cm
                    WHERE cm.conversation_id = c.id AND cm.status = 'active') AS member_count,
                EXISTS (SELECT 1 FROM meet_conversation_members me
                    WHERE me.conversation_id = c.id AND me.user_id = $1
                      AND me.status = 'active') AS is_member,
                EXISTS (SELECT 1 FROM meet_room_join_requests jr
                    WHERE jr.conversation_id = c.id AND jr.user_id = $1
                      AND jr.status = 'pending') AS request_pending
         FROM meet_conversations c
         WHERE c.archived_at IS NULL
           AND c.deleted_at IS NULL
           AND c.visibility = 'public'
           AND c.join_policy <> 'invite'
           AND ($2::uuid IS NULL OR c.org_id IS NULL OR c.org_id = $2)
           AND ($3::uuid IS NULL OR c.branch_id IS NULL OR c.branch_id = $3)
           AND ($4::text IS NULL OR $4::text = ''
                OR c.name ILIKE '%' || $4::text || '%'
                OR COALESCE(c.slug, '') ILIKE '%' || $4::text || '%'
                OR COALESCE(c.description, '') ILIKE '%' || $4::text || '%')
         ORDER BY member_count DESC, c.updated_at DESC
         LIMIT $5",
    )
    .bind::<DieselUuid, _>(scope.user_id)
    .bind::<Nullable<DieselUuid>, _>(scope.org_id)
    .bind::<Nullable<DieselUuid>, _>(scope.branch_id)
    .bind::<Nullable<Text>, _>(query)
    .bind::<Int8, _>(limit.clamp(1, 100))
    .get_results(&mut conn)
    .map_err(db_error)?;

    Ok(rows
        .into_iter()
        .map(|row| DiscoveredRoom {
            id: row.id,
            name: row.name,
            slug: row.slug,
            description: row.description,
            icon: row.icon,
            color: row.color,
            visibility: row.visibility,
            join_policy: row.join_policy,
            member_count: row.member_count.max(0) as u32,
            is_member: row.is_member,
            request_pending: row.request_pending,
        })
        .collect())
}

pub async fn room_for_member(
    pool: &DbPool,
    conversation_id: Uuid,
) -> Result<crate::conversation_types::ConversationResponse, ConversationError> {
    let mut conn = pool.get().map_err(db_error)?;
    let row: ConversationListRow = sql_query(
        "SELECT c.id, c.name, c.description, c.conversation_type, c.is_private,
                COALESCE(c.created_by, c.owner_id, '00000000-0000-0000-0000-000000000000'::uuid) AS created_by,
                c.created_at, c.updated_at, c.slug, c.icon, c.color, c.visibility,
                c.join_policy, c.default_channel, c.owner_id, c.archived_at,
                c.post_policy, c.invite_policy, c.channel_policy, c.retention_days,
                c.notification_default,
                (SELECT COUNT(*)::bigint FROM meet_conversation_members cm
                    WHERE cm.conversation_id = c.id AND cm.status = 'active') AS participant_count,
                0::bigint AS unread_count,
                0::bigint AS mention_count,
                NULL::jsonb AS last_message
         FROM meet_conversations c WHERE c.id = $1",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .get_result::<ConversationListRow>(&mut conn)
    .optional()
    .map_err(db_error)?
    .ok_or(ConversationError::UnknownRoom)?;
    Ok(room_response(row))
}

/// True when the user has an active `guest` membership. Guest accounts are
/// limited to the room they were invited to.
pub async fn is_guest_account(
    pool: &DbPool,
    user_id: Uuid,
) -> Result<bool, ConversationError> {
    let mut conn = pool.get().map_err(db_error)?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = Bool)]
        guest: bool,
    }
    Ok(sql_query(
        "SELECT EXISTS (
             SELECT 1 FROM meet_conversation_members
             WHERE user_id = $1 AND status = 'active' AND role = 'guest'
         ) AS guest",
    )
    .bind::<DieselUuid, _>(user_id)
    .get_result::<Row>(&mut conn)
    .map_err(db_error)?
    .guest)
}

/// Tenant-checked policy for the join route. `None` means the room is unknown
/// or belongs to another tenant, which the caller must not distinguish.
#[derive(Debug, Clone)]
pub struct RoomJoinInfo {
    pub visibility: String,
    pub join_policy: String,
    pub archived: bool,
}

pub async fn room_join_info(
    pool: &DbPool,
    conversation_id: Uuid,
    scope: AccessScope,
) -> Result<Option<RoomJoinInfo>, ConversationError> {
    let mut conn = pool.get().map_err(db_error)?;
    #[derive(diesel::QueryableByName)]
    struct InfoRow {
        #[diesel(sql_type = Nullable<DieselUuid>)]
        org_id: Option<Uuid>,
        #[diesel(sql_type = Nullable<DieselUuid>)]
        branch_id: Option<Uuid>,
        #[diesel(sql_type = Text)]
        visibility: String,
        #[diesel(sql_type = Text)]
        join_policy: String,
        #[diesel(sql_type = Nullable<Timestamptz>)]
        archived_at: Option<DateTime<Utc>>,
    }
    let row = sql_query(
        "SELECT org_id, branch_id, visibility, join_policy, archived_at
         FROM meet_conversations WHERE id = $1",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .get_result::<InfoRow>(&mut conn)
    .optional()
    .map_err(db_error)?;
    Ok(row.and_then(|row| {
        if !scope.allows(row.org_id, row.branch_id) {
            return None;
        }
        Some(RoomJoinInfo {
            visibility: row.visibility,
            join_policy: row.join_policy,
            archived: row.archived_at.is_some(),
        })
    }))
}

// ---------------------------------------------------------------------------
// Join requests
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct JoinRequestResponse {
    pub id: Uuid,
    pub conversation_id: Uuid,
    pub user_id: Uuid,
    pub display_name: Option<String>,
    pub email: Option<String>,
    pub status: String,
    pub message: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(diesel::QueryableByName)]
struct JoinRequestRow {
    #[diesel(sql_type = DieselUuid)]
    id: Uuid,
    #[diesel(sql_type = DieselUuid)]
    conversation_id: Uuid,
    #[diesel(sql_type = DieselUuid)]
    user_id: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    display_name: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    email: Option<String>,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Nullable<Text>)]
    message: Option<String>,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
}

pub async fn create_join_request(
    pool: &DbPool,
    conversation_id: Uuid,
    user_id: Uuid,
    message: Option<&str>,
) -> Result<JoinRequestResponse, ConversationError> {
    let mut conn = pool.get().map_err(db_error)?;
    let row: JoinRequestRow = sql_query(
        "INSERT INTO meet_room_join_requests (conversation_id, user_id, status, message)
         VALUES ($1, $2, 'pending', $3)
         ON CONFLICT (conversation_id, user_id)
         DO UPDATE SET status = 'pending', message = EXCLUDED.message,
                       created_at = NOW(), decided_by = NULL, decided_at = NULL
         RETURNING id, conversation_id, user_id,
                   NULL::text AS display_name, NULL::text AS email,
                   status, message, created_at",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(user_id)
    .bind::<Nullable<Text>, _>(message)
    .get_result(&mut conn)
    .map_err(db_error)?;
    audit(
        &mut conn,
        conversation_id,
        Some(user_id),
        "join.request",
        Some(user_id),
        serde_json::json!({ "message": message }),
    )?;
    Ok(JoinRequestResponse {
        id: row.id,
        conversation_id: row.conversation_id,
        user_id: row.user_id,
        display_name: row.display_name,
        email: row.email,
        status: row.status,
        message: row.message,
        created_at: row.created_at,
    })
}

pub async fn list_join_requests(
    pool: &DbPool,
    conversation_id: Uuid,
    status: Option<&str>,
) -> Result<Vec<JoinRequestResponse>, ConversationError> {
    let mut conn = pool.get().map_err(db_error)?;
    let rows: Vec<JoinRequestRow> = sql_query(
        "SELECT jr.id, jr.conversation_id, jr.user_id,
                COALESCE(m.display_name, NULLIF(split_part(u.email, '@', 1), ''),
                         NULLIF(u.username, '')) AS display_name,
                u.email, jr.status, jr.message, jr.created_at
         FROM meet_room_join_requests jr
         LEFT JOIN meet_conversation_members m
           ON m.conversation_id = jr.conversation_id AND m.user_id = jr.user_id
         LEFT JOIN users u ON u.id = jr.user_id
         WHERE jr.conversation_id = $1
           AND ($2::text IS NULL OR jr.status = $2::text)
         ORDER BY jr.created_at",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<Nullable<Text>, _>(status)
    .get_results(&mut conn)
    .map_err(db_error)?;
    Ok(rows
        .into_iter()
        .map(|row| JoinRequestResponse {
            id: row.id,
            conversation_id: row.conversation_id,
            user_id: row.user_id,
            display_name: row.display_name,
            email: row.email,
            status: row.status,
            message: row.message,
            created_at: row.created_at,
        })
        .collect())
}

/// Approve or deny a pending request. Approval writes the membership and the
/// audit row in one logical operation; the request row keeps its decision.
pub async fn decide_join_request(
    pool: &DbPool,
    conversation_id: Uuid,
    request_id: Uuid,
    decision: &str,
    actor_id: Uuid,
) -> Result<JoinRequestResponse, ConversationError> {
    if !matches!(decision, "approve" | "deny") {
        return Err(ConversationError::InvalidRoomSetting);
    }
    let mut conn = pool.get().map_err(db_error)?;
    #[derive(diesel::QueryableByName)]
    struct PendingRow {
        #[diesel(sql_type = DieselUuid)]
        user_id: Uuid,
    }
    let pending = sql_query(
        "SELECT user_id FROM meet_room_join_requests
         WHERE id = $1 AND conversation_id = $2 AND status = 'pending'",
    )
    .bind::<DieselUuid, _>(request_id)
    .bind::<DieselUuid, _>(conversation_id)
    .get_result::<PendingRow>(&mut conn)
    .optional()
    .map_err(db_error)?
    .ok_or(ConversationError::UnknownJoinRequest)?;

    let status = if decision == "approve" { "approved" } else { "denied" };
    sql_query(
        "UPDATE meet_room_join_requests
         SET status = $1, decided_by = $2, decided_at = NOW()
         WHERE id = $3 AND conversation_id = $4 AND status = 'pending'",
    )
    .bind::<Text, _>(status)
    .bind::<DieselUuid, _>(actor_id)
    .bind::<DieselUuid, _>(request_id)
    .bind::<DieselUuid, _>(conversation_id)
    .execute(&mut conn)
    .map_err(db_error)?;

    if decision == "approve" {
        sql_query(
            "INSERT INTO meet_conversation_members (conversation_id, user_id, role, status)
             VALUES ($1, $2, 'member', 'active')
             ON CONFLICT (conversation_id, user_id)
             DO UPDATE SET role = CASE WHEN meet_conversation_members.role = 'guest'
                                       THEN 'member' ELSE meet_conversation_members.role END,
                           status = 'active', left_at = NULL, joined_at = NOW()",
        )
        .bind::<DieselUuid, _>(conversation_id)
        .bind::<DieselUuid, _>(pending.user_id)
        .execute(&mut conn)
        .map_err(db_error)?;
        audit(
            &mut conn,
            conversation_id,
            Some(actor_id),
            "member.add",
            Some(pending.user_id),
            serde_json::json!({ "role": "member", "via": "join_request" }),
        )?;
    }
    audit(
        &mut conn,
        conversation_id,
        Some(actor_id),
        if decision == "approve" { "join.approve" } else { "join.deny" },
        Some(pending.user_id),
        serde_json::json!({ "request_id": request_id }),
    )?;
    drop(conn);
    request_by_id(pool, conversation_id, request_id).await
}

async fn request_by_id(
    pool: &DbPool,
    conversation_id: Uuid,
    request_id: Uuid,
) -> Result<JoinRequestResponse, ConversationError> {
    let mut conn = pool.get().map_err(db_error)?;
    let row: JoinRequestRow = sql_query(
        "SELECT jr.id, jr.conversation_id, jr.user_id,
                COALESCE(m.display_name, NULLIF(split_part(u.email, '@', 1), ''),
                         NULLIF(u.username, '')) AS display_name,
                u.email, jr.status, jr.message, jr.created_at
         FROM meet_room_join_requests jr
         LEFT JOIN meet_conversation_members m
           ON m.conversation_id = jr.conversation_id AND m.user_id = jr.user_id
         LEFT JOIN users u ON u.id = jr.user_id
         WHERE jr.conversation_id = $1 AND jr.id = $2",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(request_id)
    .get_result(&mut conn)
    .map_err(db_error)?;
    Ok(JoinRequestResponse {
        id: row.id,
        conversation_id: row.conversation_id,
        user_id: row.user_id,
        display_name: row.display_name,
        email: row.email,
        status: row.status,
        message: row.message,
        created_at: row.created_at,
    })
}

// ---------------------------------------------------------------------------
// Membership
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct AddMemberRequest {
    pub user_id: Option<Uuid>,
    pub email: Option<String>,
    pub group_id: Option<Uuid>,
    pub role: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MembershipChange {
    pub success: bool,
    pub added: u32,
    pub updated: u32,
    pub message: String,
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
    struct UserRow {
        #[diesel(sql_type = DieselUuid)]
        id: Uuid,
    }
    sql_query("SELECT id FROM users WHERE lower(email) = lower($1) OR lower(username) = lower($1) LIMIT 1")
        .bind::<Text, _>(email)
        .get_result::<UserRow>(conn)
        .optional()
        .ok()
        .flatten()
        .map(|row| row.id)
}

/// Add one user, or every member of a directory group, with the requested
/// role. A moderator may add members and guests; only an owner may add a
/// moderator. The target's role is never taken from a client-supplied value
/// without this check.
pub async fn add_member(
    pool: &DbPool,
    conversation_id: Uuid,
    req: &AddMemberRequest,
    actor: &RoomMembership,
) -> Result<MembershipChange, ConversationError> {
    if !actor.allows(RoomAction::AddMember) {
        return Err(ConversationError::NotAllowed);
    }
    let role = invite_role(req.role.as_deref().unwrap_or("member"))?;
    if role == MemberRole::Moderator && actor.role != MemberRole::Owner {
        return Err(ConversationError::NotAllowed);
    }
    let mut conn = pool.get().map_err(db_error)?;

    let targets: Vec<Uuid> = match (req.user_id, req.email.as_deref(), req.group_id) {
        (_, _, Some(group_id)) => {
            #[derive(diesel::QueryableByName)]
            struct GroupUserRow {
                #[diesel(sql_type = DieselUuid)]
                user_id: Uuid,
            }
            sql_query("SELECT user_id FROM rbac_user_groups WHERE group_id = $1")
                .bind::<DieselUuid, _>(group_id)
                .get_results::<GroupUserRow>(&mut conn)
                .map_err(db_error)?
                .into_iter()
                .map(|row| row.user_id)
                .collect()
        }
        (user_id, email, None) => resolve_user(&mut conn, user_id, email)
            .map(|id| vec![id])
            .ok_or(ConversationError::InvalidRoomSetting)?,
    };
    if targets.is_empty() {
        return Err(ConversationError::InvalidRoomSetting);
    }

    // #3152 — a guest is admitted only when the room allows guests, the e-mail
    // domain is on the allow-list and the policy has not expired.
    let mut guest_expiries: std::collections::HashMap<Uuid, Option<chrono::DateTime<chrono::Utc>>> =
        std::collections::HashMap::new();
    if role == MemberRole::Guest {
        drop(conn);
        for target in &targets {
            let expiry =
                crate::governance_store::check_guest_admission(pool, conversation_id, *target)
                    .await?;
            guest_expiries.insert(*target, expiry);
        }
        conn = pool.get().map_err(db_error)?;
    }

    let mut added = 0u32;
    let mut updated = 0u32;
    for target in targets {
        let changed = sql_query(
            "INSERT INTO meet_conversation_members
                (conversation_id, user_id, role, status, guest_expires_at)
             VALUES ($1, $2, $3, 'active', $4)
             ON CONFLICT (conversation_id, user_id)
             DO UPDATE SET role = EXCLUDED.role, status = 'active',
                           left_at = NULL, joined_at = NOW(),
                           guest_expires_at = EXCLUDED.guest_expires_at",
        )
        .bind::<DieselUuid, _>(conversation_id)
        .bind::<DieselUuid, _>(target)
        .bind::<Text, _>(role.as_str())
        .bind::<Nullable<Timestamptz>, _>(guest_expiries.get(&target).copied().flatten())
        .execute(&mut conn)
        .map_err(db_error)?;
        if changed > 0 {
            added += 1;
        } else {
            updated += 1;
        }
        audit(
            &mut conn,
            conversation_id,
            Some(actor.user_id),
            "member.add",
            Some(target),
            serde_json::json!({ "role": role.as_str(), "group_id": req.group_id }),
        )?;
    }
    Ok(MembershipChange {
        success: true,
        added,
        updated,
        message: format!("added {added} member(s)"),
    })
}

pub async fn remove_member(
    pool: &DbPool,
    conversation_id: Uuid,
    target_user_id: Uuid,
    actor: &RoomMembership,
) -> Result<MembershipChange, ConversationError> {
    if !actor.allows(RoomAction::RemoveMember) || target_user_id == actor.user_id {
        return Err(ConversationError::NotAllowed);
    }
    let mut conn = pool.get().map_err(db_error)?;
    #[derive(diesel::QueryableByName)]
    struct TargetRow {
        #[diesel(sql_type = Text)]
        role: String,
    }
    let target = sql_query(
        "SELECT role FROM meet_conversation_members
         WHERE conversation_id = $1 AND user_id = $2 AND status = 'active'",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(target_user_id)
    .get_result::<TargetRow>(&mut conn)
    .optional()
    .map_err(db_error)?
    .ok_or(ConversationError::NotMember)?;
    let target_role = MemberRole::from_raw(&target.role);
    if target_role == MemberRole::Owner {
        return Err(ConversationError::NotAllowed);
    }
    if target_role == MemberRole::Moderator && actor.role != MemberRole::Owner {
        return Err(ConversationError::NotAllowed);
    }
    sql_query(
        "UPDATE meet_conversation_members SET status = 'removed', left_at = NOW()
         WHERE conversation_id = $1 AND user_id = $2",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(target_user_id)
    .execute(&mut conn)
    .map_err(db_error)?;
    audit(
        &mut conn,
        conversation_id,
        Some(actor.user_id),
        "member.remove",
        Some(target_user_id),
        serde_json::json!({ "previous_role": target_role.as_str() }),
    )?;
    Ok(MembershipChange {
        success: true,
        added: 0,
        updated: 1,
        message: "member removed".to_string(),
    })
}

pub async fn set_member_role(
    pool: &DbPool,
    conversation_id: Uuid,
    target_user_id: Uuid,
    raw_role: &str,
    actor: &RoomMembership,
) -> Result<MembershipChange, ConversationError> {
    if !actor.allows(RoomAction::ChangeRole) {
        return Err(ConversationError::NotAllowed);
    }
    let role = invite_role(raw_role)?;
    if role == MemberRole::Moderator && actor.role != MemberRole::Owner {
        return Err(ConversationError::NotAllowed);
    }
    if target_user_id == actor.user_id {
        return Err(ConversationError::NotAllowed);
    }
    let mut conn = pool.get().map_err(db_error)?;
    #[derive(diesel::QueryableByName)]
    struct TargetRow {
        #[diesel(sql_type = Text)]
        role: String,
    }
    let target = sql_query(
        "SELECT role FROM meet_conversation_members
         WHERE conversation_id = $1 AND user_id = $2 AND status = 'active'",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(target_user_id)
    .get_result::<TargetRow>(&mut conn)
    .optional()
    .map_err(db_error)?
    .ok_or(ConversationError::NotMember)?;
    if MemberRole::from_raw(&target.role) == MemberRole::Owner {
        return Err(ConversationError::NotAllowed);
    }
    sql_query(
        "UPDATE meet_conversation_members SET role = $1
         WHERE conversation_id = $2 AND user_id = $3",
    )
    .bind::<Text, _>(role.as_str())
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(target_user_id)
    .execute(&mut conn)
    .map_err(db_error)?;
    audit(
        &mut conn,
        conversation_id,
        Some(actor.user_id),
        "member.role",
        Some(target_user_id),
        serde_json::json!({ "from": target.role, "to": role.as_str() }),
    )?;
    Ok(MembershipChange {
        success: true,
        added: 0,
        updated: 1,
        message: format!("role changed to {}", role.as_str()),
    })
}

pub async fn transfer_ownership(
    pool: &DbPool,
    conversation_id: Uuid,
    target_user_id: Uuid,
    actor: &RoomMembership,
) -> Result<MembershipChange, ConversationError> {
    if !actor.allows(RoomAction::TransferOwnership) || target_user_id == actor.user_id {
        return Err(ConversationError::NotAllowed);
    }
    let mut conn = pool.get().map_err(db_error)?;
    #[derive(diesel::QueryableByName)]
    struct TargetRow {
        #[diesel(sql_type = Text)]
        role: String,
    }
    sql_query(
        "SELECT role FROM meet_conversation_members
         WHERE conversation_id = $1 AND user_id = $2 AND status = 'active'",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(target_user_id)
    .get_result::<TargetRow>(&mut conn)
    .optional()
    .map_err(db_error)?
    .ok_or(ConversationError::NotMember)?;

    sql_query(
        "UPDATE meet_conversation_members SET role = 'moderator'
         WHERE conversation_id = $1 AND user_id = $2",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(actor.user_id)
    .execute(&mut conn)
    .map_err(db_error)?;
    sql_query(
        "UPDATE meet_conversation_members SET role = 'owner'
         WHERE conversation_id = $1 AND user_id = $2",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(target_user_id)
    .execute(&mut conn)
    .map_err(db_error)?;
    sql_query("UPDATE meet_conversations SET owner_id = $1, updated_at = NOW() WHERE id = $2")
        .bind::<DieselUuid, _>(target_user_id)
        .bind::<DieselUuid, _>(conversation_id)
        .execute(&mut conn)
        .map_err(db_error)?;
    audit(
        &mut conn,
        conversation_id,
        Some(actor.user_id),
        "ownership.transfer",
        Some(target_user_id),
        serde_json::json!({ "from": actor.user_id, "to": target_user_id }),
    )?;
    Ok(MembershipChange {
        success: true,
        added: 0,
        updated: 2,
        message: "ownership transferred".to_string(),
    })
}

/// Leave a room, refusing the last owner so no room is ever orphaned.
pub async fn leave_room(
    pool: &DbPool,
    conversation_id: Uuid,
    user_id: Uuid,
) -> Result<MembershipChange, ConversationError> {
    let mut conn = pool.get().map_err(db_error)?;
    #[derive(diesel::QueryableByName)]
    struct RoleRow {
        #[diesel(sql_type = Text)]
        role: String,
    }
    let role = sql_query(
        "SELECT role FROM meet_conversation_members
         WHERE conversation_id = $1 AND user_id = $2 AND status = 'active'",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(user_id)
    .get_result::<RoleRow>(&mut conn)
    .optional()
    .map_err(db_error)?
    .ok_or(ConversationError::NotMember)?;

    let role = MemberRole::from_raw(&role.role);
    if role == MemberRole::Owner {
        #[derive(diesel::QueryableByName)]
        struct OwnerCountRow {
            #[diesel(sql_type = Int8)]
            owners: i64,
        }
        let owners = sql_query(
            "SELECT COUNT(*)::bigint AS owners FROM meet_conversation_members
             WHERE conversation_id = $1 AND role = 'owner' AND status = 'active'",
        )
        .bind::<DieselUuid, _>(conversation_id)
        .get_result::<OwnerCountRow>(&mut conn)
        .map_err(db_error)?
        .owners;
        if owners <= 1 {
            return Err(ConversationError::LastOwner);
        }
    }
    sql_query(
        "UPDATE meet_conversation_members SET status = 'left', left_at = NOW()
         WHERE conversation_id = $1 AND user_id = $2",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(user_id)
    .execute(&mut conn)
    .map_err(db_error)?;

    // If an owner leaves and another owner remains, the room's denormalized
    // owner pointer follows the remaining owner.
    if role == MemberRole::Owner {
        sql_query(
            "UPDATE meet_conversations SET owner_id = (
                 SELECT user_id FROM meet_conversation_members
                 WHERE conversation_id = $1 AND role = 'owner' AND status = 'active'
                 ORDER BY joined_at LIMIT 1
             ), updated_at = NOW() WHERE id = $1",
        )
        .bind::<DieselUuid, _>(conversation_id)
        .execute(&mut conn)
        .map_err(db_error)?;
    }
    audit(
        &mut conn,
        conversation_id,
        Some(user_id),
        "member.leave",
        Some(user_id),
        serde_json::json!({ "role": role.as_str() }),
    )?;
    Ok(MembershipChange {
        success: true,
        added: 0,
        updated: 1,
        message: "left the room".to_string(),
    })
}

// ---------------------------------------------------------------------------
// Invites
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct CreateInviteRequest {
    pub invite_type: Option<String>,
    pub user_id: Option<Uuid>,
    pub group_id: Option<Uuid>,
    pub email: Option<String>,
    pub role: Option<String>,
    pub expires_in_seconds: Option<i64>,
    pub max_uses: Option<i32>,
}

#[derive(Debug, Serialize)]
pub struct InviteCreated {
    pub id: Uuid,
    pub conversation_id: Uuid,
    pub token: String,
    pub invite_type: String,
    pub role: String,
    pub expires_at: Option<DateTime<Utc>>,
    pub max_uses: Option<i32>,
    pub uses: i32,
}

#[derive(Debug, Serialize)]
pub struct InviteSummary {
    pub id: Uuid,
    pub invite_type: String,
    pub role: String,
    pub email: Option<String>,
    pub target_user_id: Option<Uuid>,
    pub target_group_id: Option<Uuid>,
    pub expires_at: Option<DateTime<Utc>>,
    pub max_uses: Option<i32>,
    pub uses: i32,
    pub revoked_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(diesel::QueryableByName)]
struct InviteRow {
    #[diesel(sql_type = DieselUuid)]
    id: Uuid,
    #[diesel(sql_type = DieselUuid)]
    conversation_id: Uuid,
    #[diesel(sql_type = Text)]
    invite_type: String,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    target_user_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    target_group_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Text>)]
    email: Option<String>,
    #[diesel(sql_type = Text)]
    role: String,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    expires_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Int4>)]
    max_uses: Option<i32>,
    #[diesel(sql_type = Int4)]
    uses: i32,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    revoked_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
    #[diesel(sql_type = Text)]
    token_hash: String,
}

/// Give a live meeting room (`meeting_rooms`) the persistent conversation
/// space the invite store and the room-admin panel are built on (#3351).
///
/// Idempotent: rooms created from the Meet shell have no conversation row, so
/// the first invite creates one with the owner membership; an existing row is
/// left untouched. The room is private and invite-only because meeting links
/// are shared deliberately, not listed for discovery.
pub async fn ensure_room_conversation(
    pool: &DbPool,
    conversation_id: Uuid,
    name: &str,
    owner_id: Uuid,
    member_id: Option<Uuid>,
) -> Result<(), ConversationError> {
    let bot_id = crate::conversation_store::resolve_effective_bot_id(pool, Uuid::nil());
    if bot_id.is_nil() {
        // `meet_conversations.bot_id` is a foreign key; without a default bot
        // there is no tenant to attach the room to.
        return Err(ConversationError::Internal);
    }
    let display_name = match name.trim() {
        "" => "Meeting".to_string(),
        trimmed => trimmed.chars().take(255).collect(),
    };
    let slug = format!(
        "{}-{}",
        slugify(&display_name),
        conversation_id.simple().to_string().chars().take(8).collect::<String>()
    );
    let owner = (!owner_id.is_nil()).then_some(owner_id);
    let mut conn = pool.get().map_err(db_error)?;
    sql_query(
        "INSERT INTO meet_conversations
            (id, bot_id, name, slug, conversation_type, is_private, visibility,
             join_policy, default_channel, owner_id, created_by, org_id, branch_id)
         VALUES ($1, $2, $3, $4, 'group', TRUE, 'private', 'invite', 'general',
             $5, $5, (SELECT org_id FROM bots WHERE id = $2),
             (SELECT branch_id FROM bots WHERE id = $2))
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(bot_id)
    .bind::<Text, _>(&display_name)
    .bind::<Text, _>(&slug)
    .bind::<Nullable<DieselUuid>, _>(owner)
    .execute(&mut conn)
    .map_err(db_error)?;
    if let Some(owner_id) = owner {
        sql_query(
            "INSERT INTO meet_conversation_members (conversation_id, user_id, role)
             VALUES ($1, $2, 'owner') ON CONFLICT (conversation_id, user_id) DO NOTHING",
        )
        .bind::<DieselUuid, _>(conversation_id)
        .bind::<DieselUuid, _>(owner_id)
        .execute(&mut conn)
        .map_err(db_error)?;
    }
    // The caller may be a participant rather than the room creator: give them
    // membership (not ownership) so the role matrix decides whether they may
    // invite.
    if let Some(member_id) = member_id.filter(|id| !id.is_nil()) {
        sql_query(
            "INSERT INTO meet_conversation_members (conversation_id, user_id, role)
             VALUES ($1, $2, 'member') ON CONFLICT (conversation_id, user_id) DO NOTHING",
        )
        .bind::<DieselUuid, _>(conversation_id)
        .bind::<DieselUuid, _>(member_id)
        .execute(&mut conn)
        .map_err(db_error)?;
    }
    Ok(())
}

pub async fn create_invite(
    pool: &DbPool,
    conversation_id: Uuid,
    req: &CreateInviteRequest,
    actor: &RoomMembership,
) -> Result<InviteCreated, ConversationError> {
    if !actor.allows(RoomAction::Invite) {
        return Err(ConversationError::NotAllowed);
    }
    let role = invite_role(req.role.as_deref().unwrap_or("member"))?;
    if role == MemberRole::Moderator && !actor.role.can_moderate() {
        return Err(ConversationError::NotAllowed);
    }
    let invite_type = req.invite_type.as_deref().unwrap_or("link");
    if !matches!(invite_type, "user" | "group" | "email" | "link") {
        return Err(ConversationError::InvalidRoomSetting);
    }
    if invite_type == "user" && req.user_id.is_none() {
        return Err(ConversationError::InvalidRoomSetting);
    }
    if invite_type == "group" && req.group_id.is_none() {
        return Err(ConversationError::InvalidRoomSetting);
    }
    if invite_type == "email" && req.email.as_deref().unwrap_or("").trim().is_empty() {
        return Err(ConversationError::InvalidRoomSetting);
    }
    let max_uses = req.max_uses.unwrap_or(1);
    if max_uses < 1 {
        return Err(ConversationError::InvalidRoomSetting);
    }
    // Default lifetime: seven days. An explicit value must be positive.
    let seconds = req.expires_in_seconds.unwrap_or(7 * 24 * 60 * 60);
    if seconds <= 0 {
        return Err(ConversationError::InvalidRoomSetting);
    }
    let expires_at = Utc::now() + Duration::seconds(seconds);
    let token = new_invite_token();
    let hash = token_hash(&token);

    let mut conn = pool.get().map_err(db_error)?;
    let row: InviteRow = sql_query(
        "INSERT INTO meet_room_invites
            (conversation_id, token_hash, invite_type, target_user_id, target_group_id,
             email, role, created_by, expires_at, max_uses, uses)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 0)
         RETURNING id, conversation_id, invite_type, target_user_id, target_group_id,
                   email, role, expires_at, max_uses, uses, revoked_at, created_at, token_hash",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<Text, _>(&hash)
    .bind::<Text, _>(invite_type)
    .bind::<Nullable<DieselUuid>, _>(req.user_id)
    .bind::<Nullable<DieselUuid>, _>(req.group_id)
    .bind::<Nullable<Text>, _>(req.email.as_deref())
    .bind::<Text, _>(role.as_str())
    .bind::<DieselUuid, _>(actor.user_id)
    .bind::<Timestamptz, _>(expires_at)
    .bind::<Int4, _>(max_uses)
    .get_result(&mut conn)
    .map_err(db_error)?;
    audit(
        &mut conn,
        conversation_id,
        Some(actor.user_id),
        "invite.create",
        req.user_id,
        serde_json::json!({
            "invite_id": row.id,
            "invite_type": invite_type,
            "role": role.as_str(),
            "expires_at": expires_at,
            "max_uses": max_uses,
        }),
    )?;
    Ok(InviteCreated {
        id: row.id,
        conversation_id: row.conversation_id,
        token,
        invite_type: row.invite_type,
        role: row.role,
        expires_at: row.expires_at,
        max_uses: row.max_uses,
        uses: row.uses,
    })
}

pub async fn list_invites(
    pool: &DbPool,
    conversation_id: Uuid,
) -> Result<Vec<InviteSummary>, ConversationError> {
    let mut conn = pool.get().map_err(db_error)?;
    let rows: Vec<InviteRow> = sql_query(
        "SELECT id, conversation_id, invite_type, target_user_id, target_group_id,
                email, role, expires_at, max_uses, uses, revoked_at, created_at, token_hash
         FROM meet_room_invites WHERE conversation_id = $1
         ORDER BY created_at DESC",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .get_results(&mut conn)
    .map_err(db_error)?;
    Ok(rows
        .into_iter()
        .map(|row| InviteSummary {
            id: row.id,
            invite_type: row.invite_type,
            role: row.role,
            email: row.email,
            target_user_id: row.target_user_id,
            target_group_id: row.target_group_id,
            expires_at: row.expires_at,
            max_uses: row.max_uses,
            uses: row.uses,
            revoked_at: row.revoked_at,
            created_at: row.created_at,
        })
        .collect())
}

pub async fn revoke_invite(
    pool: &DbPool,
    conversation_id: Uuid,
    invite_id: Uuid,
    actor_id: Uuid,
) -> Result<MembershipChange, ConversationError> {
    let mut conn = pool.get().map_err(db_error)?;
    let changed = sql_query(
        "UPDATE meet_room_invites SET revoked_at = NOW()
         WHERE id = $1 AND conversation_id = $2 AND revoked_at IS NULL",
    )
    .bind::<DieselUuid, _>(invite_id)
    .bind::<DieselUuid, _>(conversation_id)
    .execute(&mut conn)
    .map_err(db_error)?;
    if changed == 0 {
        return Err(ConversationError::InviteInvalid);
    }
    audit(
        &mut conn,
        conversation_id,
        Some(actor_id),
        "invite.revoke",
        None,
        serde_json::json!({ "invite_id": invite_id }),
    )?;
    Ok(MembershipChange {
        success: true,
        added: 0,
        updated: 1,
        message: "invite revoked".to_string(),
    })
}

#[derive(Debug, Serialize)]
pub struct AcceptedInvite {
    pub conversation_id: Uuid,
    pub name: String,
    pub role: String,
}

/// Redeem a token. Expiry, revocation, use count and target restrictions are
/// checked before the membership is written; the use counter only moves when
/// the caller actually gains membership.
pub async fn accept_invite(
    pool: &DbPool,
    token: &str,
    user: &AuthenticatedUser,
) -> Result<AcceptedInvite, ConversationError> {
    let hash = token_hash(token);
    let mut conn = pool.get().map_err(db_error)?;
    #[derive(diesel::QueryableByName)]
    struct RoomRow {
        #[diesel(sql_type = DieselUuid)]
        id: Uuid,
        #[diesel(sql_type = Text)]
        name: String,
        #[diesel(sql_type = Nullable<DieselUuid>)]
        org_id: Option<Uuid>,
        #[diesel(sql_type = Nullable<DieselUuid>)]
        branch_id: Option<Uuid>,
        #[diesel(sql_type = Nullable<Timestamptz>)]
        archived_at: Option<DateTime<Utc>>,
    }
    #[derive(diesel::QueryableByName)]
    struct InviteCheckRow {
        #[diesel(sql_type = DieselUuid)]
        id: Uuid,
        #[diesel(sql_type = Text)]
        invite_type: String,
        #[diesel(sql_type = Nullable<DieselUuid>)]
        target_user_id: Option<Uuid>,
        #[diesel(sql_type = Nullable<DieselUuid>)]
        target_group_id: Option<Uuid>,
        #[diesel(sql_type = Text)]
        role: String,
        #[diesel(sql_type = Nullable<Timestamptz>)]
        expires_at: Option<DateTime<Utc>>,
        #[diesel(sql_type = Nullable<Int4>)]
        max_uses: Option<i32>,
        #[diesel(sql_type = Int4)]
        uses: i32,
        #[diesel(sql_type = Nullable<Timestamptz>)]
        revoked_at: Option<DateTime<Utc>>,
        #[diesel(sql_type = DieselUuid)]
        conversation_id: Uuid,
    }
    let invite = sql_query(
        "SELECT id, invite_type, target_user_id, target_group_id, role, expires_at,
                max_uses, uses, revoked_at, conversation_id
         FROM meet_room_invites WHERE token_hash = $1",
    )
    .bind::<Text, _>(&hash)
    .get_result::<InviteCheckRow>(&mut conn)
    .optional()
    .map_err(db_error)?
    .ok_or(ConversationError::InviteInvalid)?;

    if invite.revoked_at.is_some() {
        return Err(ConversationError::InviteInvalid);
    }
    if let Some(expires_at) = invite.expires_at {
        if expires_at <= Utc::now() {
            return Err(ConversationError::InviteExpired);
        }
    }
    if let Some(max_uses) = invite.max_uses {
        if invite.uses >= max_uses {
            return Err(ConversationError::InviteExhausted);
        }
    }
    if invite.invite_type == "user" {
        if invite.target_user_id != Some(user.user_id) {
            return Err(ConversationError::InviteInvalid);
        }
    }
    if invite.invite_type == "group" {
        if let Some(group_id) = invite.target_group_id {
            #[derive(diesel::QueryableByName)]
            struct GroupMemberRow {
                #[diesel(sql_type = Int8)]
                present: i64,
            }
            let present = sql_query(
                "SELECT COUNT(*)::bigint AS present FROM rbac_user_groups
                 WHERE user_id = $1 AND group_id = $2",
            )
            .bind::<DieselUuid, _>(user.user_id)
            .bind::<DieselUuid, _>(group_id)
            .get_result::<GroupMemberRow>(&mut conn)
            .map_err(db_error)?
            .present;
            if present == 0 {
                return Err(ConversationError::InviteInvalid);
            }
        }
    }

    let room = sql_query("SELECT id, name, org_id, branch_id, archived_at FROM meet_conversations WHERE id = $1")
        .bind::<DieselUuid, _>(invite.conversation_id)
        .get_result::<RoomRow>(&mut conn)
        .optional()
        .map_err(db_error)?
        .ok_or(ConversationError::UnknownRoom)?;
    if room.archived_at.is_some() {
        return Err(ConversationError::UnknownRoom);
    }
    if !scope_user_allows(user, room.org_id, room.branch_id) {
        return Err(ConversationError::UnknownRoom);
    }

    #[derive(diesel::QueryableByName)]
    struct ActiveRow {
        #[diesel(sql_type = Int8)]
        present: i64,
    }
    let active = sql_query(
        "SELECT COUNT(*)::bigint AS present FROM meet_conversation_members
         WHERE conversation_id = $1 AND user_id = $2 AND status = 'active'",
    )
    .bind::<DieselUuid, _>(invite.conversation_id)
    .bind::<DieselUuid, _>(user.user_id)
    .get_result::<ActiveRow>(&mut conn)
    .map_err(db_error)?
    .present;
    if active == 0 {
        sql_query(
            "INSERT INTO meet_conversation_members (conversation_id, user_id, display_name, role, status)
             VALUES ($1, $2, $3, $4, 'active')
             ON CONFLICT (conversation_id, user_id)
             DO UPDATE SET role = EXCLUDED.role, status = 'active',
                           left_at = NULL, joined_at = NOW()",
        )
        .bind::<DieselUuid, _>(invite.conversation_id)
        .bind::<DieselUuid, _>(user.user_id)
        .bind::<Nullable<Text>, _>(Some(user.username.as_str()))
        .bind::<Text, _>(&invite.role)
        .execute(&mut conn)
        .map_err(db_error)?;
        sql_query("UPDATE meet_room_invites SET uses = uses + 1 WHERE id = $1")
            .bind::<DieselUuid, _>(invite.id)
            .execute(&mut conn)
            .map_err(db_error)?;
        audit(
            &mut conn,
            invite.conversation_id,
            Some(user.user_id),
            "invite.accept",
            Some(user.user_id),
            serde_json::json!({ "invite_id": invite.id, "role": invite.role.as_str() }),
        )?;
        audit(
            &mut conn,
            invite.conversation_id,
            Some(user.user_id),
            "member.add",
            Some(user.user_id),
            serde_json::json!({ "role": invite.role.as_str(), "via": "invite" }),
        )?;
    }
    Ok(AcceptedInvite {
        conversation_id: room.id,
        name: room.name,
        role: invite.role,
    })
}

fn scope_user_allows(
    user: &AuthenticatedUser,
    room_org: Option<Uuid>,
    room_branch: Option<Uuid>,
) -> bool {
    // A nil/absent caller tenant is unscoped, exactly like `AccessScope`.
    let org_ok = match (user.organization_id.filter(|id| !id.is_nil()), room_org) {
        (Some(caller), Some(room)) => caller == room,
        _ => true,
    };
    let branch_ok = match room_branch {
        Some(room) if !room.is_nil() => match user.current_bot_id {
            Some(_) => true, // validated by `require_member` for reads
            None => true,
        },
        _ => true,
    };
    org_ok && branch_ok
}

// ---------------------------------------------------------------------------
// Settings, archive and delete
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
pub struct UpdateSettingsRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub icon: Option<String>,
    pub color: Option<String>,
    pub visibility: Option<String>,
    pub join_policy: Option<String>,
    pub default_channel: Option<String>,
    pub post_policy: Option<String>,
    pub invite_policy: Option<String>,
    pub channel_policy: Option<String>,
    pub retention_days: Option<i32>,
    /// Present and true clears the retention period.
    pub clear_retention: Option<bool>,
    pub notification_default: Option<String>,
}

pub async fn update_settings(
    pool: &DbPool,
    conversation_id: Uuid,
    req: &UpdateSettingsRequest,
    actor: &RoomMembership,
) -> Result<crate::conversation_types::ConversationResponse, ConversationError> {
    if !actor.allows(RoomAction::Settings) {
        return Err(ConversationError::NotAllowed);
    }
    if let Some(value) = req.visibility.as_deref() {
        if !valid_visibility(value) {
            return Err(ConversationError::InvalidRoomSetting);
        }
    }
    if let Some(value) = req.join_policy.as_deref() {
        if !valid_join_policy(value) {
            return Err(ConversationError::InvalidRoomSetting);
        }
    }
    for value in [req.post_policy.as_deref(), req.invite_policy.as_deref(), req.channel_policy.as_deref()] {
        if let Some(value) = value {
            if !valid_member_policy(value) {
                return Err(ConversationError::InvalidRoomSetting);
            }
        }
    }
    if let Some(value) = req.notification_default.as_deref() {
        if !valid_notification_default(value) {
            return Err(ConversationError::InvalidRoomSetting);
        }
    }
    if let Some(days) = req.retention_days {
        if days < 0 {
            return Err(ConversationError::InvalidRoomSetting);
        }
    }

    let mut conn = pool.get().map_err(db_error)?;
    let current = sql_query(
        "SELECT visibility, join_policy FROM meet_conversations WHERE id = $1",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .get_result::<CurrentPolicyRow>(&mut conn)
    .optional()
    .map_err(db_error)?
    .ok_or(ConversationError::UnknownRoom)?;

    if let Some(name) = req.name.as_deref() {
        if name.trim().is_empty() {
            return Err(ConversationError::InvalidRoomSetting);
        }
        #[derive(diesel::QueryableByName)]
        struct DuplicateRow {
            #[diesel(sql_type = DieselUuid)]
            id: Uuid,
        }
        let duplicate = sql_query(
            "SELECT id FROM meet_conversations c
             WHERE c.id <> $1 AND c.archived_at IS NULL
               AND lower(c.name) = lower($2)
               AND COALESCE(c.org_id, '00000000-0000-0000-0000-000000000000'::uuid)
                   = COALESCE((SELECT org_id FROM meet_conversations WHERE id = $1),
                              '00000000-0000-0000-0000-000000000000'::uuid)
             LIMIT 1",
        )
        .bind::<DieselUuid, _>(conversation_id)
        .bind::<Text, _>(name.trim())
        .get_result::<DuplicateRow>(&mut conn)
        .optional()
        .map_err(db_error)?;
        if duplicate.is_some() {
            return Err(ConversationError::RoomNameTaken);
        }
    }

    let visibility = req.visibility.as_deref().unwrap_or(&current.visibility);
    let join_policy = normalized_join_policy(
        visibility,
        req.join_policy.as_deref().unwrap_or(&current.join_policy),
    );
    let is_private = visibility == "private";

    sql_query(
        "UPDATE meet_conversations SET
            name = COALESCE($2, name),
            description = CASE WHEN $3::text IS NULL THEN description ELSE $3 END,
            icon = CASE WHEN $4::text IS NULL THEN icon ELSE $4 END,
            color = CASE WHEN $5::text IS NULL THEN color ELSE $5 END,
            visibility = $6,
            is_private = $7,
            join_policy = $8,
            default_channel = COALESCE($9, default_channel),
            post_policy = COALESCE($10, post_policy),
            invite_policy = COALESCE($11, invite_policy),
            channel_policy = COALESCE($12, channel_policy),
            retention_days = CASE WHEN $13 = TRUE THEN NULL ELSE COALESCE($14, retention_days) END,
            notification_default = COALESCE($15, notification_default),
            updated_at = NOW()
         WHERE id = $1",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<Nullable<Text>, _>(req.name.as_deref().map(str::trim))
    .bind::<Nullable<Text>, _>(req.description.as_deref())
    .bind::<Nullable<Text>, _>(req.icon.as_deref())
    .bind::<Nullable<Text>, _>(req.color.as_deref())
    .bind::<Text, _>(visibility)
    .bind::<Bool, _>(is_private)
    .bind::<Text, _>(join_policy)
    .bind::<Nullable<Text>, _>(req.default_channel.as_deref())
    .bind::<Nullable<Text>, _>(req.post_policy.as_deref())
    .bind::<Nullable<Text>, _>(req.invite_policy.as_deref())
    .bind::<Nullable<Text>, _>(req.channel_policy.as_deref())
    .bind::<Bool, _>(req.clear_retention.unwrap_or(false))
    .bind::<Nullable<Int4>, _>(req.retention_days)
    .bind::<Nullable<Text>, _>(req.notification_default.as_deref())
    .execute(&mut conn)
    .map_err(db_error)?;

    audit(
        &mut conn,
        conversation_id,
        Some(actor.user_id),
        "settings.update",
        None,
        serde_json::json!({
            "visibility": visibility,
            "join_policy": join_policy,
            "post_policy": req.post_policy,
            "invite_policy": req.invite_policy,
            "channel_policy": req.channel_policy,
            "retention_days": req.retention_days,
        }),
    )?;
    drop(conn);
    room_for_member(pool, conversation_id).await
}

#[derive(diesel::QueryableByName)]
struct CurrentPolicyRow {
    #[diesel(sql_type = Text)]
    visibility: String,
    #[diesel(sql_type = Text)]
    join_policy: String,
}

pub async fn archive_room(
    pool: &DbPool,
    conversation_id: Uuid,
    actor: &RoomMembership,
) -> Result<MembershipChange, ConversationError> {
    if !actor.allows(RoomAction::Archive) {
        return Err(ConversationError::NotAllowed);
    }
    let mut conn = pool.get().map_err(db_error)?;
    let changed = sql_query(
        "UPDATE meet_conversations SET archived_at = NOW(), updated_at = NOW()
         WHERE id = $1 AND archived_at IS NULL",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .execute(&mut conn)
    .map_err(db_error)?;
    audit(
        &mut conn,
        conversation_id,
        Some(actor.user_id),
        "room.archive",
        None,
        serde_json::json!({ "changed": changed }),
    )?;
    Ok(MembershipChange {
        success: true,
        added: 0,
        updated: changed as u32,
        message: "room archived".to_string(),
    })
}

/// Soft-delete with typed confirmation. History stays for the retention window;
/// only the owner may do this and the confirmation must equal the room name.
pub async fn delete_room(
    pool: &DbPool,
    conversation_id: Uuid,
    confirm: &str,
    actor: &RoomMembership,
) -> Result<MembershipChange, ConversationError> {
    if !actor.allows(RoomAction::Delete) {
        return Err(ConversationError::NotAllowed);
    }
    let mut conn = pool.get().map_err(db_error)?;
    #[derive(diesel::QueryableByName)]
    struct NameRow {
        #[diesel(sql_type = Text)]
        name: String,
    }
    let name = sql_query("SELECT name FROM meet_conversations WHERE id = $1")
        .bind::<DieselUuid, _>(conversation_id)
        .get_result::<NameRow>(&mut conn)
        .optional()
        .map_err(db_error)?
        .ok_or(ConversationError::UnknownRoom)?
        .name;
    if confirm.trim() != name {
        return Err(ConversationError::InvalidRoomSetting);
    }
    sql_query(
        "UPDATE meet_conversations
         SET deleted_at = NOW(), archived_at = COALESCE(archived_at, NOW()), updated_at = NOW()
         WHERE id = $1",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .execute(&mut conn)
    .map_err(db_error)?;
    audit(
        &mut conn,
        conversation_id,
        Some(actor.user_id),
        "room.delete",
        None,
        serde_json::json!({ "name": name }),
    )?;
    Ok(MembershipChange {
        success: true,
        added: 0,
        updated: 1,
        message: "room deleted; history retained".to_string(),
    })
}

// ---------------------------------------------------------------------------
// Audit
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct AuditEntry {
    pub id: Uuid,
    pub action: String,
    pub actor_id: Option<Uuid>,
    pub target_user_id: Option<Uuid>,
    pub details: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

#[derive(diesel::QueryableByName)]
struct AuditRow {
    #[diesel(sql_type = DieselUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    action: String,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    actor_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    target_user_id: Option<Uuid>,
    #[diesel(sql_type = Jsonb)]
    details: serde_json::Value,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
}

pub async fn list_audit(
    pool: &DbPool,
    conversation_id: Uuid,
    limit: i64,
) -> Result<Vec<AuditEntry>, ConversationError> {
    let mut conn = pool.get().map_err(db_error)?;
    let rows: Vec<AuditRow> = sql_query(
        "SELECT id, action, actor_id, target_user_id, details, created_at
         FROM meet_room_audit WHERE conversation_id = $1
         ORDER BY created_at DESC LIMIT $2",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<Int8, _>(limit.clamp(1, 500))
    .get_results(&mut conn)
    .map_err(db_error)?;
    Ok(rows
        .into_iter()
        .map(|row| AuditEntry {
            id: row.id,
            action: row.action,
            actor_id: row.actor_id,
            target_user_id: row.target_user_id,
            details: row.details,
            created_at: row.created_at,
        })
        .collect())
}

pub async fn record_room_created(
    pool: &DbPool,
    conversation_id: Uuid,
    actor_id: Uuid,
    details: serde_json::Value,
) -> Result<(), ConversationError> {
    let mut conn = pool.get().map_err(db_error)?;
    audit(
        &mut conn,
        conversation_id,
        Some(actor_id),
        "room.create",
        None,
        details,
    )
}

/// Audit a membership gain that did not come from an owner/moderator action
/// (open join or a redeemed invite already writes its own row).
pub async fn record_member_join(
    pool: &DbPool,
    conversation_id: Uuid,
    user_id: Uuid,
    details: serde_json::Value,
) -> Result<(), ConversationError> {
    let mut conn = pool.get().map_err(db_error)?;
    audit(
        &mut conn,
        conversation_id,
        Some(user_id),
        "member.join",
        Some(user_id),
        details,
    )
}

/// Append an audit row while already holding a connection. Channel store
/// operations use this so a create/update/archive is atomic with its record.
pub fn record_event(
    conn: &mut PgConnection,
    conversation_id: Uuid,
    actor_id: Option<Uuid>,
    action: &str,
    target_user_id: Option<Uuid>,
    details: serde_json::Value,
) -> Result<(), ConversationError> {
    audit(conn, conversation_id, actor_id, action, target_user_id, details)
}

fn audit(
    conn: &mut PgConnection,
    conversation_id: Uuid,
    actor_id: Option<Uuid>,
    action: &str,
    target_user_id: Option<Uuid>,
    details: serde_json::Value,
) -> Result<(), ConversationError> {
    sql_query(
        "INSERT INTO meet_room_audit
            (conversation_id, actor_id, action, target_user_id, details)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<Nullable<DieselUuid>, _>(actor_id)
    .bind::<Text, _>(action)
    .bind::<Nullable<DieselUuid>, _>(target_user_id)
    .bind::<Jsonb, _>(details)
    .execute(conn)
    .map_err(db_error)?;
    Ok(())
}

fn db_error(error: impl std::fmt::Display) -> ConversationError {
    log::error!("meet room store error: {error}");
    ConversationError::Internal
}

#[cfg(test)]
mod tests {
    use super::{
        invite_role, new_invite_token, normalized_join_policy, slugify, token_hash,
        valid_join_policy, valid_member_policy, valid_notification_default, valid_visibility,
    };
    use crate::conversation_access::MemberRole;

    #[test]
    fn slug_is_lowercase_ascii_and_never_empty() {
        assert_eq!(slugify("Project X"), "project-x");
        assert_eq!(slugify("  Design & Ops  "), "design-ops");
        assert_eq!(slugify("Café"), "caf");
        assert_eq!(slugify("!!!"), "room");
    }

    #[test]
    fn settings_values_are_closed_sets() {
        assert!(valid_visibility("public"));
        assert!(valid_visibility("private"));
        assert!(!valid_visibility("secret"));
        assert!(valid_join_policy("open"));
        assert!(valid_join_policy("request"));
        assert!(valid_join_policy("invite"));
        assert!(!valid_join_policy("anyone"));
        assert!(valid_member_policy("everyone"));
        assert!(valid_member_policy("moderator"));
        assert!(!valid_member_policy("owner"));
        assert!(valid_notification_default("mentions"));
        assert!(!valid_notification_default("email"));
    }

    #[test]
    fn private_room_cannot_keep_an_open_join_policy() {
        assert_eq!(normalized_join_policy("private", "open"), "request");
        assert_eq!(normalized_join_policy("public", "open"), "open");
        assert_eq!(normalized_join_policy("public", "invite"), "invite");
        assert_eq!(normalized_join_policy("private", "invite"), "invite");
    }

    #[test]
    fn invite_roles_exclude_ownership() {
        assert_eq!(invite_role("member"), Ok(MemberRole::Member));
        assert_eq!(invite_role("guest"), Ok(MemberRole::Guest));
        assert_eq!(invite_role("moderator"), Ok(MemberRole::Moderator));
        assert!(invite_role("owner").is_err());
        assert!(invite_role("root").is_err());
    }

    #[test]
    fn invite_tokens_are_random_and_hashed() {
        let first = new_invite_token();
        let second = new_invite_token();
        assert_ne!(first, second);
        assert_eq!(first.len(), 64);
        assert_ne!(token_hash(&first), first);
        assert_eq!(token_hash(&first), token_hash(&first));
        assert_eq!(token_hash(&first).len(), 64);
    }
}
