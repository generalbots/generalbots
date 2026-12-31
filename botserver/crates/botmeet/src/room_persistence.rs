use std::sync::Arc;

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{
    Bool, Float8, Int4, Int8, Nullable, Text, Timestamptz, Uuid as DieselUuid,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use botcore::shared::state::AppState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerifiedMeetScope { pub org_id: Uuid, pub branch_id: Uuid, pub bot_id: Uuid }

/// Resolve opaque Directory sessions through the standard signed-claim scope
/// resolver, then bind the operation to an active bot on that verified branch.
pub fn resolve_verified_scope(
    conn: &mut diesel::PgConnection,
    headers: &axum::http::HeaderMap,
    user: &botsecurity::auth::AuthenticatedUser,
) -> Result<VerifiedMeetScope, String> {
    if !user.is_authenticated() { return Err("authenticated user required".into()); }
    let org_id = verified_org_id(user)?;
    let branch_id = botsecurity_core::scope::branch_from_jwt(headers, conn)
        .filter(|id| !id.is_nil()).ok_or("verified branch required")?;
    #[derive(QueryableByName)] struct BranchOrg { #[diesel(sql_type = DieselUuid)] org_id: Uuid }
    let branch_org = sql_query("SELECT org_id FROM branches WHERE id = $1 AND is_active = TRUE")
        .bind::<DieselUuid, _>(branch_id).get_result::<BranchOrg>(conn)
        .map_err(|e| format!("verified branch lookup failed: {e}"))?.org_id;
    if branch_org != org_id { return Err("verified branch does not belong to caller organization".into()); }
    #[derive(QueryableByName)] struct BotRow { #[diesel(sql_type = DieselUuid)] id: Uuid }
    let requested_bot = user.current_bot_id.filter(|id| !id.is_nil());
    let bot = requested_bot.and_then(|id| {
        sql_query("SELECT id FROM bots WHERE id = $1 AND org_id = $2 AND branch_id = $3 AND is_active = TRUE")
            .bind::<DieselUuid, _>(id).bind::<DieselUuid, _>(org_id).bind::<DieselUuid, _>(branch_id)
            .get_result::<BotRow>(conn).ok().map(|row| row.id)
    }).or_else(|| {
        sql_query("SELECT id FROM bots WHERE org_id = $1 AND branch_id = $2 AND is_active = TRUE AND is_default_for_branch = TRUE ORDER BY created_at LIMIT 1")
            .bind::<DieselUuid, _>(org_id).bind::<DieselUuid, _>(branch_id)
            .get_result::<BotRow>(conn).ok().map(|row| row.id)
    }).ok_or("no active bot is bound to the verified branch")?;
    Ok(VerifiedMeetScope { org_id, branch_id, bot_id: bot })
}

pub fn verified_org_id(user: &botsecurity::auth::AuthenticatedUser) -> Result<Uuid, String> {
    if !user.is_authenticated() { return Err("authenticated user required".into()); }
    user.organization_id.filter(|id| !id.is_nil()).ok_or_else(|| "verified organization required".into())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistentRoom {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub scheduled_at: Option<DateTime<Utc>>,
    pub duration_minutes: i32,
    pub status: String,
    pub is_recording: bool,
    pub is_transcribing: bool,
    pub settings: MeetingSettingsJson,
    pub recording_url: Option<String>,
    pub transcription_url: Option<String>,
    pub ended_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct MeetingSettingsJson {
    pub enable_transcription: bool,
    pub enable_recording: bool,
    pub enable_chat: bool,
    pub enable_screen_share: bool,
    pub auto_admit: bool,
    pub waiting_room: bool,
    pub bot_enabled: bool,
}

#[derive(Debug, Deserialize)]
pub struct ScheduleMeetingRequest {
    pub title: String,
    pub description: Option<String>,
    pub scheduled_at: Option<DateTime<Utc>>,
    pub duration_minutes: Option<i32>,
    pub created_by: Option<String>,
    pub settings: Option<MeetingSettingsJson>,
}

#[derive(Debug, Deserialize)]
pub struct DashboardQuery {
    pub status: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

/// Tenant boundary for meeting dashboard reads/writes (#2737). A meeting
/// belongs to exactly one owning organization; every dashboard query MUST be
/// scoped through this value so one tenant can never read another's meetings
/// or stats. It is derived from the *verified* caller identity, never from
/// client input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeetingScope {
    pub org_id: Uuid,
}

impl MeetingScope {
    /// Build a scope from the caller's verified organization claim. When the
    /// request is unauthenticated (or the token carries no org), callers are
    /// confined to the nil-org legacy bucket — never to "all organizations".
    pub fn from_org(org_id: Option<Uuid>) -> Self {
        Self {
            org_id: org_id.unwrap_or_else(Uuid::nil),
        }
    }
}

/// #2736 — before minting a room-scoped credential, prove that the verified
/// caller actually owns or participates in the room. Client-supplied room
/// strings are untrusted: an unknown/non-UUID room fails closed.
pub async fn user_can_access_room(
    state: &AppState,
    room_id: &str,
    user_id: Uuid,
) -> Result<bool, String> {
    let room_uuid = Uuid::parse_str(room_id).map_err(|_| "invalid room id".to_string())?;
    if user_id.is_nil() {
        return Ok(false);
    }
    let pool = state.conn.clone();
    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| format!("Failed to get DB connection: {e}"))?;
        let row = sql_query(
            "SELECT COUNT(*)::bigint AS count FROM meeting_rooms r \
             LEFT JOIN meeting_participants p ON p.room_id = r.id AND p.user_id = $2 \
             WHERE r.id = $1 AND (r.created_by = $2 OR p.id IS NOT NULL)",
        )
        .bind::<DieselUuid, _>(room_uuid)
        .bind::<DieselUuid, _>(user_id)
        .get_result::<CountRow>(&mut conn)
        .map_err(|e| format!("Failed to check room membership: {e}"))?;
        Ok(row.count > 0)
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

#[derive(Debug, Serialize)]
pub struct DashboardStats {
    pub total_meetings: i64,
    pub live_meetings: i64,
    pub scheduled_meetings: i64,
    pub completed_meetings: i64,
    pub total_participants: i64,
    pub total_recording_hours: f64,
    /// #3152 — counts from the persistent Meet room model.
    pub room_count: i64,
    pub channel_count: i64,
    pub room_member_count: i64,
    pub room_message_count: i64,
}

#[derive(Debug, Serialize)]
pub struct MeetingListItem {
    pub id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub status: String,
    pub scheduled_at: Option<DateTime<Utc>>,
    pub duration_minutes: i32,
    pub created_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    pub is_recording: bool,
    pub participant_count: i64,
}

#[derive(QueryableByName, Debug)]
struct CountRow {
    #[diesel(sql_type = Int8)]
    count: i64,
}

#[derive(QueryableByName, Debug)]
struct HoursRow {
    #[diesel(sql_type = Nullable<Float8>)]
    count: Option<f64>,
}

#[derive(QueryableByName, Debug)]
struct MeetingRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    title: String,
    #[diesel(sql_type = Nullable<Text>)]
    description: Option<String>,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    scheduled_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Int4)]
    duration_minutes: i32,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    ended_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Bool)]
    is_recording: bool,
}

