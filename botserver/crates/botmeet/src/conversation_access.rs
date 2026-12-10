//! Room membership and tenant scoping for meet conversations (#3149).
//!
//! Every read and write proves the caller is an active member of the room
//! before touching a message. The room itself is also tenant scoped: the
//! conversation row stores `org_id`/`branch_id` (backfilled from its bot by
//! migration `6.9.18`), and a caller scoped to another org or branch sees the
//! room exactly like a room that does not exist.

use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Bool, Nullable, Text, Timestamptz, Uuid as DieselUuid};
use uuid::Uuid;

use botsecurity::auth::AuthenticatedUser;

use crate::conversation_errors::ConversationError;
use crate::conversation_store::DbPool;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberRole {
    Owner,
    Moderator,
    Member,
    Guest,
}

/// An action a room member may attempt. The matrix below is the only place a
/// role is turned into permission; handlers never trust a client role.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomAction {
    Post,
    Invite,
    Moderate,
    Settings,
    Delete,
    Export,
    AddMember,
    RemoveMember,
    ChangeRole,
    Archive,
    TransferOwnership,
    CreateChannel,
}

impl MemberRole {
    pub fn from_raw(raw: &str) -> Self {
        match raw {
            "owner" => Self::Owner,
            "moderator" | "admin" => Self::Moderator,
            "guest" => Self::Guest,
            _ => Self::Member,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Moderator => "moderator",
            Self::Member => "member",
            Self::Guest => "guest",
        }
    }

    /// Moderators can remove other people's messages and `@channel`.
    pub fn can_moderate(self) -> bool {
        matches!(self, Self::Owner | Self::Moderator)
    }

    pub fn can_mention_channel(self) -> bool {
        self.can_moderate()
    }

