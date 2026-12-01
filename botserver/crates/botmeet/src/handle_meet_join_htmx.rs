use super::*;

use axum::extract::{Extension, State};
use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;
use service::shared_meeting_service;
use std::sync::Arc;

use crate::join_membership::record_join_membership;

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

    match shared_meeting_service(&state)
        .join_room(&room, name.clone(), participant_id)
        .await
    {
        Ok(participant) => {
            if let Some(user) = authenticated.as_ref() {
                if let Err(error) = record_join_membership(&state, &room, user, &name).await {
                    log::warn!("meet join membership for room {room} failed: {error}");
                }
            }
            let display_name = participant.name;
            render_meeting_room(&room, &display_name)
        }
        Err(error) => {
            log::warn!("meet join for room {room} failed: {error}");
            render_meeting_room(&room, &name)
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
