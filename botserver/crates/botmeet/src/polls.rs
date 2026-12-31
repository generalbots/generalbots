//! Room-scoped meeting polls (#4754).
//!
//! Poll content and aggregate vote counts use the existing `meeting_polls`
//! row. Room membership and tenant scope come only from the verified user and
//! the persisted meeting room, never from request JSON.

use axum::{
    extract::{Extension, Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;
use diesel::{
    prelude::*,
    sql_types::{Text, Uuid as SqlUuid},
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use crate::recording_access::{is_host_role, room_in_scope, CallerScope, RoomScope};
use crate::recording_routes::{verified_user_id, RouteError};

#[derive(Debug, Deserialize)]
pub struct CreatePollRequest {
    question: String,
    options: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct VotePollRequest {
    option: usize,
}

#[derive(diesel::QueryableByName)]
struct AccessRow {
    #[diesel(sql_type = SqlUuid)]
    org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<SqlUuid>)]
    branch_id: Option<Uuid>,
    #[diesel(sql_type = Text)]
    role: String,
}

#[derive(diesel::QueryableByName)]
struct PollRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    question: String,
    #[diesel(sql_type = Text)]
    options_json: String,
    #[diesel(sql_type = Text)]
    results_json: String,
}

fn fail(status: StatusCode, message: &str) -> RouteError {
    (status, Json(json!({ "error": message })))
}

async fn room_access(
    state: &Arc<AppState>,
    headers: &HeaderMap,
    user: &AuthenticatedUser,
    room_id: Uuid,
) -> Result<AccessRow, RouteError> {
    let user_id = verified_user_id(user)?;
    let pool = state.conn.clone();
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|e| e.to_string())?;
        diesel::sql_query(
            "SELECT r.org_id, r.branch_id, p.role \
             FROM meeting_rooms r JOIN meeting_participants p ON p.room_id = r.id \
             WHERE r.id = $1 AND p.user_id = $2 AND p.left_at IS NULL AND p.is_active = TRUE \
             LIMIT 1",
        )
        .bind::<SqlUuid, _>(room_id)
        .bind::<SqlUuid, _>(user_id)
        .get_result::<AccessRow>(&mut conn)
        .optional()
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| crate::recording_routes::server_error(&e.to_string()))?
    .map_err(|e| crate::recording_routes::server_error(&e))?
    .ok_or_else(|| fail(StatusCode::FORBIDDEN, "Room membership required"))?;
    let caller = CallerScope::from_request(user, headers);
    if !room_in_scope(
        &caller,
        &RoomScope {
            org_id: result.org_id,
            branch_id: result.branch_id.unwrap_or_else(Uuid::nil),
        },
    ) {
        return Err(fail(StatusCode::FORBIDDEN, "Room is outside caller scope"));
    }
    Ok(result)
}

fn legacy_meeting_row(conn: &mut diesel::PgConnection, room_id: Uuid) -> Result<Uuid, String> {
    diesel::sql_query(
        "INSERT INTO meetings (id, room_id, title, status, created_at) \
         SELECT id, id, name, 'active', NOW() FROM meeting_rooms WHERE id = $1 \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(room_id)
    .execute(conn)
    .map_err(|e| format!("ensure meeting poll parent: {e}"))?;
    #[derive(diesel::QueryableByName)]
    struct MeetingIdRow {
        #[diesel(sql_type = SqlUuid)]
        id: Uuid,
    }
    diesel::sql_query(
        "SELECT m.id FROM meetings m JOIN meeting_rooms r ON r.id = m.room_id WHERE r.id = $1 LIMIT 1",
    )
    .bind::<SqlUuid, _>(room_id)
    .get_result::<MeetingIdRow>(conn)
    .map(|row| row.id)
    .map_err(|e| format!("resolve meeting poll parent through room: {e}"))
}

pub async fn list_polls(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<Value>, RouteError> {
    let room_id =
        Uuid::parse_str(&id).map_err(|_| fail(StatusCode::BAD_REQUEST, "Invalid room id"))?;
    room_access(&state, &headers, &user, room_id).await?;
    let pool = state.conn.clone();
    let rows = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|e| e.to_string())?;
        diesel::sql_query(
            "SELECT p.id, p.question, p.options_json, p.results_json FROM meeting_polls p \
             JOIN meetings m ON m.id = p.meeting_id JOIN meeting_rooms r ON r.id = m.room_id \
             WHERE r.id = $1 AND p.is_active = TRUE ORDER BY p.created_at, p.id",
        )
        .bind::<SqlUuid, _>(room_id)
        .load::<PollRow>(&mut conn)
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| crate::recording_routes::server_error(&e.to_string()))?
    .map_err(|e| crate::recording_routes::server_error(&e))?;
    let polls: Result<Vec<Value>, RouteError> = rows
        .into_iter()
        .map(|row| {
            let options: Vec<String> = serde_json::from_str(&row.options_json)
                .map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "Invalid poll options"))?;
            let results: Value = serde_json::from_str(&row.results_json).unwrap_or_else(|_| json!({}));
            let counts = results.get("counts").and_then(Value::as_array).cloned()
                .unwrap_or_else(|| vec![json!(0); options.len()]);
            let counts: Vec<u64> = (0..options.len()).map(|index| {
                counts.get(index).and_then(Value::as_u64).unwrap_or(0)
            }).collect();
            Ok(json!({ "id": row.id, "question": row.question, "options": options, "counts": counts }))
        })
        .collect();
    Ok(Json(json!({ "polls": polls? })))
}

