//! Presence and attention handlers for meet rooms (#3150).
//!
//! Every endpoint is room-scoped and proves membership through
//! [`require_member`] before reading or writing anything, so a user id in a
//! response can never describe a room the caller cannot see. Presence is only
//! written by the caller's own heartbeat: there is no endpoint that lets one
//! member mark another online.

use axum::{
    extract::{Extension, Path, Query, State},
    http::StatusCode,
    response::Json,
};
use chrono::Utc;
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;

use crate::conversation_errors::error_response;
use crate::conversation_notifications::{
    self, NotificationItem, NotificationKind, NotificationPreference,
};
use crate::conversation_presence::{self, PresenceState};
use crate::conversation_reads;
use crate::conversation_types::{
    NotificationPreferenceRequest, NotificationPreferenceResponse, PresenceHeartbeatRequest,
    PresenceResponse, ReadStateResponse, SuccessResponse,
};

type ApiError = (StatusCode, Json<serde_json::Value>);

async fn member(
    state: &Arc<AppState>,
    user: &AuthenticatedUser,
    conversation_id: Uuid,
) -> Result<crate::conversation_access::RoomMembership, ApiError> {
    let scope = crate::conversation_access::scope_for(&state.conn, user).await;
    crate::conversation_access::require_member(&state.conn, conversation_id, scope)
        .await
        .map_err(|error| error_response(&error))
}

/// `POST /:id/presence` — one heartbeat.
///
/// The body is optional: an empty heartbeat means "I am here and visible".
/// `state` may only be `online`, `away` or `busy`; anything else answers
/// `invalid_presence_state` rather than pretending the person is online.
pub async fn heartbeat(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
    body: Option<Json<PresenceHeartbeatRequest>>,
) -> Result<Json<PresenceResponse>, ApiError> {
    let member = member(&state, &user, conversation_id).await?;
    // The nil principal is the shared anonymous identity of a public room; it
    // has no presence of its own to publish.
    if member.user_id.is_nil() {
        return Ok(Json(PresenceResponse {
            user_id: Uuid::nil(),
            state: PresenceState::Offline.as_str().to_string(),
            last_seen_at: None,
            visible: false,
        }));
    }
    let request = body.map(|Json(request)| request);
    let raw = request
        .as_ref()
        .and_then(|request| request.state.as_deref())
        .unwrap_or("online");
    let presence_state = PresenceState::from_heartbeat(raw).map_err(|error| error_response(&error))?;
    let visible = request
        .as_ref()
        .and_then(|request| request.visible)
        .unwrap_or(true);
    let view = conversation_presence::heartbeat(
        &state.conn,
        conversation_id,
        member.user_id,
        presence_state,
        visible,
        Utc::now(),
    )
    .await
    .map_err(|error| error_response(&error))?;
    Ok(Json(PresenceResponse {
        user_id: member.user_id,
        state: view.state.as_str().to_string(),
        last_seen_at: view.last_seen_at,
        visible: view.visible,
    }))
}

/// `GET /:id/presence` — every active member's presence, as the caller may
/// see it. A user who hid presence is reported as offline with no timestamp.
pub async fn list_presence(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
) -> Result<Json<Vec<PresenceResponse>>, ApiError> {
    let member = member(&state, &user, conversation_id).await?;
    let entries = conversation_presence::list_presence(
        &state.conn,
        conversation_id,
        member.user_id,
        Utc::now(),
    )
    .await
    .map_err(|error| error_response(&error))?;
    Ok(Json(
        entries
            .into_iter()
            .map(|(user_id, view)| PresenceResponse {
                user_id,
                state: view.state.as_str().to_string(),
                last_seen_at: view.last_seen_at,
                // The privacy switch is the caller's own business; another
                // member cannot tell whether someone chose to appear offline
                // or simply left.
                visible: user_id != member.user_id || view.visible,
            })
            .collect(),
    ))
}

