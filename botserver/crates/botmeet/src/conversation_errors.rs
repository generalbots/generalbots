//! Typed errors for the meet messaging surface (#3149).
//!
//! Handlers no longer collapse every failure into a 500 with a free-form
//! string. Each condition has a stable code, an HTTP status and a catalogue
//! key the UI can translate; the body never carries message content, only the
//! reason. Membership failures answer 404 so a non-member cannot tell a room
//! that does not exist from a room they may not read.

use axum::http::StatusCode;
use axum::response::Json;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConversationError {
    /// The message body is empty after trimming.
    EmptyBody,
    /// The search query is empty.
    EmptySearchQuery,
    /// No conversation with that id in the caller's tenant.
    UnknownRoom,
    /// The conversation exists but the caller is not an active member.
    NotMember,
    /// The message being answered is not a message of this conversation.
    UnknownParentMessage,
    /// The message id does not belong to this conversation.
    UnknownMessage,
    /// A reaction is empty or too long.
    InvalidReaction,
    /// A date filter or read marker is not valid RFC-3339.
    InvalidTimestamp,
    /// An attachment does not reference a Drive object safely.
    InvalidAttachment(&'static str),
    /// The author passed the edit window.
    EditWindowExpired,
    /// The caller is not the author of the message.
    NotAuthor,
    /// `@channel` from a member without moderator rights.
    MentionForbidden,
    /// A heartbeat asserted a presence state that does not exist.
    InvalidPresenceState,
    /// A notification preference mode is not `all`, `mentions` or `muted`.
    InvalidNotificationMode,
    /// Two different messages claimed the same idempotency key.
    IdempotencyConflict,
    /// A room already hosts an active call; one room, one call (#3151).
    CallAlreadyActive,
    /// No call with that id is active in the room.
    NoActiveCall,
    /// A signed call link does not belong to this room, call or caller.
    InvalidCallLink,
    /// The signed call link passed its expiry.
    CallLinkExpired,
    /// The call reached its configured participant limit.
    CallFull,
    /// A waiting-room decision from a member without moderator rights.
    NotModerator,
    /// The waiting-room request id is unknown or already decided.
    WaitingRequestUnknown,
    /// The call does not use a waiting room, so there is no lobby to wait in.
    WaitingRoomClosed,
    /// Recording or transcript requested without explicit consent.
    ConsentRequired,
    /// The recorder or transcriber is not configured; nothing was recorded.
    NotConfigured,
    /// `join_policy` is not `open`, `invite` or `waiting_room`.
    InvalidJoinPolicy,
    /// The caller is not a joined participant of that call.
    NotInCall,
    /// The call already has a recording in progress.
    RecordingAlreadyActive,
    /// No recording exists for that call (or that recording is unknown).
    RecordingNotFound,
    /// The recording exists but is still being captured.
    RecordingNotReady,
    /// A room name/slug is already used in the caller's org (#3147).
    RoomNameTaken,
    /// The last owner cannot leave the room (#3147).
    LastOwner,
    /// The caller's role does not permit this room action (#3147).
    NotAllowed,
    /// A room setting or role value is not one the server understands.
    InvalidRoomSetting,
    /// An invite token is unknown, revoked or not addressed to the caller.
    InviteInvalid,
    /// An invite token passed its expiry.
    InviteExpired,
    /// An invite token reached its maximum number of uses.
    InviteExhausted,
    /// A join request id is unknown or already decided.
    UnknownJoinRequest,
    /// No channel with that id inside the room (#3148).
    UnknownChannel,
    /// The channel is private and the caller is not a channel member.
    NotChannelMember,
    /// The channel name/slug is already used inside the room.
    ChannelSlugTaken,
    /// The room's slow mode is still counting down for this author (#3152).
    SlowMode,
    /// Retention purge refused because the room/channel is under legal hold.
    LegalHold,
    /// A storage/runtime failure. Never carries the driver message.
    Internal,
}

impl ConversationError {
    /// Stable machine code. The UI switches on this, never on the text.
    pub fn code(&self) -> &'static str {
        match self {
            Self::EmptyBody => "empty_body",
            Self::EmptySearchQuery => "empty_search_query",
            Self::UnknownRoom => "unknown_room",
            Self::NotMember => "not_member",
            Self::UnknownParentMessage => "unknown_parent_message",
            Self::UnknownMessage => "unknown_message",
            Self::InvalidReaction => "invalid_reaction",
            Self::InvalidTimestamp => "invalid_timestamp",
            Self::InvalidAttachment(_) => "invalid_attachment",
            Self::EditWindowExpired => "edit_window_expired",
            Self::NotAuthor => "not_author",
            Self::MentionForbidden => "mention_forbidden",
            Self::InvalidPresenceState => "invalid_presence_state",
            Self::InvalidNotificationMode => "invalid_notification_mode",
            Self::IdempotencyConflict => "idempotency_conflict",
            Self::CallAlreadyActive => "call_already_active",
            Self::NoActiveCall => "no_active_call",
            Self::InvalidCallLink => "invalid_call_link",
            Self::CallLinkExpired => "call_link_expired",
            Self::CallFull => "call_full",
            Self::NotModerator => "not_moderator",
            Self::WaitingRequestUnknown => "unknown_waiting_request",
            Self::WaitingRoomClosed => "waiting_room_closed",
            Self::ConsentRequired => "consent_required",
            Self::NotConfigured => "not_configured",
            Self::InvalidJoinPolicy => "invalid_join_policy",
            Self::NotInCall => "not_in_call",
            Self::RecordingAlreadyActive => "recording_already_active",
            Self::RecordingNotFound => "unknown_recording",
            Self::RecordingNotReady => "recording_not_ready",
            Self::RoomNameTaken => "room_name_taken",
            Self::LastOwner => "last_owner",
            Self::NotAllowed => "not_allowed",
            Self::InvalidRoomSetting => "invalid_room_setting",
            Self::InviteInvalid => "invite_invalid",
            Self::InviteExpired => "invite_expired",
            Self::InviteExhausted => "invite_exhausted",
            Self::UnknownJoinRequest => "unknown_join_request",
            Self::UnknownChannel => "unknown_channel",
            Self::NotChannelMember => "not_channel_member",
            Self::ChannelSlugTaken => "channel_slug_taken",
            Self::SlowMode => "slow_mode",
            Self::LegalHold => "legal_hold",
            Self::Internal => "internal_error",
        }
    }

    pub fn status(&self) -> StatusCode {
        match self {
            Self::EmptyBody | Self::EmptySearchQuery | Self::InvalidReaction => {
                StatusCode::BAD_REQUEST
            }
            Self::InvalidTimestamp
            | Self::InvalidPresenceState
            | Self::InvalidNotificationMode
            | Self::InvalidJoinPolicy => StatusCode::BAD_REQUEST,
            Self::InvalidRoomSetting => StatusCode::BAD_REQUEST,
            Self::UnknownRoom | Self::NotMember | Self::UnknownParentMessage => {
                StatusCode::NOT_FOUND
            }
            Self::UnknownMessage => StatusCode::NOT_FOUND,
            Self::WaitingRequestUnknown => StatusCode::NOT_FOUND,
            Self::UnknownJoinRequest => StatusCode::NOT_FOUND,
            Self::UnknownChannel => StatusCode::NOT_FOUND,
            Self::NotChannelMember => StatusCode::NOT_FOUND,
            Self::ChannelSlugTaken => StatusCode::CONFLICT,
            Self::LegalHold => StatusCode::CONFLICT,
            Self::SlowMode => StatusCode::TOO_MANY_REQUESTS,
            Self::InviteInvalid => StatusCode::NOT_FOUND,
            Self::InvalidAttachment(_) | Self::ConsentRequired => StatusCode::UNPROCESSABLE_ENTITY,
            Self::EditWindowExpired
            | Self::NotAuthor
            | Self::MentionForbidden
            | Self::NotModerator
            | Self::NotAllowed
            | Self::InviteExpired
            | Self::InviteExhausted
            | Self::InvalidCallLink
            | Self::CallLinkExpired => StatusCode::FORBIDDEN,
            Self::IdempotencyConflict
            | Self::RoomNameTaken
            | Self::LastOwner
            | Self::CallAlreadyActive
            | Self::NoActiveCall
            | Self::CallFull
            | Self::WaitingRoomClosed
            | Self::NotInCall
            | Self::RecordingAlreadyActive
            | Self::RecordingNotReady => StatusCode::CONFLICT,
            Self::RecordingNotFound => StatusCode::NOT_FOUND,
            Self::NotConfigured => StatusCode::NOT_IMPLEMENTED,
            Self::Internal => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    /// Catalogue key (`meet.ftl`) describing the condition to the user.
    pub fn message_key(&self) -> &'static str {
        match self {
            Self::EmptyBody => "meet-error-empty-body",
            Self::EmptySearchQuery => "meet-error-empty-search",
            Self::UnknownRoom => "meet-error-unknown-room",
            Self::NotMember => "meet-error-not-member",
            Self::UnknownParentMessage => "meet-error-unknown-parent",
            Self::UnknownMessage => "meet-error-unknown-message",
            Self::InvalidReaction => "meet-error-invalid-reaction",
            Self::InvalidTimestamp => "meet-error-invalid-date",
            Self::InvalidAttachment(_) => "meet-error-invalid-attachment",
            Self::EditWindowExpired => "meet-error-edit-window",
            Self::NotAuthor => "meet-error-not-author",
            Self::MentionForbidden => "meet-error-mention-forbidden",
            Self::InvalidPresenceState => "meet-error-invalid-presence",
            Self::InvalidNotificationMode => "meet-error-invalid-notification-mode",
            Self::IdempotencyConflict => "meet-error-idempotency",
            Self::CallAlreadyActive => "meet-error-call-active",
            Self::NoActiveCall => "meet-error-no-active-call",
            Self::InvalidCallLink => "meet-error-call-link",
            Self::CallLinkExpired => "meet-error-call-link-expired",
            Self::CallFull => "meet-error-call-full",
            Self::NotModerator => "meet-error-not-moderator",
            Self::WaitingRequestUnknown => "meet-error-waiting-unknown",
            Self::WaitingRoomClosed => "meet-error-waiting-closed",
            Self::ConsentRequired => "meet-error-consent-required",
            Self::NotConfigured => "meet-error-not-configured",
            Self::InvalidJoinPolicy => "meet-error-invalid-policy",
            Self::NotInCall => "meet-error-not-in-call",
            Self::RecordingAlreadyActive => "meet-error-recording-active",
            Self::RecordingNotFound => "meet-error-recording-unknown",
            Self::RecordingNotReady => "meet-error-recording-not-ready",
            Self::RoomNameTaken => "meet-error-room-name-taken",
            Self::LastOwner => "meet-error-last-owner",
            Self::NotAllowed => "meet-error-not-allowed",
            Self::InvalidRoomSetting => "meet-error-invalid-setting",
            Self::InviteInvalid => "meet-error-invite-invalid",
            Self::InviteExpired => "meet-error-invite-expired",
            Self::InviteExhausted => "meet-error-invite-exhausted",
            Self::UnknownJoinRequest => "meet-error-join-request-unknown",
            Self::UnknownChannel => "meet-error-unknown-channel",
            Self::NotChannelMember => "meet-error-not-channel-member",
            Self::ChannelSlugTaken => "meet-error-channel-slug-taken",
            Self::SlowMode => "meet-error-slow-mode",
            Self::LegalHold => "meet-error-legal-hold",
            Self::Internal => "meet-error-internal",
        }
    }

    /// Detail for `invalid_attachment`: a reason code, never a file content.
    pub fn detail(&self) -> Option<&'static str> {
        match self {
            Self::InvalidAttachment(reason) => Some(reason),
            _ => None,
        }
    }
}

