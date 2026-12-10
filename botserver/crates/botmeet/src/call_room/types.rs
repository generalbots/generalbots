//! Call model for rooms and channels (#3151).
//!
//! A call is hosted by a conversation (`meet_conversations`), has one active
//! instance at a time, a join policy, a participant limit and its own host.
//! Everything a request may choose is parsed here; everything that decides
//! access is a pure function so the refusal contract is unit tested without a
//! database.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::conversation_access::MemberRole;
use crate::conversation_errors::ConversationError;

/// Door policies of a call.
pub const JOIN_POLICY_OPEN: &str = "open";
pub const JOIN_POLICY_INVITE: &str = "invite";
pub const JOIN_POLICY_WAITING_ROOM: &str = "waiting_room";

pub const DEFAULT_MAX_PARTICIPANTS: i32 = 50;
/// Hard ceiling so a request cannot reserve an unbounded room.
pub const MAX_PARTICIPANTS_CAP: i32 = 500;

/// 24 hours: a link is for "join this call now", not a permanent invitation.
pub const CALL_LINK_TTL_SECS: i64 = 86_400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinPolicy {
    Open,
    Invite,
    WaitingRoom,
}

impl JoinPolicy {
    /// Absent means open: a call started in a channel is reachable by the room.
    pub fn parse(raw: Option<&str>) -> Result<Self, ConversationError> {
        match raw.map(str::trim).filter(|value| !value.is_empty()) {
            None | Some(JOIN_POLICY_OPEN) => Ok(Self::Open),
            Some(JOIN_POLICY_INVITE) => Ok(Self::Invite),
            Some(JOIN_POLICY_WAITING_ROOM) => Ok(Self::WaitingRoom),
            Some(_) => Err(ConversationError::InvalidJoinPolicy),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => JOIN_POLICY_OPEN,
            Self::Invite => JOIN_POLICY_INVITE,
            Self::WaitingRoom => JOIN_POLICY_WAITING_ROOM,
        }
    }
}

/// The caller's part in a call. `Host` is the room moderator or the call host,
/// `Member` a room member, `Guest` a non-member holding a signed link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallRole {
    Host,
    Member,
    Guest,
}

impl CallRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Host => "host",
            Self::Member => "member",
            Self::Guest => "guest",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw {
            "host" => Self::Host,
            "member" => Self::Member,
            _ => Self::Guest,
        }
    }
}

/// Role of a room member inside the call: a room moderator hosts it.
pub fn role_for(member: MemberRole, call_host: bool) -> CallRole {
    if call_host || member.can_moderate() {
        CallRole::Host
    } else {
        CallRole::Member
    }
}

/// What happens when a caller asks to join a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admission {
    /// Added to the call immediately.
    Direct,
    /// Placed in the waiting room until a moderator decides.
    Wait,
}

/// Join decision. The host never waits; an open call admits everyone; an
/// invite-only call admits room members and sends guests to the lobby; a
/// waiting-room call sends everyone but the host to the lobby.
pub fn admission(policy: JoinPolicy, role: CallRole) -> Admission {
    if role == CallRole::Host || policy == JoinPolicy::Open {
        return Admission::Direct;
    }
    match policy {
        JoinPolicy::Invite if role == CallRole::Member => Admission::Direct,
        _ => Admission::Wait,
    }
}

/// A moderator is the only principal that may decide a waiting-room request.
pub fn may_decide(role: CallRole) -> Result<(), ConversationError> {
    match role {
        CallRole::Host => Ok(()),
        _ => Err(ConversationError::NotModerator),
    }
}

/// `admit`/`deny` from the URL, case insensitive.
pub fn parse_decision(raw: &str) -> Result<bool, ConversationError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "admit" | "admitted" | "allow" => Ok(true),
        "deny" | "denied" | "reject" => Ok(false),
        _ => Err(ConversationError::WaitingRequestUnknown),
    }
}

/// A non-member may only join with a signed link; without one the refusal is
/// the same typed denial the messaging surface uses.
pub fn link_required_denial(is_member: bool, has_link: bool) -> Result<(), ConversationError> {
    if is_member || has_link {
        Ok(())
    } else {
        Err(ConversationError::NotMember)
    }
}

