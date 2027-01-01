use super::*;

use axum::body::Bytes;
use axum::extract::Query;
use axum::extract::Extension;
use axum::http::HeaderMap;
use service::shared_meeting_service;
use botsecurity::auth::AuthenticatedUser;
use uuid::Uuid;

pub async fn voice_start(
    State(data): State<Arc<AppState>>,
    Json(info): Json<Value>,
) -> impl IntoResponse {
    let session_id = info
        .get("session_id")
        .and_then(|s| s.as_str())
        .unwrap_or("");
    let user_id = info
        .get("user_id")
        .and_then(|u| u.as_str())
        .unwrap_or("user");

    botlog::safe_info!("Voice session start request - session: {session_id}, user: {user_id}");

    match data
        .voice_adapter
        .start_voice_session(session_id, user_id)
        .await
    {
        Ok(token) => {
            botlog::safe_info!("Voice session started successfully for session {session_id}");
            (
                StatusCode::OK,
                Json(serde_json::json!({"token": token, "status": "started"})),
            )
        }
        Err(e) => {
            botlog::safe_error!("Failed to start voice session for session {session_id}: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(
                    serde_json::json!({"error": botsecurity::error_sanitizer::log_and_sanitize_json(&e, "botmeet::voice_start", None)}),
                ),
            )
        }
    }
}
pub async fn voice_stop(
    State(data): State<Arc<AppState>>,
    Json(info): Json<Value>,
) -> impl IntoResponse {
    let session_id = info
        .get("session_id")
        .and_then(|s| s.as_str())
        .unwrap_or("");

    match data.voice_adapter.stop_voice_session(session_id).await {
        Ok(()) => {
            botlog::safe_info!("Voice session stopped successfully for session {session_id}");
            (
                StatusCode::OK,
                Json(serde_json::json!({"status": "stopped"})),
            )
        }
        Err(e) => {
            botlog::safe_error!("Failed to stop voice session for session {session_id}: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(
                    serde_json::json!({"error": botsecurity::error_sanitizer::log_and_sanitize_json(&e, "botmeet::voice_start", None)}),
                ),
            )
        }
    }
}

/// Decodes an `application/x-www-form-urlencoded` body.
///
/// HTMX posts forms urlencoded by default, so the endpoint must read the same
/// contract the markup emits instead of answering 422 (#3045).
fn form_fields(body: &[u8]) -> HashMap<String, String> {
    let text = String::from_utf8_lossy(body);
    let mut out = HashMap::new();
    for pair in text.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let decode = |raw: &str| {
            urlencoding::decode(raw)
                .map(|decoded| decoded.into_owned())
                .unwrap_or_else(|_| raw.replace('+', " "))
        };
        out.insert(decode(key), decode(value));
    }
    out
}

fn is_json(headers: &HeaderMap) -> bool {
    headers
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.starts_with("application/json"))
        .unwrap_or(false)
}

/// `true` unless the caller explicitly sent JSON: an HTML form post is the
/// default for this endpoint.
fn wants_html(headers: &HeaderMap) -> bool {
    !is_json(headers)
}

/// htmx requests carry `HX-Request: true`; keep the JSON contract for every
/// other caller while letting the room-card Join open the room in place.
fn is_htmx_request(headers: &HeaderMap) -> bool {
    headers
        .get("hx-request")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.eq_ignore_ascii_case("true"))
}

fn participant_display_name(user: &AuthenticatedUser) -> String {
    if !user.username.trim().is_empty() && user.username != "anonymous" {
        user.username.clone()
    } else {
        user.email
            .clone()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "Guest".to_string())
    }
}

struct ParsedCreate {
    name: String,
    created_by: String,
    settings: Option<service::MeetingSettings>,
}