    /// The server-side role matrix for room settings and membership. `post`,
    /// `invite` and `create_channel` are additionally narrowed by the room's
    /// configured policy; the rest are fixed by role.
    pub fn allows(self, action: RoomAction, post_policy: &str, invite_policy: &str, channel_policy: &str) -> bool {
        match action {
            RoomAction::Post => match self {
                Self::Owner | Self::Moderator => true,
                Self::Member => post_policy != "moderator",
                Self::Guest => false,
            },
            RoomAction::Invite => match self {
                Self::Owner | Self::Moderator => true,
                Self::Member => invite_policy == "everyone",
                Self::Guest => false,
            },
            RoomAction::CreateChannel => match self {
                Self::Owner | Self::Moderator => true,
                Self::Member => channel_policy == "everyone",
                Self::Guest => false,
            },
            RoomAction::Moderate | RoomAction::Export => self.can_moderate(),
            RoomAction::Settings => self.can_moderate(),
            RoomAction::AddMember | RoomAction::RemoveMember | RoomAction::ChangeRole => {
                self.can_moderate()
            }
            RoomAction::Archive => self.can_moderate(),
            RoomAction::Delete | RoomAction::TransferOwnership => self == Self::Owner,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct AccessScope {
    pub user_id: Uuid,
    pub org_id: Option<Uuid>,
    pub branch_id: Option<Uuid>,
}

impl AccessScope {
    /// A conversation without tenant columns predates the scoping migration and
    /// stays readable; a populated column must match the caller's scope.
    pub fn allows(
        &self,
        conversation_org: Option<Uuid>,
        conversation_branch: Option<Uuid>,
    ) -> bool {
        let org_ok = match (self.org_id, conversation_org) {
            (Some(caller), Some(room)) => caller == room,
            _ => true,
        };
        let branch_ok = match (self.branch_id, conversation_branch) {
            (Some(caller), Some(room)) => caller == room,
            _ => true,
        };
        org_ok && branch_ok
    }
}

#[derive(Debug, Clone)]
pub struct RoomMembership {
    pub conversation_id: Uuid,
    pub user_id: Uuid,
    pub role: MemberRole,
    pub display_name: Option<String>,
    pub is_private: bool,
    pub post_policy: String,
    pub invite_policy: String,
    pub channel_policy: String,
    pub archived: bool,
    /// #3152 governance state for the author.
    pub member_kind: String,
    pub badge: Option<String>,
    pub muted_until: Option<chrono::DateTime<chrono::Utc>>,
    pub suspended_until: Option<chrono::DateTime<chrono::Utc>>,
    pub can_attach: bool,
    pub can_link: bool,
    pub slow_mode_seconds: i32,
    pub block_attachments: bool,
    pub block_links: bool,
}

impl RoomMembership {
    pub fn allows(&self, action: RoomAction) -> bool {
        self.role.allows(
            action,
            &self.post_policy,
            &self.invite_policy,
            &self.channel_policy,
        )
    }
}

#[derive(Debug, Clone)]
pub struct RoomMember {
    pub user_id: Uuid,
    pub name: String,
    pub role: MemberRole,
}

/// Which typed error a failed membership probe maps to. Kept pure so the
/// denial contract is tested without a database.
pub fn membership_denial(room_exists: bool, is_member: bool) -> Option<ConversationError> {
    match (room_exists, is_member) {
        (false, _) => Some(ConversationError::UnknownRoom),
        (true, false) => Some(ConversationError::NotMember),
        (true, true) => None,
    }
}

/// Tenant scope for the caller. The branch comes from the bot the session is
/// attached to; when there is no bot context the org still scopes the read.
pub async fn scope_for(pool: &DbPool, user: &AuthenticatedUser) -> AccessScope {
    let branch_id = match user.current_bot_id {
        Some(bot_id) if !bot_id.is_nil() => bot_branch(pool, bot_id),
        _ => None,
    };
    AccessScope {
        user_id: user.user_id,
        // A nil tenant id means "not scoped", not "the zero org": the suite
        // token carries no organization for a global principal, and rooms
        // created through a bot store the bot's real org. Keeping `Some(nil)`
        // here made a member's own room answer unknown_room.
        org_id: user.organization_id.filter(|id| !id.is_nil()),
        branch_id,
    }
}

fn bot_branch(pool: &DbPool, bot_id: Uuid) -> Option<Uuid> {
    let mut conn = match pool.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::warn!("meet access: no connection to resolve bot branch: {error}");
            return None;
        }
    };

    #[derive(diesel::QueryableByName)]
    struct BranchRow {
        #[diesel(sql_type = DieselUuid)]
        branch_id: Uuid,
    }

    match sql_query("SELECT branch_id FROM bots WHERE id = $1")
        .bind::<DieselUuid, _>(bot_id)
        .get_result::<BranchRow>(&mut conn)
        .optional()
    {
        Ok(row) => row.map(|row| row.branch_id),
        Err(error) => {
            log::warn!("meet access: bot branch lookup failed: {error}");
            None
        }
    }
}

#[derive(diesel::QueryableByName)]
struct RoomScopeRow {
    #[diesel(sql_type = Nullable<DieselUuid>)]
    org_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    branch_id: Option<Uuid>,
    #[diesel(sql_type = Bool)]
    is_private: bool,
    #[diesel(sql_type = Text)]
    post_policy: String,
    #[diesel(sql_type = Text)]
    invite_policy: String,
    #[diesel(sql_type = Text)]
    channel_policy: String,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    archived_at: Option<chrono::DateTime<chrono::Utc>>,
    #[diesel(sql_type = diesel::sql_types::Int4)]
    slow_mode_seconds: i32,
    #[diesel(sql_type = Bool)]
    block_attachments: bool,
    #[diesel(sql_type = Bool)]
    block_links: bool,
}

#[derive(diesel::QueryableByName)]
struct MemberRoleRow {
    #[diesel(sql_type = Text)]
    role: String,
    #[diesel(sql_type = Nullable<Text>)]
    display_name: Option<String>,
    #[diesel(sql_type = Text)]
    member_kind: String,
    #[diesel(sql_type = Nullable<Text>)]
    badge: Option<String>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    muted_until: Option<chrono::DateTime<chrono::Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    suspended_until: Option<chrono::DateTime<chrono::Utc>>,
    #[diesel(sql_type = Bool)]
    can_attach: bool,
    #[diesel(sql_type = Bool)]
    can_link: bool,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    guest_expires_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Proves the caller may read and write in `conversation_id`.
///
/// A room outside the caller's tenant is reported as `UnknownRoom` on purpose:
/// answering `NotMember` would confirm that a private room exists elsewhere.
pub async fn require_member(
    pool: &DbPool,
    conversation_id: Uuid,
    scope: AccessScope,
) -> Result<RoomMembership, ConversationError> {
    let mut conn = pool.get().map_err(|e| log_pool_error(&e))?;

    let room =
        sql_query("SELECT org_id, branch_id, is_private, post_policy, invite_policy,
                          channel_policy, archived_at, slow_mode_seconds,
                          block_attachments, block_links
                   FROM meet_conversations WHERE id = $1")
            .bind::<DieselUuid, _>(conversation_id)
            .get_result::<RoomScopeRow>(&mut conn)
            .optional()
            .map_err(|e| log_query_error(&e))?;

    let Some(room) = room else {
        return Err(ConversationError::UnknownRoom);
    };
    if !scope.allows(room.org_id, room.branch_id) {
        return Err(ConversationError::UnknownRoom);
    }

    #[derive(diesel::QueryableByName)]
    struct BanRow {
        #[diesel(sql_type = Bool)]
        banned: bool,
    }
    let banned = sql_query(
        "SELECT EXISTS (
             SELECT 1 FROM meet_room_bans
             WHERE conversation_id = $1 AND user_id = $2
               AND (expires_at IS NULL OR expires_at > NOW())
         ) AS banned",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(scope.user_id)
    .get_result::<BanRow>(&mut conn)
    .map_err(|e| log_query_error(&e))?
    .banned;
    if banned {
        return Err(ConversationError::NotMember);
    }

    let member = sql_query(
        "SELECT role, display_name, member_kind, badge, muted_until, suspended_until,
                can_attach, can_link, guest_expires_at
         FROM meet_conversation_members
         WHERE conversation_id = $1 AND user_id = $2 AND status = 'active'",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(scope.user_id)
    .get_result::<MemberRoleRow>(&mut conn)
    .optional()
    .map_err(|e| log_query_error(&e))?;

    let Some(member) = member else {
        return Err(ConversationError::NotMember);
    };
    if let Some(expires) = member.guest_expires_at {
        if expires <= chrono::Utc::now() {
            return Err(ConversationError::NotMember);
        }
    }
    let role = MemberRole::from_raw(&member.role);

    // Guest accounts are limited to the room they were invited to. Once a
    // user holds a guest membership, every non-guest room is invisible even
    // when an older membership row exists: the limitation must not depend on
    // which list the client happened to load.
    if role != MemberRole::Guest {
        #[derive(diesel::QueryableByName)]
        struct GuestAccountRow {
            #[diesel(sql_type = Bool)]
            guest: bool,
        }
        let guest_account = sql_query(
            "SELECT EXISTS (
                 SELECT 1 FROM meet_conversation_members
                 WHERE user_id = $1 AND status = 'active' AND role = 'guest'
             ) AS guest",
        )
        .bind::<DieselUuid, _>(scope.user_id)
        .get_result::<GuestAccountRow>(&mut conn)
        .map_err(|e| log_query_error(&e))?
        .guest;
        if guest_account {
            return Err(ConversationError::NotMember);
        }
    }

    Ok(RoomMembership {
        conversation_id,
        user_id: scope.user_id,
        role,
        display_name: member.display_name,
        is_private: room.is_private,
        post_policy: room.post_policy,
        invite_policy: room.invite_policy,
        channel_policy: room.channel_policy,
        archived: room.archived_at.is_some(),
        member_kind: member.member_kind,
        badge: member.badge,
        muted_until: member.muted_until,
        suspended_until: member.suspended_until,
        can_attach: member.can_attach,
        can_link: member.can_link,
        slow_mode_seconds: room.slow_mode_seconds,
        block_attachments: room.block_attachments,
        block_links: room.block_links,
    })
}

/// Active members of a room, the only principals a mention may resolve to.
pub async fn load_room_members(
    pool: &DbPool,
    conversation_id: Uuid,
) -> Result<Vec<RoomMember>, ConversationError> {
    let mut conn = pool.get().map_err(|e| log_pool_error(&e))?;
    let rows: Vec<RoomMemberRow> = sql_query(
        "SELECT m.user_id, m.display_name, m.role,
                COALESCE(NULLIF(split_part(u.email, '@', 1), ''), NULLIF(u.username, ''))
                    AS account_name
         FROM meet_conversation_members m
         LEFT JOIN users u ON u.id = m.user_id
         WHERE m.conversation_id = $1 AND m.status = 'active' ORDER BY m.joined_at",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .get_results(&mut conn)
    .map_err(|e| log_query_error(&e))?;

    Ok(rows
        .into_iter()
        .map(|row| RoomMember {
            user_id: row.user_id,
            // Mention resolution needs a human handle: the member row often
            // stores no display name, and the account's username can be a
            // UUID, so the e-mail local part is the useful fallback.
            name: row
                .display_name
                .filter(|name| !name.trim().is_empty())
                .or_else(|| row.account_name.filter(|name| !name.trim().is_empty()))
                .unwrap_or_else(|| row.user_id.to_string()),
            role: MemberRole::from_raw(&row.role),
        })
        .collect())
}

#[derive(diesel::QueryableByName)]
struct RoomMemberRow {
    #[diesel(sql_type = DieselUuid)]
    user_id: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    display_name: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    account_name: Option<String>,
    #[diesel(sql_type = Text)]
    role: String,
}

fn log_pool_error(error: &impl std::fmt::Display) -> ConversationError {
    log::error!("meet access: database pool unavailable: {error}");
    ConversationError::UnknownRoom
}

fn log_query_error(error: &impl std::fmt::Display) -> ConversationError {
    log::error!("meet access: membership query failed: {error}");
    ConversationError::UnknownRoom
}

#[cfg(test)]
mod tests {
    use super::{membership_denial, AccessScope, MemberRole, RoomAction};
    use crate::conversation_errors::ConversationError;
    use uuid::Uuid;

    fn org() -> Uuid {
        Uuid::parse_str("11111111-1111-1111-1111-111111111111").unwrap_or(Uuid::nil())
    }

    fn other() -> Uuid {
        Uuid::parse_str("22222222-2222-2222-2222-222222222222").unwrap_or(Uuid::nil())
    }

    #[test]
    fn room_and_membership_failures_are_distinct() {
        assert_eq!(
            membership_denial(false, false),
            Some(ConversationError::UnknownRoom)
        );
        assert_eq!(
            membership_denial(true, false),
            Some(ConversationError::NotMember)
        );
        assert_eq!(membership_denial(true, true), None);
    }

    #[test]
    fn another_tenant_cannot_reach_the_room() {
        let caller = AccessScope {
            user_id: Uuid::new_v4(),
            org_id: Some(org()),
            branch_id: Some(org()),
        };
        assert!(caller.allows(Some(org()), Some(org())));
        assert!(!caller.allows(Some(other()), Some(org())));
        assert!(!caller.allows(Some(org()), Some(other())));
        assert!(caller.allows(None, None));
    }

    #[test]
    fn only_moderators_may_mention_a_channel() {
        assert!(MemberRole::from_raw("owner").can_mention_channel());
        assert!(MemberRole::from_raw("moderator").can_mention_channel());
        assert!(MemberRole::from_raw("admin").can_mention_channel());
        assert!(!MemberRole::from_raw("member").can_mention_channel());
        assert!(!MemberRole::Member.can_moderate());
    }

    #[test]
    fn guest_is_a_real_role_and_is_read_only() {
        assert_eq!(MemberRole::from_raw("guest"), MemberRole::Guest);
        assert_eq!(MemberRole::Guest.as_str(), "guest");
        assert!(!MemberRole::Guest.can_moderate());
        assert!(!MemberRole::Guest.allows(RoomAction::Post, "everyone", "everyone", "everyone"));
        assert!(!MemberRole::Guest.allows(RoomAction::Invite, "everyone", "everyone", "everyone"));
    }

    #[test]
    fn role_matrix_matches_the_documented_policies() {
        let owner = MemberRole::Owner;
        let moderator = MemberRole::Moderator;
        let member = MemberRole::Member;

        // Settings, moderation and membership management belong to owner and
        // moderator; a plain member is refused.
        for role in [owner, moderator] {
            assert!(role.allows(RoomAction::Settings, "everyone", "moderator", "moderator"));
            assert!(role.allows(RoomAction::Moderate, "everyone", "moderator", "moderator"));
            assert!(role.allows(RoomAction::AddMember, "everyone", "moderator", "moderator"));
            assert!(role.allows(RoomAction::Archive, "everyone", "moderator", "moderator"));
        }
        assert!(!member.allows(RoomAction::Settings, "everyone", "moderator", "moderator"));
        assert!(!member.allows(RoomAction::Archive, "everyone", "moderator", "moderator"));

        // Posting follows `post_policy`; inviting follows `invite_policy`.
        assert!(member.allows(RoomAction::Post, "everyone", "moderator", "moderator"));
        assert!(!member.allows(RoomAction::Post, "moderator", "moderator", "moderator"));
        assert!(!member.allows(RoomAction::Invite, "everyone", "moderator", "moderator"));
        assert!(member.allows(RoomAction::Invite, "everyone", "everyone", "moderator"));

        // Ownership transfer and delete are owner-only.
        assert!(owner.allows(RoomAction::TransferOwnership, "everyone", "moderator", "moderator"));
        assert!(!moderator.allows(RoomAction::TransferOwnership, "everyone", "moderator", "moderator"));
        assert!(owner.allows(RoomAction::Delete, "everyone", "moderator", "moderator"));
        assert!(!moderator.allows(RoomAction::Delete, "everyone", "moderator", "moderator"));
    }
}