pub async fn create_poll(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
    Json(request): Json<CreatePollRequest>,
) -> Result<Json<Value>, RouteError> {
    let room_id =
        Uuid::parse_str(&id).map_err(|_| fail(StatusCode::BAD_REQUEST, "Invalid room id"))?;
    let access = room_access(&state, &headers, &user, room_id).await?;
    if !is_host_role(Some(&access.role)) {
        return Err(fail(StatusCode::FORBIDDEN, "Host role required"));
    }
    let question = request.question.trim().to_owned();
    let options: Vec<String> = request
        .options
        .into_iter()
        .map(|value| value.trim().to_string())
        .collect();
    if question.is_empty()
        || question.len() > 500
        || !(2..=10).contains(&options.len())
        || options
            .iter()
            .any(|option| option.is_empty() || option.len() > 200)
    {
        return Err(fail(
            StatusCode::BAD_REQUEST,
            "Question and 2 to 10 non-empty options are required",
        ));
    }
    let options_json = serde_json::to_string(&options)
        .map_err(|_| fail(StatusCode::BAD_REQUEST, "Invalid options"))?;
    let results_json = json!({ "counts": vec![0u64; options.len()] }).to_string();
    let poll_id = Uuid::new_v4();
    let user_id = verified_user_id(&user)?;
    let pool = state.conn.clone();
    tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|e| e.to_string())?;
        let meeting_id = legacy_meeting_row(&mut conn, room_id)?;
        diesel::sql_query(
            "INSERT INTO meeting_polls (id, meeting_id, created_by, question, poll_type, \
             options_json, is_anonymous, allow_multiple, is_active, results_json) \
             VALUES ($1, $2, $3, $4, 'single', $5, FALSE, FALSE, TRUE, $6)",
        )
        .bind::<SqlUuid, _>(poll_id)
        .bind::<SqlUuid, _>(meeting_id)
        .bind::<SqlUuid, _>(user_id)
        .bind::<Text, _>(question)
        .bind::<Text, _>(options_json)
        .bind::<Text, _>(results_json)
        .execute(&mut conn)
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| crate::recording_routes::server_error(&e.to_string()))?
    .map_err(|e| crate::recording_routes::server_error(&e))?;
    Ok(Json(json!({ "ok": true, "id": poll_id })))
}

pub async fn vote_poll(
    State(state): State<Arc<AppState>>,
    Path((id, poll_id)): Path<(String, String)>,
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
    Json(request): Json<VotePollRequest>,
) -> Result<Json<Value>, RouteError> {
    let room_id =
        Uuid::parse_str(&id).map_err(|_| fail(StatusCode::BAD_REQUEST, "Invalid room id"))?;
    let poll_id =
        Uuid::parse_str(&poll_id).map_err(|_| fail(StatusCode::BAD_REQUEST, "Invalid poll id"))?;
    room_access(&state, &headers, &user, room_id).await?;
    let pool = state.conn.clone();
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|e| e.to_string())?;
        conn.transaction::<Value, diesel::result::Error, _>(|conn| {
            let row = diesel::sql_query(
                "SELECT p.id, p.question, p.options_json, p.results_json FROM meeting_polls p \
                 JOIN meetings m ON m.id = p.meeting_id JOIN meeting_rooms r ON r.id = m.room_id \
                 WHERE p.id = $1 AND r.id = $2 AND p.is_active = TRUE FOR UPDATE OF p",
            )
            .bind::<SqlUuid, _>(poll_id)
            .bind::<SqlUuid, _>(room_id)
            .get_result::<PollRow>(conn)
            .optional()?;
            let Some(row) = row else {
                return Ok(json!({ "missing": true }));
            };
            let options: Vec<String> = serde_json::from_str(&row.options_json)
                .map_err(|e| diesel::result::Error::SerializationError(Box::new(e)))?;
            if request.option >= options.len() {
                return Ok(json!({ "invalid_option": true }));
            }
            let mut results: Value =
                serde_json::from_str(&row.results_json).unwrap_or_else(|_| json!({}));
            let mut counts: Vec<u64> = results
                .get("counts")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .map(|item| item.as_u64().unwrap_or(0))
                        .collect()
                })
                .unwrap_or_else(|| vec![0; options.len()]);
            counts.resize(options.len(), 0);
            // The locked row serializes concurrent changes. Repeated votes by
            // one participant replace their choice without increasing turnout.
            let voter = user.user_id.to_string();
            if let Some(previous) = results
                .get("votes")
                .and_then(|v| v.get(voter.as_str()))
                .and_then(Value::as_u64)
            {
                if let Some(count) = counts.get_mut(previous as usize) {
                    *count = count.saturating_sub(1);
                }
            }
            results["votes"][voter.as_str()] = json!(request.option);
            counts[request.option] = counts[request.option].saturating_add(1);
            results["counts"] = json!(counts);
            diesel::sql_query("UPDATE meeting_polls SET results_json = $2 WHERE id = $1")
                .bind::<SqlUuid, _>(poll_id)
                .bind::<Text, _>(results.to_string())
                .execute(conn)?;
            Ok(json!({ "counts": counts }))
        })
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| crate::recording_routes::server_error(&e.to_string()))?
    .map_err(|e| crate::recording_routes::server_error(&e))?;
    if result.get("missing").and_then(Value::as_bool) == Some(true) {
        return Err(fail(StatusCode::NOT_FOUND, "Poll not found"));
    }
    if result.get("invalid_option").and_then(Value::as_bool) == Some(true) {
        return Err(fail(StatusCode::BAD_REQUEST, "Option index out of range"));
    }
    Ok(Json(json!({ "ok": true, "counts": result["counts"] })))
}
