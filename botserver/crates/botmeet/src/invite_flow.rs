//! Invite flow shared by the meeting dialog and the room-scoped API (#3351).
//!
//! `POST /api/meet/invite` used to answer `{"status":"invites_sent"}` without
//! storing anything: no invite row, no link, no expiry. It now creates the
//! same persisted, expiring token as `POST /api/meet/conversations/:id/invites`,
//! so the participants dialog, the room admin panel and `accept_invite` all
//! read one store. The token is only serialized into the response; it is never
//! logged.

use axum::http::StatusCode;
use std::sync::Arc;

use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;
use uuid::Uuid;

use crate::conversation_errors::{error_response, ConversationError};
use crate::room_handlers::{member_for, ApiError};
use crate::room_store::{self, CreateInviteRequest, InviteCreated};
use crate::{room_persistence, service};

/// Seven days, matching the room-admin default.
pub const DEFAULT_INVITE_SECONDS: i64 = 7 * 24 * 60 * 60;
pub const MAX_INVITE_SECONDS: i64 = 30 * 24 * 60 * 60;
pub const DEFAULT_INVITE_USES: i32 = 10;
pub const MAX_INVITE_USES: i32 = 1000;

/// Link an invited person opens. The token is the credential.
pub fn invite_link(token: &str) -> String {
    format!("/meet?invite={token}")
}

/// Plain room link, so the dialog can still show where the meeting lives.
pub fn room_link(room_id: Uuid) -> String {
    format!("/meet?room={room_id}")
}

/// Validate the dialog fields once, so both the legacy endpoint and the UI get
/// the same defaults and the same refusal instead of a silent success.
pub fn invite_request(
    role: Option<&str>,
    expires_in_seconds: Option<i64>,
    max_uses: Option<i32>,
) -> Result<CreateInviteRequest, ConversationError> {
    let role = role.unwrap_or("member").trim();
    room_store::invite_role(role)?;
    let seconds = expires_in_seconds.unwrap_or(DEFAULT_INVITE_SECONDS);
    if seconds <= 0 || seconds > MAX_INVITE_SECONDS {
        return Err(ConversationError::InvalidRoomSetting);
    }
    let uses = max_uses.unwrap_or(DEFAULT_INVITE_USES);
    if uses < 1 || uses > MAX_INVITE_USES {
        return Err(ConversationError::InvalidRoomSetting);
    }
    Ok(CreateInviteRequest {
        invite_type: Some("link".to_string()),
        user_id: None,
        group_id: None,
        email: None,
        role: Some(role.to_string()),
        expires_in_seconds: Some(seconds),
        max_uses: Some(uses),
    })
}

/// Body of a successful create: the token-bearing link plus the room link.
pub fn created_payload(room_id: Uuid, invite: &InviteCreated) -> serde_json::Value {
    serde_json::json!({
        "status": "invite_created",
        "room_id": room_id,
        "link": invite_link(&invite.token),
        "join_url": room_link(room_id),
        "invite": invite,
    })
}

/// Meeting rooms created from the Meet shell live in `meeting_rooms`, not in
/// `meet_conversations`, so the invite store has nothing to attach to. On the
/// first invite we give the live room its conversation space, but only for a
/// caller who can already access that room.
pub async fn ensure_invitable_room(
    state: &Arc<AppState>,
    user: &AuthenticatedUser,
    room_id: Uuid,
) -> Result<(), ApiError> {
    match member_for(state, user, room_id).await {
        Ok(_) => return Ok(()),
        Err((status, _)) if status == StatusCode::NOT_FOUND => {}
        Err(error) => return Err(error),
    }
    let Some(room) = service::shared_meeting_service(state)
        .get_room(&room_id.to_string())
        .await
    else {
        return Err(error_response(&ConversationError::UnknownRoom));
    };
    let allowed = room_persistence::user_can_access_room(state, &room_id.to_string(), user.user_id)
        .await
        .map_err(|error| {
            log::error!("meeting room access check failed: {error}");
            error_response(&ConversationError::Internal)
        })?;
    if !allowed {
        return Err(error_response(&ConversationError::NotMember));
    }
    let owner = match Uuid::parse_str(room.created_by.trim()) {
        Ok(id) if !id.is_nil() => id,
        _ => user.user_id,
    };
    room_store::ensure_room_conversation(
        &state.conn,
        room_id,
        &room.name,
        owner,
        Some(user.user_id),
    )
    .await
    .map_err(|error| error_response(&error))?;
    member_for(state, user, room_id).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::{created_payload, invite_link, invite_request, room_link};
    use crate::room_store::InviteCreated;
    use uuid::Uuid;

    fn invite() -> InviteCreated {
        InviteCreated {
            id: Uuid::nil(),
            conversation_id: Uuid::nil(),
            token: "abc123".to_string(),
            invite_type: "link".to_string(),
            role: "member".to_string(),
            expires_at: None,
            max_uses: Some(10),
            uses: 0,
        }
    }

    #[test]
    fn links_use_the_meet_entry_points() {
        assert_eq!(invite_link("abc123"), "/meet?invite=abc123");
        assert_eq!(
            room_link(Uuid::nil()),
            "/meet?room=00000000-0000-0000-0000-000000000000"
        );
    }

    #[test]
    fn invite_request_defaults_are_persistable() {
        let request = invite_request(None, None, None).expect("defaults are valid");
        assert_eq!(request.role.as_deref(), Some("member"));
        assert_eq!(request.expires_in_seconds, Some(super::DEFAULT_INVITE_SECONDS));
        assert_eq!(request.max_uses, Some(super::DEFAULT_INVITE_USES));
        assert_eq!(request.invite_type.as_deref(), Some("link"));
    }

    #[test]
    fn invite_request_rejects_owner_role_and_out_of_range_values() {
        assert!(invite_request(Some("owner"), None, None).is_err());
        assert!(invite_request(None, Some(0), None).is_err());
        assert!(invite_request(None, Some(super::MAX_INVITE_SECONDS + 1), None).is_err());
        assert!(invite_request(None, None, Some(0)).is_err());
        assert!(invite_request(None, None, Some(super::MAX_INVITE_USES + 1)).is_err());
    }

    #[test]
    fn created_payload_carries_one_token_link() {
        let invite = invite();
        let payload = created_payload(Uuid::nil(), &invite);
        assert_eq!(payload["status"], "invite_created");
        assert_eq!(payload["link"], "/meet?invite=abc123");
        assert_eq!(
            payload["join_url"],
            "/meet?room=00000000-0000-0000-0000-000000000000"
        );
        assert_eq!(payload["invite"]["role"], "member");
        assert!(payload["invite"].get("token_hash").is_none());
    }
}