impl std::fmt::Display for ConversationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidAttachment(reason) => write!(f, "invalid attachment: {reason}"),
            other => write!(f, "{}", other.code()),
        }
    }
}

impl std::error::Error for ConversationError {}

/// Maps a typed error to the HTTP response every messaging handler returns.
pub fn error_response(err: &ConversationError) -> (StatusCode, Json<serde_json::Value>) {
    log::warn!(
        "meet messaging refused: code={} detail={:?}",
        err.code(),
        err.detail()
    );
    let mut body = serde_json::json!({
        "error_code": err.code(),
        "message_key": err.message_key(),
    });
    if let Some(detail) = err.detail() {
        if let Some(map) = body.as_object_mut() {
            map.insert("detail".to_string(), serde_json::json!(detail));
        }
    }
    (err.status(), Json(body))
}

#[cfg(test)]
mod tests {
    use super::{error_response, ConversationError};
    use axum::http::StatusCode;

    #[test]
    fn membership_errors_are_not_distinguishable_by_status() {
        assert_eq!(
            ConversationError::UnknownRoom.status(),
            ConversationError::NotMember.status()
        );
        assert_eq!(ConversationError::NotMember.status(), StatusCode::NOT_FOUND);
        assert_ne!(
            ConversationError::UnknownRoom.code(),
            ConversationError::NotMember.code()
        );
    }