fn parse_create_request(headers: &HeaderMap, body: &[u8]) -> Result<ParsedCreate, String> {
    if is_json(headers) {
        let req: CreateMeetingRequest =
            serde_json::from_slice(body).map_err(|e| format!("invalid JSON body: {e}"))?;
        return Ok(ParsedCreate {
            name: req.name,
            created_by: req.created_by,
            settings: req.settings,
        });
    }
    let fields = form_fields(body);
    let name = fields
        .get("title")
        .or_else(|| fields.get("name"))
        .filter(|value| !value.trim().is_empty())
        .cloned()
        .ok_or_else(|| "title is required".to_string())?;
    let created_by = fields
        .get("created_by")
        .filter(|value| !value.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| "user".to_string());
    // An unchecked checkbox is simply absent from the form body.
    let settings = service::MeetingSettings {
        enable_transcription: fields.get("transcription").is_some(),
        enable_recording: fields.get("recording").is_some(),
        bot_enabled: fields.get("ai_assistant").is_some(),
        waiting_room: fields.get("waiting_room").is_some(),
        ..service::MeetingSettings::default()
    };
    Ok(ParsedCreate {
        name,
        created_by,
        settings: Some(settings),
    })
}

fn escape(value: &str) -> String {
    crate::dashboard::escape_html(value)
}

fn render_room_fragment(room: &service::MeetingRoom) -> String {
    let participants = if room.participants.is_empty() {
        String::from("<span class=\"participant-name\">Waiting for others…</span>")
    } else {
        room.participants
            .iter()
            .map(|participant| {
                let mute = if participant.has_audio {
                    "Unmuted"
                } else {
                    "Muted"
                };
                format!(
                    "<span class=\"participant-name\" data-participant-id=\"{id}\">{name} · {mute}</span>",
                    id = escape(&participant.id),
                    name = escape(&participant.name),
                )
            })
            .collect::<Vec<_>>()
            .join("")
    };
    format!(
        r##"<div class="meeting-room" id="meeting-room" data-room-id="{room_id}">
  <header class="room-header">
    <div class="room-info">
      <h2 id="room-title">{title}</h2>
      <span class="room-id" id="room-id">{room_id}</span>
      <span class="connection-status" id="connection-status">Connected</span>
    </div>
    <div class="room-controls-top">
      <button class="control-btn" type="button" onclick="leaveMeeting()">Leave</button>
    </div>
    <input type="hidden" id="room-id-input" name="room_id" value="{room_id}" />
  </header>
  <div class="video-grid" id="video-grid">
    <div class="video-tile local-video">
      <div class="video-overlay">{participants}</div>
    </div>
  </div>
</div>"##,
        room_id = escape(&room.id),
        title = escape(&room.name),
    )
}

pub async fn create_meeting(
    State(state): State<Arc<AppState>>,
    user: Option<Extension<AuthenticatedUser>>,
    headers: HeaderMap,
    body: Bytes,
) -> axum::response::Response {
    let Some(Extension(user)) = user.filter(|Extension(user)| user.is_authenticated()) else {
        return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({"error":"authenticated user required"}))).into_response();
    };
    let payload = match parse_create_request(&headers, &body) {
        Ok(payload) => payload,
        Err(message) => {
            return (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(serde_json::json!({ "error": message })),
            )
                .into_response();
        }
    };

    match shared_meeting_service(&state)
        .create_room(payload.name, user.user_id.to_string(), payload.settings)
        .await
    {
        Ok(room) => {
            info!("Created meeting room: {}", room.id);
            // #3049 — the room only lived in the process map, so the recording
            // start answered 404 and the first joiner owned the persisted row.
            if let Err(e) = crate::room_persistence::remember_created_room(
                &state, &room.id, &room.name, &user, &headers,
            )
            .await
            {
                log::warn!("meeting room {} not persisted: {e}", room.id);
                return (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"error":"meeting room could not be persisted"}))).into_response();
            }
            if let Err(e) = crate::join_membership::record_join_membership(&state, &room.id, &user, &user.username, &headers).await {
                log::warn!("meeting creator membership for {} not persisted: {e}", room.id);
                return (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({"error":"meeting creator membership could not be persisted"}))).into_response();
            }
            if wants_html(&headers) {
                // #3048 — tell the client the created room id (HX-Trigger) and
                // keep the existing room UI; swapping #meeting-room with the
                // create fragment deleted the chat/participants sidebar.
                let trigger = format!(r#"{{"gb-meet-joined":{{"room_id":"{}"}}}}"#, room.id);
                let header = axum::http::HeaderValue::from_str(&trigger)
                    .unwrap_or_else(|_| axum::http::HeaderValue::from_static("{}"));
                (
                    [(
                        axum::http::header::HeaderName::from_static("hx-trigger"),
                        header,
                    )],
                    Html(render_room_fragment(&room)),
                )
                    .into_response()
            } else {
                Json(serde_json::json!(room)).into_response()
            }
        }
        Err(e) => {
            error!("Failed to create meeting room: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(
                    serde_json::json!({"error": botsecurity::error_sanitizer::log_and_sanitize_json(&e.to_string(), "botmeet::voice_start", None)}),
                ),
            )
                .into_response()
        }
    }
}