/// `DELETE /:id/presence` — an explicit goodbye.
///
/// A page that is closing cannot wait for the TTL to expire, so it removes its
/// own row; everyone else then reads the member as offline immediately. The
/// stored last-seen timestamp stays available through the row until the next
/// heartbeat replaces it, so the presence list still reports when the person
/// was last here.
pub async fn go_offline(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
) -> Result<Json<SuccessResponse>, ApiError> {
    let member = member(&state, &user, conversation_id).await?;
    if !member.user_id.is_nil() {
        conversation_presence::go_offline(&state.conn, conversation_id, member.user_id)
            .await
            .map_err(|error| error_response(&error))?;
    }
    Ok(Json(SuccessResponse {
        success: true,
        message: None,
    }))
}

/// `GET /:id/read` — the caller's marker, unread and mention counts.
pub async fn get_read_state(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
) -> Result<Json<ReadStateResponse>, ApiError> {
    let member = member(&state, &user, conversation_id).await?;
    conversation_reads::read_state(&state.conn, conversation_id, member.user_id)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

#[derive(Debug, Deserialize)]
pub struct RoomNotificationQuery {
    pub unread: Option<bool>,
}

/// `GET /:id/notifications` — the caller's notifications in this room,
/// newest first and bounded by the store (50).
pub async fn list_room_notifications(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
    Query(query): Query<RoomNotificationQuery>,
) -> Result<Json<Vec<NotificationItem>>, ApiError> {
    let member = member(&state, &user, conversation_id).await?;
    conversation_notifications::list_notifications(
        &state.conn,
        member.user_id,
        query.unread.unwrap_or(false),
        Some(conversation_id),
    )
    .await
    .map(Json)
    .map_err(|error| error_response(&error))
}

/// `POST /:id/notifications/:notification_id/read` — mark one read. The room
/// in the path must own the notification, so an id from another room is not
/// accepted even for its real recipient.
pub async fn read_room_notification(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((conversation_id, notification_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<SuccessResponse>, ApiError> {
    let member = member(&state, &user, conversation_id).await?;
    conversation_notifications::mark_notification_read_in_room(
        &state.conn,
        notification_id,
        member.user_id,
        conversation_id,
    )
    .await
    .map(|_| {
        Json(SuccessResponse {
            success: true,
            message: None,
        })
    })
    .map_err(|error| error_response(&error))
}

/// `GET /:id/notification-preference` — the caller's attention mode.
pub async fn get_preference(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
) -> Result<Json<NotificationPreferenceResponse>, ApiError> {
    let member = member(&state, &user, conversation_id).await?;
    conversation_notifications::preference(&state.conn, conversation_id, member.user_id)
        .await
        .map(|mode| {
            Json(NotificationPreferenceResponse {
                conversation_id,
                mode: mode.as_str().to_string(),
            })
        })
        .map_err(|error| error_response(&error))
}

/// `PUT /:id/notification-preference` — `all`, `mentions` or `muted`.
pub async fn set_preference(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
    Json(request): Json<NotificationPreferenceRequest>,
) -> Result<Json<NotificationPreferenceResponse>, ApiError> {
    let member = member(&state, &user, conversation_id).await?;
    let mode = NotificationPreference::from_raw(&request.mode)
        .map_err(|error| error_response(&error))?;
    conversation_notifications::set_preference(
        &state.conn,
        conversation_id,
        member.user_id,
        mode,
    )
    .await
    .map(|mode| {
        Json(NotificationPreferenceResponse {
            conversation_id,
            mode: mode.as_str().to_string(),
        })
    })
    .map_err(|error| error_response(&error))
}

/// The machine code of a notification reason, exposed for the UI's labels.
pub fn notification_kind_code(kind: NotificationKind) -> &'static str {
    kind.as_str()
}

#[cfg(test)]
mod tests {
    use super::notification_kind_code;
    use crate::conversation_notifications::NotificationKind;

    #[test]
    fn notification_reasons_are_stable_machine_codes() {
        assert_eq!(notification_kind_code(NotificationKind::Mention), "mention");
        assert_eq!(notification_kind_code(NotificationKind::Reply), "reply");
        assert_eq!(
            notification_kind_code(NotificationKind::ThreadReply),
            "thread_reply"
        );
        assert_eq!(notification_kind_code(NotificationKind::Message), "message");
    }
}