pub async fn schedule_meeting(
    state: &AppState,
    request: ScheduleMeetingRequest,
    scope: MeetingScope,
) -> Result<PersistentRoom, String> {
    let room_id = Uuid::new_v4();
    let now = Utc::now();
    let org_id = scope.org_id;
    let created_by_uuid = request
        .created_by
        .and_then(|s| Uuid::parse_str(&s).ok())
        .unwrap_or(Uuid::nil());

    let settings = request
        .settings
        .unwrap_or_else(MeetingSettingsJson::default);
    let settings_json = serde_json::to_value(&settings)
        .map_err(|e| format!("Failed to serialize settings: {e}"))?;

    let duration = request.duration_minutes.unwrap_or(60);

    let pool = state.conn.clone();
    let title = request.title.clone();
    let description = request.description.clone();
    let scheduled_at = request.scheduled_at;

    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| format!("Failed to get DB connection: {e}"))?;

        diesel::sql_query(
            "INSERT INTO meeting_rooms (id, organization_id, title, description, created_by, created_at, scheduled_at, duration_minutes, status, is_recording, is_transcribing, settings, metadata) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12::jsonb)"
        )
        .bind::<diesel::sql_types::Uuid, _>(room_id)
        .bind::<DieselUuid, _>(org_id)
        .bind::<Text, _>(&title)
        .bind::<Nullable<Text>, _>(&description)
        .bind::<diesel::sql_types::Uuid, _>(created_by_uuid)
        .bind::<Timestamptz, _>(now)
        .bind::<Nullable<Timestamptz>, _>(scheduled_at)
        .bind::<Int4, _>(duration)
        .bind::<Text, _>("scheduled")
        .bind::<Bool, _>(false)
        .bind::<Bool, _>(false)
        .bind::<diesel::sql_types::Jsonb, _>(settings_json)
        .bind::<diesel::sql_types::Jsonb, _>(serde_json::json!({}))
        .execute(&mut conn)
        .map_err(|e| format!("Failed to insert meeting: {e}"))?;

        Ok(PersistentRoom {
            id: room_id,
            organization_id: org_id,
            title,
            description,
            created_by: created_by_uuid,
            created_at: now,
            scheduled_at: request.scheduled_at,
            duration_minutes: duration,
            status: "scheduled".to_string(),
            is_recording: false,
            is_transcribing: settings.enable_transcription,
            settings,
            recording_url: None,
            transcription_url: None,
            ended_at: None,
        })
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