pub async fn list_rooms(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    user: Option<Extension<AuthenticatedUser>>,
) -> Html<String> {
    let rooms = shared_meeting_service(&state).list_rooms().await;
    let mut seen: std::collections::HashSet<String> =
        rooms.iter().map(|room| room.id.clone()).collect();
    let persisted = match user.as_ref() {
        Some(Extension(user)) if user.is_authenticated() => {
            persisted_rooms(&state, &headers, user).await
        }
        _ => Vec::new(),
    };

    if rooms.is_empty() && persisted.is_empty() {
        return Html(
            r##"<div class="empty-state">
            <div class="empty-icon">📹</div>
            <p>No active rooms</p>
            <p class="empty-hint">Create a new meeting to get started</p>
        </div>"##
                .to_string(),
        );
    }

    let mut html = String::new();
    for room in &rooms {
        let participant_count = room.participants.len();
        html.push_str(&format!(
            r##"<div class="room-card" data-room-id="{id}">
                <div class="room-icon">📹</div>
                <div class="room-info">
                    <h3 class="room-name">{name}</h3>
                    <span class="room-participants">{count} participant(s)</span>
                </div>
                <button class="btn-join" hx-post="/api/meet/rooms/{id}/join" hx-swap="none">Join</button>
            </div>"##,
            id = escape(&room.id),
            name = escape(&room.name),
            count = participant_count,
        ));
    }
    for room in persisted {
        if !seen.insert(room.id.clone()) {
            continue;
        }
        html.push_str(&format!(
            r##"<div class="room-card" data-room-id="{id}" data-room-code="{code}">
                <div class="room-icon">📹</div>
                <div class="room-info">
                    <h3 class="room-name">{name}</h3>
                    <span class="room-participants">{count} participant(s)</span>
                </div>
                <button class="btn-join" hx-post="/api/meet/rooms/{id}/join" hx-swap="none">Join</button>
            </div>"##,
            id = escape(&room.id),
            code = escape(&room.room_code),
            name = escape(&room.name),
            count = room.participant_count,
        ));
    }

    Html(html)
}

struct PersistedRoomCard {
    id: String,
    room_code: String,
    name: String,
    participant_count: i64,
}

async fn persisted_rooms(
    state: &Arc<AppState>,
    headers: &HeaderMap,
    user: &AuthenticatedUser,
) -> Vec<PersistedRoomCard> {
    let Some(org) = botsecurity::tenant::org_from_claims(headers)
        .or(user.organization_id)
        .filter(|id| !id.is_nil())
    else {
        return Vec::new();
    };
    let branch = botsecurity::tenant::branch_from_claims(headers);
    let pool = state.conn.clone();
    tokio::task::spawn_blocking(move || {
        use diesel::prelude::*;
        use diesel::sql_types::{BigInt, Nullable, Text, Uuid as DieselUuid};
        #[derive(diesel::QueryableByName)]
        struct Row {
            #[diesel(sql_type = DieselUuid)]
            id: Uuid,
            #[diesel(sql_type = Text)]
            room_code: String,
            #[diesel(sql_type = Text)]
            name: String,
            #[diesel(sql_type = BigInt)]
            participant_count: i64,
        }
        let mut conn = pool.get().ok()?;
        let rows = diesel::sql_query(
            "SELECT r.id, r.room_code, r.name, \
                    (SELECT count(*)::bigint FROM meeting_participants p \
                     WHERE p.room_id = r.id AND p.is_active = TRUE AND p.left_at IS NULL) \
                        AS participant_count \
             FROM meeting_rooms r \
             WHERE r.org_id = $1 AND ($2::uuid IS NULL OR r.branch_id = $2) \
             ORDER BY r.created_at DESC, r.id ASC LIMIT 50",
        )
        .bind::<DieselUuid, _>(org)
        .bind::<Nullable<DieselUuid>, _>(branch)
        .load::<Row>(&mut conn)
        .ok()?;
        Some(
            rows.into_iter()
                .map(|row| PersistedRoomCard {
                    id: row.id.to_string(),
                    room_code: row.room_code,
                    name: row.name,
                    participant_count: row.participant_count,
                })
                .collect::<Vec<_>>(),
        )
    })
    .await
    .ok()
    .flatten()
    .unwrap_or_default()
}

