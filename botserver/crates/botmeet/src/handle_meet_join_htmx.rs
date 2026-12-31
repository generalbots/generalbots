use super::*;

use axum::extract::{Extension, State};
use axum::http::{HeaderMap, StatusCode};
use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;
use service::shared_meeting_service;
use std::sync::Arc;

use crate::join_membership::record_join_membership;
use axum::response::IntoResponse;

/// Resolve a published meeting code to the same room as signaling. The
/// membership write still checks the authenticated organization and branch.
async fn room_id_for(state: &Arc<AppState>, code: &str) -> Option<String> {
    if let Ok(parsed) = uuid::Uuid::parse_str(code) {
        return Some(parsed.to_string());
    }
    use diesel::prelude::*;
    use botschema::meeting_rooms::dsl::{meeting_rooms, id, room_code};
    let pool = state.conn.clone();
    let code = code.to_owned();
    tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().ok()?;
        meeting_rooms.filter(room_code.eq(code)).select(id)
            .first::<uuid::Uuid>(&mut conn).ok().map(|value| value.to_string())
    }).await.ok().flatten()
}

pub async fn handle_meet_join_htmx(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    user: Option<Extension<AuthenticatedUser>>,
    Form(payload): Form<MeetJoinHtmxRequest>,
) -> impl IntoResponse {
    let Some(Extension(authenticated)) = user.filter(|Extension(user)| user.is_authenticated()) else {
        return (StatusCode::UNAUTHORIZED, Html("Authentication required".to_string())).into_response();
    };
    let fallback_name = if authenticated.username.trim().is_empty() {
        authenticated.email.clone().unwrap_or_else(|| "Guest".to_string())
    } else { authenticated.username.clone() };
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
    let participant_id = Some(authenticated.user_id.to_string());
    let code = room.clone();
    let Some(room) = room_id_for(&state, room.trim()).await else {
        return (StatusCode::FORBIDDEN, Html("Meeting room unavailable or access denied".to_string())).into_response();
    };

    if let Err(error) = record_join_membership(&state, &room, &authenticated, &name, &headers).await {
        log::warn!("meet join membership for room {room} rejected: {error}");
        return (StatusCode::FORBIDDEN, Html("Meeting room unavailable or access denied".to_string())).into_response();
    }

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
                log::warn!("meet ensure_room for persisted room {room} failed: {error}");
            }
            service.join_room(&room, name.clone(), participant_id).await
        }
    };
    match joined {
        Ok(participant) => {
            let display_name = participant.name;
            let trigger = format!(r#"{{"gb-meet-joined":{{"room_id":"{room}"}}}}"#);
            (
                [(
                    axum::http::header::HeaderName::from_static("hx-trigger"),
                    axum::http::HeaderValue::from_str(&trigger)
                        .unwrap_or_else(|_| axum::http::HeaderValue::from_static("{}")),
                )],
                render_meeting_room(&code, &display_name),
            ).into_response()
        }
        Err(error) => {
            log::warn!("meet join for room {room} failed: {error}");
            (StatusCode::INTERNAL_SERVER_ERROR, Html("Meeting join failed".to_string())).into_response()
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
