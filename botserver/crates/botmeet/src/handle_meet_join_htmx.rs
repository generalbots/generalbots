use super::*;

use axum::extract::{Extension, State};
use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;
use service::shared_meeting_service;
use std::sync::Arc;

use crate::join_membership::record_join_membership;
use axum::response::IntoResponse;

/// A typed meeting code maps to one stable room UUID, so both participants of
/// "UAT3048C" resolve to the same row the guarded socket checks (#3048).
fn room_id_for(code: &str) -> String {
    match uuid::Uuid::parse_str(code) {
        Ok(id) => id.to_string(),
        Err(_) => uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_OID, code.as_bytes()).to_string(),
    }
}

pub async fn handle_meet_join_htmx(
    State(state): State<Arc<AppState>>,
    user: Option<Extension<AuthenticatedUser>>,
    Form(payload): Form<MeetJoinHtmxRequest>,
) -> impl IntoResponse {
    let authenticated = user.and_then(|Extension(user)| user.is_authenticated().then_some(user));
    let fallback_name = authenticated
        .as_ref()
        .map(|user| {
            if user.username.trim().is_empty() {
                user.email.clone().unwrap_or_else(|| "Guest".to_string())
            } else {
                user.username.clone()
            }
        })
        .unwrap_or_else(|| "Guest".to_string());
    let name = payload
        .user_name
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(fallback_name);
    let room = payload
        .room_id
        .or(payload.meeting_code)
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "default".to_string());
    let participant_id = authenticated
        .as_ref()
        .map(|user| user.user_id.to_string());
    let code = room.clone();
    let room = room_id_for(&room);

    let service = shared_meeting_service(&state);
    // #3047 — a meeting code maps to a stable room UUID. Join once; only when
    // the room does not exist yet create it and retry, so a normal join never
    // appends the same participant twice (the roster showed duplicates).
    let joined = match service
        .join_room(&room, name.clone(), participant_id.clone())
        .await
    {
        Ok(participant) => Ok(participant),
        Err(_) => {
            if let Err(error) = service.ensure_room(&room, &room, &name).await {
                log::warn!("meet ensure_room for {room} failed: {error}");
            }
            service.join_room(&room, name.clone(), participant_id).await
        }
    };
    match joined
    {
        Ok(participant) => {
            if let Some(user) = authenticated.as_ref() {
                if let Err(error) = record_join_membership(&state, &room, user, &name).await {
                    log::warn!("meet join membership for room {room} failed: {error}");
                }
            }
            let display_name = participant.name;
            let trigger = format!(r#"{{"gb-meet-joined":{{"room_id":"{room}"}}}}"#);
            (
                [(
                    axum::http::header::HeaderName::from_static("hx-trigger"),
                    axum::http::HeaderValue::from_str(&trigger)
                        .unwrap_or_else(|_| axum::http::HeaderValue::from_static("{}")),
                )],
                render_meeting_room(&code, &display_name),
            )
        }
        Err(error) => {
            log::warn!("meet join for room {room} failed: {error}");
            let trigger = format!(r#"{{"gb-meet-joined":{{"room_id":"{room}"}}}}"#);
            (
                [(
                    axum::http::header::HeaderName::from_static("hx-trigger"),
                    axum::http::HeaderValue::from_str(&trigger)
                        .unwrap_or_else(|_| axum::http::HeaderValue::from_static("{}")),
                )],
                render_meeting_room(&code, &name),
            )
        }
    }
}

fn render_meeting_room(room: &str, name: &str) -> Html<String> {
    let escaped_name = name.replace('<', "&lt;").replace('>', "&gt;");
    let escaped_room = room.replace('<', "&lt;").replace('>', "&gt;");

    let html = format!(
        r##"<div class="meeting-room" id="meeting-room">
        <header class="room-header">
            <div class="room-info">
                <h2 id="room-title">Meeting Room</h2>
                <span class="room-id">Room: {room}</span>
                <span class="room-participant">Joined as {name}</span>
            </div>
            <div class="room-actions">
                <button class="btn-secondary" hx-post="/api/meet/mute-all" hx-swap="none">Mute All</button>
                <button class="btn-secondary" onclick="leaveMeeting()">Leave</button>
            </div>
        </header>
        <div class="meeting-grid">
            <div class="participant-tile local">
                <video autoplay muted playsinline></video>
                <span class="participant-name">{name}</span>
            </div>
        </div>
        </div>"##,
        room = escaped_room,
        name = escaped_name,
    );

    Html(html)
}