pub async fn get_room(
    State(state): State<Arc<AppState>>,
    Path(room_id): Path<String>,
) -> impl IntoResponse {
    match shared_meeting_service(&state).get_room(&room_id).await {
        Some(room) => (StatusCode::OK, Json(serde_json::json!(room))),
        None => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({"error": "Room not found"})),
        ),
    }
}

/// Resolves a join name from a JSON body, a urlencoded body, or no body at
/// all (the room card's `hx-post` sends none).
fn parse_join_request(headers: &HeaderMap, body: &[u8]) -> (String, Option<String>) {
    if is_json(headers) {
        if let Ok(req) = serde_json::from_slice::<JoinRoomRequest>(body) {
            return (req.participant_name, req.participant_id);
        }
        return ("Guest".to_string(), None);
    }
    let fields = form_fields(body);
    let name = fields
        .get("participant_name")
        .or_else(|| fields.get("user_name"))
        .filter(|value| !value.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| "Guest".to_string());
    let id = fields
        .get("participant_id")
        .filter(|value| !value.trim().is_empty())
        .cloned();
    (name, id)
}

struct PersistedJoinRoom {
    id: String,
    name: String,
    created_by: String,
}

async fn persisted_room_for_join(
    state: &Arc<AppState>,
    headers: &HeaderMap,
    user: &AuthenticatedUser,
    room_key: &str,
) -> Option<PersistedJoinRoom> {
    let org = botsecurity::tenant::org_from_claims(headers)
        .or(user.organization_id)
        .filter(|id| !id.is_nil())?;
    let branch = botsecurity::tenant::branch_from_claims(headers);
    let room_key = room_key.trim().to_string();
    let pool = state.conn.clone();
    tokio::task::spawn_blocking(move || {
        use diesel::prelude::*;
        use diesel::sql_types::{Nullable, Text, Uuid as DieselUuid};
        #[derive(diesel::QueryableByName)]
        struct Row {
            #[diesel(sql_type = DieselUuid)]
            id: Uuid,
            #[diesel(sql_type = Text)]
            name: String,
            #[diesel(sql_type = DieselUuid)]
            created_by: Uuid,
        }
        let mut conn = pool.get().ok()?;
        let row = diesel::sql_query(
            "SELECT id, name, created_by FROM meeting_rooms \
             WHERE (id::text = $1 OR room_code = $1) AND org_id = $2 \
               AND ($3::uuid IS NULL OR branch_id = $3) LIMIT 1",
        )
        .bind::<Text, _>(&room_key)
        .bind::<DieselUuid, _>(org)
        .bind::<Nullable<DieselUuid>, _>(branch)
        .get_result::<Row>(&mut conn)
        .ok()?;
        Some(PersistedJoinRoom {
            id: row.id.to_string(),
            name: row.name,
            created_by: row.created_by.to_string(),
        })
    })
    .await
    .ok()
    .flatten()
}

