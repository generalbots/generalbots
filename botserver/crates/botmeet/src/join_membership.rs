//! #3046 — persist the room membership that Meet signaling needs.
//!
//! The HTMX join route used to return a static fragment and never inserted a
//! `meeting_participants` row, so the client's real WebSocket upgrade was
//! refused by the membership guard before any remote video tile could appear.
//! The fragment now joins the process-wide room service and this module records
//! the same fact in PostgreSQL.
//!
//! The database write is best effort: a failed insert is logged and never
//! blocks the room fragment, but it also never silently widens access — a
//! caller that is not an authenticated user never gets a membership row.

use chrono::Utc;
use diesel::prelude::*;
use diesel::sql_types::{Bool, Int4, Jsonb, Text, Timestamptz, Uuid as DieselUuid};
use uuid::Uuid;

use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;

#[derive(Debug, QueryableByName)]
struct RoomCountRow {
    #[diesel(sql_type = diesel::sql_types::Int8)]
    count: i64,
}

/// Records the caller as an active participant in `room_id`.
///
/// The room row is created on demand because the in-memory room service hands
/// out ids before anything is persisted; `ON CONFLICT` keeps two simultaneous
/// joins from racing. A previous active membership for the same user is closed
/// first so the list and the signaling guard never see stale duplicates.
pub async fn record_join_membership(
    state: &std::sync::Arc<AppState>,
    room_id: &str,
    user: &AuthenticatedUser,
    participant_name: &str,
) -> Result<(), String> {
    if user.user_id.is_nil() {
        return Ok(());
    }

    let room = Uuid::parse_str(room_id).map_err(|_| "invalid room id".to_string())?;
    let pool = state.conn.clone();
    let user_id = user.user_id;
    let org_id = user.organization_id.unwrap_or_else(Uuid::nil);
    let bot_id = user.current_bot_id.unwrap_or_else(Uuid::nil);
    let name = participant_name.trim();
    let participant_name = name.chars().take(255).collect::<String>();
    let email = user.email.clone();
    let now = Utc::now();

    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| format!("Failed to acquire DB connection: {e}"))?;

        let existing =
            diesel::sql_query("SELECT COUNT(*)::bigint AS count FROM meeting_rooms WHERE id = $1")
                .bind::<DieselUuid, _>(room)
                .get_result::<RoomCountRow>(&mut conn)
                .optional()
                .map_err(|e| format!("Failed to read meeting room: {e}"))?;

        if existing.map(|row| row.count).unwrap_or(0) == 0 {
            diesel::sql_query(
                "INSERT INTO meeting_rooms \
                 (id, org_id, bot_id, room_code, name, description, created_by, \
                  max_participants, is_recording, is_transcribing, status, settings, \
                  started_at, ended_at, created_at, updated_at, branch_id) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12::jsonb, \
                         $13, $14, $15, $16, $17) \
                 ON CONFLICT (id) DO NOTHING",
            )
            .bind::<DieselUuid, _>(room)
            .bind::<DieselUuid, _>(org_id)
            .bind::<DieselUuid, _>(bot_id)
            .bind::<Text, _>(room.to_string())
            .bind::<Text, _>(empty_or(&participant_name, "Meeting Room"))
            .bind::<diesel::sql_types::Nullable<Text>, _>(Option::<String>::None)
            .bind::<DieselUuid, _>(user_id)
            .bind::<Int4, _>(100)
            .bind::<Bool, _>(false)
            .bind::<Bool, _>(false)
            .bind::<Text, _>("active")
            .bind::<Jsonb, _>(serde_json::json!({}))
            .bind::<diesel::sql_types::Nullable<Timestamptz>, _>(
                Option::<chrono::DateTime<Utc>>::None,
            )
            .bind::<diesel::sql_types::Nullable<Timestamptz>, _>(
                Option::<chrono::DateTime<Utc>>::None,
            )
            .bind::<Timestamptz, _>(now)
            .bind::<Timestamptz, _>(now)
            .bind::<DieselUuid, _>(Uuid::nil())
            .execute(&mut conn)
            .map_err(|e| format!("Failed to create meeting room row: {e}"))?;
        }

        diesel::sql_query(
            "UPDATE meeting_participants \
             SET left_at = $2, is_active = false \
             WHERE room_id = $1 AND user_id = $3 AND left_at IS NULL",
        )
        .bind::<DieselUuid, _>(room)
        .bind::<Timestamptz, _>(now)
        .bind::<DieselUuid, _>(user_id)
        .execute(&mut conn)
        .map_err(|e| format!("Failed to close previous membership: {e}"))?;

        diesel::sql_query(
            "INSERT INTO meeting_participants \
             (room_id, user_id, participant_name, email, role, is_bot, is_active, \
              has_video, has_audio, joined_at, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind::<DieselUuid, _>(room)
        .bind::<DieselUuid, _>(user_id)
        .bind::<Text, _>(participant_name)
        .bind::<diesel::sql_types::Nullable<Text>, _>(email)
        .bind::<Text, _>("participant")
        .bind::<Bool, _>(false)
        .bind::<Bool, _>(true)
        .bind::<Bool, _>(false)
        .bind::<Bool, _>(true)
        .bind::<Timestamptz, _>(now)
        .bind::<Timestamptz, _>(now)
        .execute(&mut conn)
        .map_err(|e| format!("Failed to insert meeting participant: {e}"))?;

        Ok(())
    })
    .await
    .map_err(|e| format!("Meet membership task failed: {e}"))?
}

fn empty_or(value: &str, fallback: &str) -> String {
    if value.trim().is_empty() {
        fallback.to_string()
    } else {
        value.to_string()
    }
}
