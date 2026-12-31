//! Persist authenticated participants only for an existing room in the
//! caller's verified organization and branch.

use chrono::Utc;
use diesel::prelude::*;
use diesel::sql_types::{Bool, Text, Timestamptz, Uuid as DieselUuid};
use uuid::Uuid;

use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;

fn role_for_new_membership(room_creator: Uuid, user_id: Uuid) -> &'static str {
    if room_creator == user_id { "host" } else { "participant" }
}

/// Records the caller as an active participant in an existing scoped room.
pub async fn record_join_membership(
    state: &std::sync::Arc<AppState>,
    room_id: &str,
    user: &AuthenticatedUser,
    participant_name: &str,
    headers: &axum::http::HeaderMap,
) -> Result<(), String> {
    if !user.is_authenticated() {
        return Err("authenticated user required".into());
    }
    let room = Uuid::parse_str(room_id).map_err(|_| "invalid room id".to_string())?;
    let user = user.clone();
    let headers = headers.clone();
    let pool = state.conn.clone();
    let participant_name = participant_name
        .trim()
        .chars()
        .take(255)
        .collect::<String>();
    let email = user.email.clone();
    let now = Utc::now();

    tokio::task::spawn_blocking(move || {
        #[derive(QueryableByName)]
        struct RoomScopeRow {
            #[diesel(sql_type = DieselUuid)] org_id: Uuid,
            #[diesel(sql_type = diesel::sql_types::Nullable<DieselUuid>)] branch_id: Option<Uuid>,
            #[diesel(sql_type = DieselUuid)] created_by: Uuid,
        }
        let mut conn = pool.get().map_err(|e| format!("Failed to acquire DB connection: {e}"))?;
        let scope = crate::room_persistence::resolve_verified_scope(&mut conn, &headers, &user)?;
        let room_scope = diesel::sql_query("SELECT org_id, branch_id, created_by FROM meeting_rooms WHERE id = $1")
            .bind::<DieselUuid, _>(room).get_result::<RoomScopeRow>(&mut conn)
            .optional().map_err(|e| format!("Failed to read meeting room: {e}"))?
            .ok_or_else(|| "meeting room does not exist".to_string())?;
        if room_scope.org_id != scope.org_id || room_scope.branch_id != Some(scope.branch_id) {
            return Err("meeting room is outside the caller's verified tenant or branch".into());
        }

        let role = role_for_new_membership(room_scope.created_by, user.user_id);
        let updated = diesel::sql_query("UPDATE meeting_participants SET participant_name = $3, email = $4, is_active = TRUE, has_video = FALSE, has_audio = TRUE, joined_at = $5, left_at = NULL WHERE room_id = $1 AND user_id = $2 AND left_at IS NULL")
            .bind::<DieselUuid, _>(room).bind::<DieselUuid, _>(user.user_id).bind::<Text, _>(&participant_name)
            .bind::<diesel::sql_types::Nullable<Text>, _>(email.clone()).bind::<Timestamptz, _>(now)
            .execute(&mut conn).map_err(|e| format!("Failed to refresh active membership: {e}"))?;
        if updated == 0 {
            diesel::sql_query("INSERT INTO meeting_participants (room_id, user_id, participant_name, email, role, is_bot, is_active, has_video, has_audio, joined_at, created_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)")
                .bind::<DieselUuid, _>(room).bind::<DieselUuid, _>(user.user_id).bind::<Text, _>(participant_name)
                .bind::<diesel::sql_types::Nullable<Text>, _>(email).bind::<Text, _>(role)
                .bind::<Bool, _>(false).bind::<Bool, _>(true).bind::<Bool, _>(false).bind::<Bool, _>(true)
                .bind::<Timestamptz, _>(now).bind::<Timestamptz, _>(now).execute(&mut conn)
                .map_err(|e| format!("Failed to insert meeting participant: {e}"))?;
        }
        Ok::<(), String>(())
    }).await.map_err(|e| format!("Meet membership task failed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::role_for_new_membership;
    use uuid::Uuid;

    #[test]
    fn creator_gets_host_and_other_member_does_not() {
        let creator = Uuid::new_v4();
        assert_eq!(role_for_new_membership(creator, creator), "host");
        assert_eq!(role_for_new_membership(creator, Uuid::new_v4()), "participant");
    }
}
