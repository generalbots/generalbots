//! Persisted in-meeting chat history for a room (#4754).
//!
//! Reads `meeting_chat_messages` for a room the verified caller is a member
//! of. Seeded/scheduled rooms carry synthetic messages; live rooms persist
//! nothing extra here. The handler never trusts a client sender or room scope.

use axum::{
    extract::{Extension, Path, State},
    http::HeaderMap,
    Json,
};
use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;
use diesel::prelude::*;
use diesel::sql_types::{Bool, Text, Timestamptz, Uuid as DieselUuid};
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use crate::recording_file_routes::resolve_room_id;
use crate::recording_routes::{require_room_member, server_error, RouteError};

#[derive(diesel::QueryableByName)]
struct ChatRow {
    #[diesel(sql_type = DieselUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    sender_name: String,
    #[diesel(sql_type = Text)]
    content: String,
    #[diesel(sql_type = Bool)]
    is_system_message: bool,
    #[diesel(sql_type = Timestamptz)]
    created_at: chrono::DateTime<chrono::Utc>,
}

async fn persisted_room_id(
    state: &Arc<AppState>,
    headers: &HeaderMap,
    user: &AuthenticatedUser,
    room_key: &str,
) -> Option<Uuid> {
    let org = botsecurity::tenant::org_from_claims(headers)
        .or(user.organization_id)
        .filter(|id| !id.is_nil())?;
    let branch = botsecurity::tenant::branch_from_claims(headers);
    let key = room_key.trim().to_string();
    let pool = state.conn.clone();
    tokio::task::spawn_blocking(move || {
        use diesel::sql_types::{Nullable, Text, Uuid as DieselUuid};
        #[derive(diesel::QueryableByName)]
        struct IdRow {
            #[diesel(sql_type = DieselUuid)]
            id: Uuid,
        }
        let mut conn = pool.get().ok()?;
        diesel::sql_query(
            "SELECT id FROM meeting_rooms WHERE (id::text = $1 OR room_code = $1) \
             AND org_id = $2 AND ($3::uuid IS NULL OR branch_id = $3) LIMIT 1",
        )
        .bind::<Text, _>(&key)
        .bind::<DieselUuid, _>(org)
        .bind::<Nullable<DieselUuid>, _>(branch)
        .get_result::<IdRow>(&mut conn)
        .ok()
        .map(|row| row.id)
    })
    .await
    .ok()
    .flatten()
}

/// `GET /api/meet/rooms/:id/messages`
pub async fn list_messages(
    State(state): State<Arc<AppState>>,
    Path(room_key): Path<String>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Result<Json<Value>, RouteError> {
    let room_id = if let Ok(id) = Uuid::parse_str(room_key.trim()) {
        id
    } else {
        persisted_room_id(&state, &headers, &user, &room_key)
            .await
            .unwrap_or(resolve_room_id(&room_key)?)
    };
    require_room_member(&state, &headers, &user, room_id).await?;
    let pool = state.conn.clone();
    let rows = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| format!("Failed to acquire a connection: {error}"))?;
        diesel::sql_query(
            "SELECT id, sender_name, content, is_system_message, created_at \
             FROM meeting_chat_messages WHERE room_id = $1 \
             ORDER BY created_at ASC, id ASC",
        )
        .bind::<DieselUuid, _>(room_id)
        .load::<ChatRow>(&mut conn)
        .map_err(|error| format!("Failed to load room chat messages: {error}"))
    })
    .await
    .map_err(|error| server_error(&error.to_string()))?
    .map_err(|error| server_error(&error))?;
    let messages: Vec<Value> = rows
        .into_iter()
        .map(|row| {
            json!({
                "id": row.id,
                "sender_name": row.sender_name,
                "content": row.content,
                "is_system_message": row.is_system_message,
                "created_at": row.created_at
            })
        })
        .collect();
    Ok(Json(json!({
        "room_id": room_id,
        "messages": messages,
        "empty": messages.is_empty()
    })))
}