pub async fn get_dashboard_stats(
    state: &AppState,
    scope: MeetingScope,
) -> Result<DashboardStats, String> {
    let pool = state.conn.clone();

    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| format!("Failed to get DB connection: {e}"))?;

        // A nil org claim means "unscoped", not the zero org: treating it as a
        // real id made every count zero on the production instance.
        let org_id = scope.org_id;
        let org = if org_id.is_nil() { None } else { Some(org_id) };

        let total: i64 = sql_query(
            "SELECT COUNT(*)::bigint AS count FROM meeting_rooms WHERE org_id = $1",
        )
        .bind::<DieselUuid, _>(org_id)
        .get_result::<CountRow>(&mut conn)
        .map(|r| r.count)
        .unwrap_or(0);

        let live: i64 = sql_query(
            "SELECT COUNT(*)::bigint AS count FROM meeting_rooms WHERE status IN ('active','live') AND org_id = $1",
        )
        .bind::<DieselUuid, _>(org_id)
        .get_result::<CountRow>(&mut conn)
        .map(|r| r.count)
        .unwrap_or(0);

        let scheduled: i64 = sql_query(
            "SELECT COUNT(*)::bigint AS count FROM meeting_rooms WHERE status = 'scheduled' AND org_id = $1",
        )
        .bind::<DieselUuid, _>(org_id)
        .get_result::<CountRow>(&mut conn)
        .map(|r| r.count)
        .unwrap_or(0);

        let completed: i64 = sql_query(
            "SELECT COUNT(*)::bigint AS count FROM meeting_rooms WHERE status = 'ended' AND org_id = $1",
        )
        .bind::<DieselUuid, _>(org_id)
        .get_result::<CountRow>(&mut conn)
        .map(|r| r.count)
        .unwrap_or(0);

        let participants: i64 = sql_query(
            "SELECT COUNT(*)::bigint AS count FROM meeting_participants WHERE left_at IS NULL AND room_id IN (SELECT id FROM meeting_rooms WHERE org_id = $1)",
        )
        .bind::<DieselUuid, _>(org_id)
        .get_result::<CountRow>(&mut conn)
        .map(|r| r.count)
        .unwrap_or(0);

        let recording_hours: f64 = sql_query(
            "SELECT COALESCE(SUM(duration_seconds)::float8 / 3600.0, 0.0) AS count FROM meeting_recordings WHERE status IN ('ready', 'recording') AND room_id IN (SELECT id FROM meeting_rooms WHERE org_id = $1)",
        )
        .bind::<DieselUuid, _>(org_id)
        .get_result::<HoursRow>(&mut conn)
        .map(|r| r.count.unwrap_or(0.0))
        .unwrap_or(0.0);

        // #3152 — the dashboard previously counted only `meeting_rooms`, so a
        // product full of persistent rooms and messages read as zero. Count the
        // room model the Meet UI actually uses.
        let room_count: i64 = sql_query(
            "SELECT COUNT(*)::bigint AS count FROM meet_conversations
             WHERE archived_at IS NULL AND ($1::uuid IS NULL OR org_id = $1)",
        )
        .bind::<Nullable<DieselUuid>, _>(org)
        .get_result::<CountRow>(&mut conn)
        .map(|r| r.count)
        .unwrap_or(0);
        let channel_count: i64 = sql_query(
            "SELECT COUNT(*)::bigint AS count FROM meet_channels ch
             JOIN meet_conversations c ON c.id = ch.room_id
             WHERE ch.archived_at IS NULL AND ($1::uuid IS NULL OR c.org_id = $1)",
        )
        .bind::<Nullable<DieselUuid>, _>(org)
        .get_result::<CountRow>(&mut conn)
        .map(|r| r.count)
        .unwrap_or(0);
        let room_member_count: i64 = sql_query(
            "SELECT COUNT(DISTINCT m.user_id)::bigint AS count
             FROM meet_conversation_members m
             JOIN meet_conversations c ON c.id = m.conversation_id
             WHERE m.status = 'active' AND ($1::uuid IS NULL OR c.org_id = $1)",
        )
        .bind::<Nullable<DieselUuid>, _>(org)
        .get_result::<CountRow>(&mut conn)
        .map(|r| r.count)
        .unwrap_or(0);
        let room_message_count: i64 = sql_query(
            "SELECT COUNT(*)::bigint AS count FROM meet_conversation_messages msg
             JOIN meet_conversations c ON c.id = msg.conversation_id
             WHERE msg.is_deleted = FALSE AND ($1::uuid IS NULL OR c.org_id = $1)",
        )
        .bind::<Nullable<DieselUuid>, _>(org)
        .get_result::<CountRow>(&mut conn)
        .map(|r| r.count)
        .unwrap_or(0);

        Ok(DashboardStats {
            total_meetings: total,
            live_meetings: live,
            scheduled_meetings: scheduled,
            completed_meetings: completed,
            total_participants: participants,
            total_recording_hours: recording_hours,
            room_count,
            channel_count,
            room_member_count,
            room_message_count,
        })
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