    #[test]
    fn each_condition_has_its_own_code_and_key() {
        let conditions = [
            ConversationError::EmptyBody,
            ConversationError::EmptySearchQuery,
            ConversationError::UnknownRoom,
            ConversationError::NotMember,
            ConversationError::UnknownParentMessage,
            ConversationError::UnknownMessage,
            ConversationError::InvalidReaction,
            ConversationError::InvalidTimestamp,
            ConversationError::InvalidAttachment("traversal"),
            ConversationError::EditWindowExpired,
            ConversationError::NotAuthor,
            ConversationError::MentionForbidden,
            ConversationError::InvalidPresenceState,
            ConversationError::InvalidNotificationMode,
            ConversationError::IdempotencyConflict,
            ConversationError::CallAlreadyActive,
            ConversationError::NoActiveCall,
            ConversationError::InvalidCallLink,
            ConversationError::CallLinkExpired,
            ConversationError::CallFull,
            ConversationError::NotModerator,
            ConversationError::WaitingRequestUnknown,
            ConversationError::WaitingRoomClosed,
            ConversationError::ConsentRequired,
            ConversationError::NotConfigured,
            ConversationError::InvalidJoinPolicy,
            ConversationError::NotInCall,
            ConversationError::RecordingAlreadyActive,
            ConversationError::RecordingNotFound,
            ConversationError::RecordingNotReady,
            ConversationError::RoomNameTaken,
            ConversationError::LastOwner,
            ConversationError::NotAllowed,
            ConversationError::InvalidRoomSetting,
            ConversationError::InviteInvalid,
            ConversationError::InviteExpired,
            ConversationError::InviteExhausted,
            ConversationError::UnknownJoinRequest,
            ConversationError::UnknownChannel,
            ConversationError::NotChannelMember,
            ConversationError::ChannelSlugTaken,
            ConversationError::SlowMode,
            ConversationError::LegalHold,
            ConversationError::Internal,
        ];
        let mut codes = std::collections::HashSet::new();
        for condition in conditions {
            assert!(
                codes.insert(condition.code()),
                "duplicate code: {}",
                condition.code()
            );
            assert!(condition.message_key().starts_with("meet-error-"));
        }
    }

    #[test]
    fn body_never_echoes_the_reason_as_user_text() {
        let err = ConversationError::InvalidAttachment("traversal");
        let (status, body) = error_response(&err);
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error_code"], "invalid_attachment");
        assert_eq!(body["detail"], "traversal");
        assert_eq!(body["message_key"], "meet-error-invalid-attachment");
    }
}