async fn persisted_participants(
    state: &Arc<AppState>,
    headers: &HeaderMap,
    user: &AuthenticatedUser,
    room_key: &str,
) -> Option<String> {
    let org = botsecurity::tenant::org_from_claims(headers)
        .or(user.organization_id)
        .filter(|id| !id.is_nil())?;
    let branch = botsecurity::tenant::branch_from_claims(headers);
    let room_key = room_key.trim().to_string();
    let room_key_for_render = room_key.clone();
    let pool = state.conn.clone();
    let rows = tokio::task::spawn_blocking(move || {
        use diesel::prelude::*;
        use diesel::sql_types::{Bool, Nullable, Text, Uuid as DieselUuid};
        #[derive(diesel::QueryableByName)]
        struct Row {
            #[diesel(sql_type = Text)]
            participant_name: String,
            #[diesel(sql_type = Text)]
            role: String,
            #[diesel(sql_type = Bool)]
            has_audio: bool,
        }
        let mut conn = pool.get().ok()?;
        diesel::sql_query(
            "SELECT p.participant_name, p.role, p.has_audio \
             FROM meeting_participants p JOIN meeting_rooms r ON r.id = p.room_id \
             WHERE (r.id::text = $1 OR r.room_code = $1) AND p.is_active = TRUE \
               AND p.left_at IS NULL AND r.org_id = $2 \
               AND ($3::uuid IS NULL OR r.branch_id = $3) \
             ORDER BY p.joined_at ASC, p.id ASC",
        )
        .bind::<Text, _>(&room_key)
        .bind::<DieselUuid, _>(org)
        .bind::<Nullable<DieselUuid>, _>(branch)
        .load::<Row>(&mut conn)
        .ok()
    })
    .await
    .ok()
    .flatten()?;
    if rows.is_empty() {
        return None;
    }
    let body = rows
        .into_iter()
        .map(|row| {
            let mute_class = if row.has_audio { "unmuted" } else { "muted" };
            let mute_label = if row.has_audio { "Unmuted" } else { "Muted" };
            format!(
                r##"<div class="participant-row" data-participant-role="{role}">
            <span class="participant-name">{name}</span>
            <span class="participant-mute {mute_class}">{mute_label}</span>
        </div>"##,
                role = escape(&row.role),
                name = escape(&row.participant_name),
                mute_class = mute_class,
                mute_label = mute_label,
            )
        })
        .collect::<String>();
    Some(format!(
        r##"<div class="participants-list-inner" data-room-id="{room_id}">{body}</div>"##,
        room_id = escape(&room_key_for_render),
    ))
}

pub async fn join_room(
    State(state): State<Arc<AppState>>,
    Path(room_id): Path<String>,
    user: Option<Extension<AuthenticatedUser>>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let htmx = is_htmx_request(&headers);
    let (mut participant_name, participant_id) = parse_join_request(&headers, &body);
    let actor = user
        .as_ref()
        .and_then(|Extension(actor)| actor.is_authenticated().then(|| actor.clone()));
    if htmx && participant_name == "Guest" {
        if let Some(actor) = actor.as_ref() {
            participant_name = participant_display_name(actor);
        }
    }
    let mut canonical_id = room_id.clone();
    let mut persisted = None;
    if let Some(actor) = actor.as_ref() {
        if let Some(room) = persisted_room_for_join(&state, &headers, actor, &room_id).await {
            canonical_id = room.id.clone();
            persisted = Some(room);
        }
    }
    if let (Some(room), Some(actor)) = (persisted.as_ref(), actor.as_ref()) {
        if let Err(error) = crate::join_membership::record_join_membership(
            &state,
            &room.id,
            actor,
            &participant_name,
            &headers,
        )
        .await
        {
            log::warn!("meet join membership for room {} rejected: {error}", room.id);
            return (
                StatusCode::FORBIDDEN,
                Html("Meeting room unavailable or access denied".to_string()),
            )
                .into_response();
        }
        if let Err(error) = shared_meeting_service(&state)
            .ensure_room(&room.id, &room.name, &room.created_by)
            .await
        {
            log::warn!("meet ensure_room for persisted room {} failed: {error}", room.id);
        }
    }

    match shared_meeting_service(&state)
        .join_room(&canonical_id, participant_name, participant_id)
        .await
    {
        Ok(participant) => {
            info!("Participant {} joined room {canonical_id}", participant.id);
            if htmx {
                // The /meet shell already owns the full #meeting-room markup
                // (sidebar, polls, participants). Do not swap the JSON/fragment
                // into it: fire the same join event that room creation uses so
                // the UI reveals and binds the existing room in place.
                let trigger = serde_json::json!({
                    "gb-meet-joined": { "room_id": canonical_id.as_str() }
                })
                .to_string();
                let header = axum::http::HeaderValue::from_str(&trigger)
                    .unwrap_or_else(|_| axum::http::HeaderValue::from_static("{}"));
                let fragment = match shared_meeting_service(&state).get_room(&canonical_id).await {
                    Some(room) => render_room_fragment(&room),
                    None => String::new(),
                };
                (
                    [(
                        axum::http::header::HeaderName::from_static("hx-trigger"),
                        header,
                    )],
                    Html(fragment),
                )
                    .into_response()
            } else {
                (StatusCode::OK, Json(serde_json::json!(participant))).into_response()
            }
        }
        Err(e) => {
            error!("Failed to join room {canonical_id}: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(
                    serde_json::json!({"error": botsecurity::error_sanitizer::log_and_sanitize_json(&e.to_string(), "botmeet::voice_start", None)}),
                ),
            )
                .into_response()
        }
    }
}