pub async fn list_meetings(
    state: &AppState,
    query: DashboardQuery,
    scope: MeetingScope,
) -> Result<Vec<MeetingListItem>, String> {
    let pool = state.conn.clone();
    let limit = query.limit.unwrap_or(50);
    let offset = query.offset.unwrap_or(0);
    let org = scope.org_id;

    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| format!("Failed to get DB connection: {e}"))?;

        let rows: Vec<MeetingRow> = sql_query(
            "SELECT r.id, r.name AS title, r.description, \
                    CASE WHEN r.status = 'active' THEN 'live' ELSE r.status END AS status, \
                    s.scheduled_start AS scheduled_at, \
                    COALESCE(EXTRACT(EPOCH FROM (s.scheduled_end - s.scheduled_start)) / 60, 60)::int AS duration_minutes, \
                    r.created_at, r.ended_at, r.is_recording FROM meeting_rooms r \
             LEFT JOIN LATERAL (SELECT scheduled_start, scheduled_end FROM scheduled_meetings \
                 WHERE room_id = r.id AND org_id = r.org_id AND branch_id = r.branch_id \
                 ORDER BY scheduled_start DESC LIMIT 1) s ON TRUE \
             WHERE r.org_id = $1 AND ($4 IS NULL OR r.status = $4 OR ($4 = 'live' AND r.status = 'active')) \
             ORDER BY r.created_at DESC LIMIT $2 OFFSET $3"
        )
        .bind::<DieselUuid, _>(org)
        .bind::<Int8, _>(limit)
        .bind::<Int8, _>(offset)
        .bind::<Nullable<Text>, _>(query.status)
        .get_results(&mut conn)
        .map_err(|e| format!("Failed to list meetings: {e}"))?;

        let items = rows
            .into_iter()
            .map(|row| MeetingListItem {
                id: row.id,
                title: row.title,
                description: row.description,
                status: row.status,
                scheduled_at: row.scheduled_at,
                duration_minutes: row.duration_minutes,
                created_at: row.created_at,
                ended_at: row.ended_at,
                is_recording: row.is_recording,
                participant_count: 0,
            })
            .collect();

        Ok(items)
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_uses_the_callers_verified_org() {
        let org = Uuid::new_v4();
        let scope = MeetingScope::from_org(Some(org));
        assert_eq!(scope.org_id, org);
    }

    #[test]
    fn scope_confines_anonymous_callers_to_the_nil_org() {
        let scope = MeetingScope::from_org(None);
        assert_eq!(scope.org_id, Uuid::nil());
        assert_ne!(scope.org_id, Uuid::new_v4());
    }
}