/// One room hosts one active call: a second start is refused, not queued.
pub fn start_outcome(existing_active_call: Option<uuid::Uuid>) -> Result<(), ConversationError> {
    match existing_active_call {
        Some(_) => Err(ConversationError::CallAlreadyActive),
        None => Ok(()),
    }
}

/// Clamps the requested participant limit into `1..=MAX_PARTICIPANTS_CAP`.
pub fn clamp_max_participants(requested: Option<i32>) -> i32 {
    match requested {
        Some(value) if value > 0 => value.min(MAX_PARTICIPANTS_CAP),
        _ => DEFAULT_MAX_PARTICIPANTS,
    }
}

/// Only the two call types the client can render are accepted; anything else
/// falls back to audio instead of persisting an unknown string.
pub fn normalize_call_type(raw: Option<&str>) -> String {
    match raw.map(str::trim) {
        Some("video") => "video".to_string(),
        _ => "audio".to_string(),
    }
}

#[derive(Debug, Deserialize)]
pub struct StartCallBody {
    pub call_type: Option<String>,
    /// Channel the call is started from (#3148); absent means the default.
    pub channel_id: Option<Uuid>,
    pub join_policy: Option<String>,
    pub max_participants: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct JoinCallBody {
    /// Signed call link; required only when the caller is not a room member.
    pub link: Option<String>,
    pub display_name: Option<String>,
}

/// Body of the link endpoint. A host may mint the invitation for another
/// person (a guest); everybody else only ever gets a link for themselves.
#[derive(Debug, Deserialize)]
pub struct CallLinkBody {
    pub for_user: Option<Uuid>,
}

/// Explicit consent is required before anything is captured.
#[derive(Debug, Deserialize)]
pub struct RecordingStartBody {
    pub consent: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct TranscriptBody {
    pub language: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CallParticipantView {
    pub user_id: Uuid,
    pub role: String,
    pub status: String,
    pub joined_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CallRecordingView {
    pub id: Uuid,
    pub status: String,
    pub consent_by: Uuid,
    pub started_at: DateTime<Utc>,
    pub stopped_at: Option<DateTime<Utc>>,
    /// Drive key the recorder writes the media to (`None` until stopped).
    pub artifact_key: Option<String>,
    /// Pointer a transcript pipeline fills; never invented text.
    pub transcript_artifact: Option<String>,
    pub transcript_status: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CallDetail {
    pub id: Uuid,
    pub conversation_id: Uuid,
    /// Channel this call belongs to (#3148).
    pub channel_id: Option<Uuid>,
    pub call_type: String,
    pub status: String,
    pub host_id: Uuid,
    pub join_policy: String,
    pub max_participants: i32,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    pub duration_seconds: Option<i64>,
    pub participants: Vec<CallParticipantView>,
    pub recording: Option<CallRecordingView>,
    /// Pending lobby requests; 0 for callers who may not see the lobby.
    pub waiting_count: i32,
}

/// One finished call in the room history.
#[derive(Debug, Clone, Serialize)]
pub struct CallHistoryItem {
    pub id: Uuid,
    pub call_type: String,
    pub status: String,
    pub host_id: Uuid,
    pub join_policy: String,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    pub duration_seconds: Option<i64>,
    pub participant_count: i64,
    pub recording_key: Option<String>,
    pub transcript_key: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CallLinkView {
    pub token: String,
    pub url: String,
    pub conversation_id: Uuid,
    pub call_id: Uuid,
    pub role: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct CallJoinView {
    /// `joined`, `waiting` or `denied`.
    pub outcome: String,
    pub role: String,
    pub call: Option<CallDetail>,
    pub request: Option<WaitingRequestView>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WaitingRequestView {
    pub id: Uuid,
    pub user_id: Uuid,
    pub display_name: Option<String>,
    pub role: String,
    pub status: String,
    pub requested_at: DateTime<Utc>,
    pub decided_at: Option<DateTime<Utc>>,
    pub decided_by: Option<Uuid>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policies_parse_and_reject_unknown_values() {
        assert_eq!(JoinPolicy::parse(None), Ok(JoinPolicy::Open));
        assert_eq!(JoinPolicy::parse(Some("  ")), Ok(JoinPolicy::Open));
        assert_eq!(JoinPolicy::parse(Some("open")), Ok(JoinPolicy::Open));
        assert_eq!(JoinPolicy::parse(Some("invite")), Ok(JoinPolicy::Invite));
        assert_eq!(
            JoinPolicy::parse(Some("waiting_room")),
            Ok(JoinPolicy::WaitingRoom)
        );
        assert_eq!(
            JoinPolicy::parse(Some("everyone")),
            Err(ConversationError::InvalidJoinPolicy)
        );
    }

    #[test]
    fn host_never_waits_in_its_own_call() {
        for policy in [
            JoinPolicy::Open,
            JoinPolicy::Invite,
            JoinPolicy::WaitingRoom,
        ] {
            assert_eq!(admission(policy, CallRole::Host), Admission::Direct);
        }
    }

    #[test]
    fn waiting_room_holds_every_non_host() {
        assert_eq!(
            admission(JoinPolicy::WaitingRoom, CallRole::Member),
            Admission::Wait
        );
        assert_eq!(
            admission(JoinPolicy::WaitingRoom, CallRole::Guest),
            Admission::Wait
        );
    }

    #[test]
    fn invite_policy_admits_members_and_queues_guests() {
        assert_eq!(
            admission(JoinPolicy::Invite, CallRole::Member),
            Admission::Direct
        );
        assert_eq!(
            admission(JoinPolicy::Invite, CallRole::Guest),
            Admission::Wait
        );
        assert_eq!(
            admission(JoinPolicy::Open, CallRole::Guest),
            Admission::Direct
        );
    }

    #[test]
    fn only_a_host_may_decide_a_waiting_request() {
        assert!(may_decide(CallRole::Host).is_ok());
        assert_eq!(
            may_decide(CallRole::Member),
            Err(ConversationError::NotModerator)
        );
        assert_eq!(
            may_decide(CallRole::Guest),
            Err(ConversationError::NotModerator)
        );
    }

    #[test]
    fn moderator_of_the_room_hosts_the_call() {
        assert_eq!(role_for(MemberRole::Owner, false), CallRole::Host);
        assert_eq!(role_for(MemberRole::Moderator, false), CallRole::Host);
        assert_eq!(role_for(MemberRole::Member, false), CallRole::Member);
        assert_eq!(role_for(MemberRole::Member, true), CallRole::Host);
    }

    #[test]
    fn participant_limit_is_clamped() {
        assert_eq!(clamp_max_participants(None), DEFAULT_MAX_PARTICIPANTS);
        assert_eq!(clamp_max_participants(Some(0)), DEFAULT_MAX_PARTICIPANTS);
        assert_eq!(clamp_max_participants(Some(8)), 8);
        assert_eq!(
            clamp_max_participants(Some(MAX_PARTICIPANTS_CAP + 1)),
            MAX_PARTICIPANTS_CAP
        );
    }

    #[test]
    fn non_member_without_a_link_is_denied() {
        assert_eq!(
            link_required_denial(false, false),
            Err(ConversationError::NotMember)
        );
        assert!(link_required_denial(false, true).is_ok());
        assert!(link_required_denial(true, false).is_ok());
    }

    #[test]
    fn a_second_active_call_in_the_room_is_refused() {
        assert_eq!(start_outcome(None), Ok(()));
        assert_eq!(
            start_outcome(Some(uuid::Uuid::nil())),
            Err(ConversationError::CallAlreadyActive)
        );
    }

    #[test]
    fn decision_words_are_typed() {
        assert_eq!(parse_decision("ADMIT"), Ok(true));
        assert_eq!(parse_decision("deny"), Ok(false));
        assert_eq!(
            parse_decision("maybe"),
            Err(ConversationError::WaitingRequestUnknown)
        );
        assert_eq!(normalize_call_type(Some("video")), "video");
        assert_eq!(normalize_call_type(Some("hologram")), "audio");
    }
}