/// Query for the participants fragment (`hx-include="#room-id-input"`).
#[derive(Debug, Deserialize, Default)]
pub struct ParticipantsQuery {
    #[serde(default)]
    pub room_id: Option<String>,
}

/// Renders the live participant list of a room with each participant's mute
/// state (#3047). Reads the same process-wide service the join path writes to,
/// so both users appear as soon as the second one joins.
pub async fn all_participants(
    State(state): State<Arc<AppState>>,
    Query(query): Query<ParticipantsQuery>,
    headers: HeaderMap,
    user: Option<Extension<AuthenticatedUser>>,
) -> Html<String> {
    if let (Some(room_key), Some(Extension(actor))) = (
        query
            .room_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty()),
        user.as_ref(),
    ) {
        if actor.is_authenticated() {
            if let Some(html) = persisted_participants(&state, &headers, actor, room_key).await {
                return Html(html);
            }
        }
    }
    let room = match query.room_id.as_deref() {
        Some(room_id) if !room_id.is_empty() => {
            shared_meeting_service(&state).get_room(room_id).await
        }
        _ => None,
    };
    let Some(room) = room else {
        return Html(
            r##"<div class="empty-state">
        <p>No participants</p>
    </div>"##
                .to_string(),
        );
    };
    let rows = room
        .participants
        .iter()
        .map(|participant| {
            let mute_class = if participant.has_audio {
                "unmuted"
            } else {
                "muted"
            };
            let mute_label = if participant.has_audio {
                "Unmuted"
            } else {
                "Muted"
            };
            format!(
                r##"<div class="participant-row" data-participant-id="{id}">
            <span class="participant-name">{name}</span>
            <span class="participant-mute {mute_class}">{mute_label}</span>
        </div>"##,
                id = escape(&participant.id),
                name = escape(&participant.name),
            )
        })
        .collect::<String>();
    Html(format!(
        r##"<div class="participants-list-inner" data-room-id="{room_id}">{rows}</div>"##,
        room_id = escape(&room.id),
    ))
}

pub async fn leave_room(
    State(state): State<Arc<AppState>>,
    Path(room_id): Path<String>,
    Json(payload): Json<LeaveRoomRequest>,
) -> impl IntoResponse {
    let rooms = state
        .extensions
        .get::<SignalingRooms>()
        .await
        .map(|arc| (*arc).clone())
        .unwrap_or_else(|| Arc::new(tokio::sync::RwLock::new(HashMap::new())));

    let mut rooms_guard = rooms.write().await;
    match rooms_guard.get_mut(&room_id) {
        Some(room) => {
            if room.participants.remove(&payload.participant_id).is_some() {
                info!("Participant {} left room {room_id}", payload.participant_id);
                (
                    StatusCode::OK,
                    Json(serde_json::json!({
                        "status": "left",
                        "room_id": room_id,
                        "participant_id": payload.participant_id,
                        "remaining_participants": room.participants.len(),
                    })),
                )
            } else {
                (
                    StatusCode::NOT_FOUND,
                    Json(serde_json::json!({"error": "Participant not found in room"})),
                )
            }
        }
        None => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({"error": "Room not found"})),
        ),
    }
}