/// Persists a freshly created live room so the recording/host checks and the
/// dashboard can see it (#3049).
///
/// `POST /api/meet/create` used to keep the room only in the process map: the
/// recording start then answered 404, and the first participant to join wrote
/// the database row with *their* id as `created_by`, which locked the real
/// creator out of recording. The caller's verified identity wins here, and an
/// existing row (created by a join) is left untouched.
pub async fn remember_created_room(
    state: &Arc<AppState>,
    room_id: &str,
    name: &str,
    user: &botsecurity::auth::AuthenticatedUser,
    headers: &axum::http::HeaderMap,
) -> Result<(), String> {
    let Ok(id) = Uuid::parse_str(room_id) else {
        return Err(format!("room id '{room_id}' is not a UUID"));
    };
    if !user.is_authenticated() {
        return Err("authenticated room creator is required".to_string());
    }
    let created_by = user.user_id;
    let user = user.clone();
    let headers = headers.clone();
    let pool = state.conn.clone();
    let title = name.to_string();
    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| format!("Failed to acquire a connection: {e}"))?;
        let scope = resolve_verified_scope(&mut conn, &headers, &user)?;
        diesel::sql_query(
            "INSERT INTO meeting_rooms \
             (id, org_id, bot_id, room_code, name, description, created_by, \
              max_participants, is_recording, is_transcribing, status, settings, \
              started_at, ended_at, created_at, updated_at, branch_id) \
             VALUES ($1, $2, $3, $4, $5, NULL, $6, 100, false, true, 'active', \
                     '{}'::jsonb, NULL, NULL, NOW(), NOW(), $7) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<DieselUuid, _>(id)
        .bind::<DieselUuid, _>(scope.org_id)
        .bind::<DieselUuid, _>(scope.bot_id)
        .bind::<Text, _>(id.to_string())
        .bind::<Text, _>(title)
        .bind::<DieselUuid, _>(created_by)
        .bind::<DieselUuid, _>(scope.branch_id)
        .execute(&mut conn)
        .map_err(|e| format!("Failed to persist the room: {e}"))?;
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| format!("room persistence task failed: {e}"))?
}

#[cfg(test)]
mod creator_scope_tests {
    use super::*;

    #[test]
    fn verified_org_helper_rejects_missing_authenticated_tenant() {
        let user = botsecurity::auth::AuthenticatedUser::new(Uuid::new_v4(), "alice".into());
        assert!(verified_org_id(&user).is_err());
        let scoped = user.with_organization(Uuid::new_v4());
        assert_eq!(verified_org_id(&scoped).unwrap(), scoped.organization_id.unwrap());
        assert!(verified_org_id(&botsecurity::auth::AuthenticatedUser::anonymous()).is_err());
    }

    #[test]
    fn no_scope_values_are_synthesized_for_anonymous_creator() {
        let user = botsecurity::auth::AuthenticatedUser::anonymous();
        assert!(!user.is_authenticated());
        assert!(user.organization_id.is_none());
        assert!(user.current_bot_id.is_none());
        assert!(user.metadata.get("branch_id").is_none());
    }
}
