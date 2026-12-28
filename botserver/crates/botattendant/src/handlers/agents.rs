use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Double, Uuid as SqlUuid};
use diesel::{OptionalExtension, QueryableByName, RunQueryDsl};
use std::sync::Arc;
use uuid::Uuid;

use crate::handlers::{
    db_conn, ensure_sample_for_branch, org_and_bot, resolve_branch,
};
use crate::models::*;
use crate::schema::*;

const STATUSES: [&str; 5] = ["online", "busy", "break", "away", "offline"];

fn normalize_status(raw: &str) -> Option<&'static str> {
    let value = raw.trim().to_ascii_lowercase();
    STATUSES
        .iter()
        .copied()
        .find(|candidate| *candidate == value.as_str())
}

fn normalize_agent_id(raw: &str) -> Option<Uuid> {
    let value = raw.trim();
    if value.is_empty() {
        return None;
    }
    if let Ok(id) = Uuid::parse_str(value) {
        return Some(id);
    }
    Some(Uuid::new_v5(
        &Uuid::NAMESPACE_DNS,
        format!("zitadel:{value}").as_bytes(),
    ))
}

fn display_name(conn: &mut diesel::PgConnection, agent_id: Uuid) -> String {
    let found = botschema::users::table
        .filter(botschema::users::id.eq(agent_id))
        .select((botschema::users::username, botschema::users::email))
        .first::<(String, String)>(conn)
        .optional()
        .ok()
        .flatten();
    if let Some((username, email)) = found {
        let username = username.trim();
        if !username.is_empty() {
            return username.to_string();
        }
        let local = email.split('@').next().unwrap_or("").trim();
        if !local.is_empty() {
            return local.to_string();
        }
    }
    format!("Attendant {}", &agent_id.to_string()[..8])
}

fn to_agent(conn: &mut diesel::PgConnection, row: &AgentStatus) -> AttendantAgent {
    AttendantAgent {
        agent_id: row.agent_id,
        name: display_name(conn, row.agent_id),
        status: row.status.clone(),
        status_message: row.status_message.clone(),
        last_activity_at: row.last_activity_at.to_rfc3339(),
        available: row.status == "online" || row.status == "available",
        channel: None,
    }
}

fn read_agent_row(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    agent_id: Uuid,
) -> Result<Option<AgentStatus>, diesel::result::Error> {
    attendant_agent_status::table
        .filter(attendant_agent_status::branch_id.eq(Some(branch_id)))
        .filter(attendant_agent_status::agent_id.eq(agent_id))
        .first::<AgentStatus>(conn)
        .optional()
}

pub async fn update_agent_status(
    State(config): State<Arc<crate::AttendantConfig>>,
    Path(agent_id): Path<Uuid>,
    headers: HeaderMap,
    Json(req): Json<UpdateAgentStatusRequest>,
) -> Result<Json<AgentStatus>, (StatusCode, String)> {
    let Some(status_value) = normalize_status(&req.status) else {
        return Err((StatusCode::BAD_REQUEST, "Unknown agent status".to_string()));
    };
    let mut conn = db_conn!(config);
    let branch_id = resolve_branch(&config, &headers, &mut conn);
    let (org_id, bot_id) = org_and_bot(&mut conn, branch_id);
    let now = Utc::now();
    let stamps = crate::lifecycle::activity_stamps(status_value, now);
    let break_started = stamps.break_started_at;
    let available_since = stamps.available_since;

    let existing: Option<AgentStatus> = attendant_agent_status::table
        .filter(attendant_agent_status::agent_id.eq(agent_id))
        .filter(attendant_agent_status::org_id.eq(org_id))
        .first(&mut conn)
        .optional()
        .unwrap_or(None);

    if let Some(existing) = existing {
        diesel::update(attendant_agent_status::table.filter(attendant_agent_status::id.eq(existing.id)))
            .set((
                attendant_agent_status::org_id.eq(org_id),
                attendant_agent_status::bot_id.eq(bot_id),
                attendant_agent_status::branch_id.eq(Some(branch_id)),
                attendant_agent_status::status.eq(status_value),
                attendant_agent_status::status_message.eq(&req.status_message),
                attendant_agent_status::break_started_at.eq(break_started),
                attendant_agent_status::break_reason.eq(&req.break_reason),
                attendant_agent_status::available_since.eq(available_since),
                attendant_agent_status::last_activity_at.eq(now),
                attendant_agent_status::updated_at.eq(now),
            ))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    } else {
        let status = AgentStatus {
            id: Uuid::new_v4(),
            org_id,
            bot_id,
            agent_id,
            status: status_value.to_string(),
            status_message: req.status_message.clone(),
            current_sessions: 0,
            max_sessions: 5,
            last_activity_at: now,
            break_started_at: break_started,
            break_reason: req.break_reason.clone(),
            available_since,
            created_at: now,
            updated_at: now,
            branch_id: Some(branch_id),
        };
        diesel::insert_into(attendant_agent_status::table)
            .values(&status)
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Insert error: {e}")))?;
    }

    let agent_status = read_agent_row(&mut conn, branch_id, agent_id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "Agent status not found".to_string()))?;
    Ok(Json(agent_status))
}

pub async fn join_attendant(
    State(config): State<Arc<crate::AttendantConfig>>,
    headers: HeaderMap,
    Json(req): Json<JoinAttendantRequest>,
) -> Result<Json<AttendantAgent>, (StatusCode, String)> {
    let Some(agent_id) = normalize_agent_id(&req.agent_id) else {
        return Err((StatusCode::BAD_REQUEST, "An attendant id is required to join".to_string()));
    };
    let mut conn = db_conn!(config);
    let branch_id = resolve_branch(&config, &headers, &mut conn);
    let (org_id, bot_id) = org_and_bot(&mut conn, branch_id);
    if bot_id.is_nil() {
        return Err((StatusCode::CONFLICT, "No bot is configured for this workspace".to_string()));
    }
    let now = Utc::now();
    let stamps = crate::lifecycle::activity_stamps(crate::lifecycle::AGENT_ONLINE, now);
    let existing = attendant_agent_status::table
        .filter(attendant_agent_status::agent_id.eq(agent_id))
        .filter(attendant_agent_status::org_id.eq(org_id))
        .first::<AgentStatus>(&mut conn)
        .optional()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;

    if let Some(existing) = existing {
        diesel::update(attendant_agent_status::table.filter(attendant_agent_status::id.eq(existing.id)))
            .set((
                attendant_agent_status::org_id.eq(org_id),
                attendant_agent_status::bot_id.eq(bot_id),
                attendant_agent_status::branch_id.eq(Some(branch_id)),
                attendant_agent_status::status.eq(crate::lifecycle::AGENT_ONLINE),
                attendant_agent_status::status_message.eq(req.name.clone().unwrap_or_else(|| "available".to_string())),
                attendant_agent_status::available_since.eq(stamps.available_since),
                attendant_agent_status::break_started_at.eq(stamps.break_started_at),
                attendant_agent_status::last_activity_at.eq(now),
                attendant_agent_status::updated_at.eq(now),
            ))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    } else {
        let row = AgentStatus {
            id: Uuid::new_v4(),
            org_id,
            bot_id,
            agent_id,
            status: crate::lifecycle::AGENT_ONLINE.to_string(),
            status_message: Some(req.name.clone().unwrap_or_else(|| "available".to_string())),
            current_sessions: 0,
            max_sessions: 5,
            last_activity_at: now,
            break_started_at: stamps.break_started_at,
            break_reason: None,
            available_since: stamps.available_since,
            created_at: now,
            updated_at: now,
            branch_id: Some(branch_id),
        };
        diesel::insert_into(attendant_agent_status::table)
            .values(&row)
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Insert error: {e}")))?;
    }

    let row = read_agent_row(&mut conn, branch_id, agent_id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "Agent status not found".to_string()))?;
    let mut agent = to_agent(&mut conn, &row);
    if let Some(name) = req.name.as_deref().map(str::trim).filter(|name| !name.is_empty()) {
        if agent.name.starts_with("Attendant ") {
            agent.name = name.to_string();
        }
    }
    agent.channel = req.channel;
    Ok(Json(agent))
}

pub async fn list_agent_statuses(
    State(config): State<Arc<crate::AttendantConfig>>,
    headers: HeaderMap,
) -> Result<Json<Vec<AttendantAgent>>, (StatusCode, String)> {
    let mut conn = db_conn!(config);
    let branch_id = resolve_branch(&config, &headers, &mut conn);
    ensure_sample_for_branch(&mut conn, branch_id);

    let statuses: Vec<AgentStatus> = attendant_agent_status::table
        .filter(attendant_agent_status::branch_id.eq(Some(branch_id)))
        .order(attendant_agent_status::status.asc())
        .load(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;
    let agents = statuses
        .iter()
        .map(|row| to_agent(&mut conn, row))
        .collect();
    Ok(Json(agents))
}

#[derive(QueryableByName)]
struct AvgRow {
    #[diesel(sql_type = BigInt)]
    avg_wait: i64,
    #[diesel(sql_type = BigInt)]
    avg_handle: i64,
    #[diesel(sql_type = Double)]
    satisfaction_avg: f64,
}

pub async fn get_attendant_stats(
    State(config): State<Arc<crate::AttendantConfig>>,
    headers: HeaderMap,
) -> Result<Json<AttendantStats>, (StatusCode, String)> {
    let mut conn = db_conn!(config);
    let branch_id = resolve_branch(&config, &headers, &mut conn);
    ensure_sample_for_branch(&mut conn, branch_id);
    let epoch = DateTime::<Utc>::UNIX_EPOCH.naive_utc();
    let today = Utc::now()
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .unwrap_or(epoch);
    let today_utc = DateTime::<Utc>::from_naive_utc_and_offset(today, Utc);

    let total_sessions_today: i64 = attendant_sessions::table
        .filter(attendant_sessions::branch_id.eq(Some(branch_id)))
        .filter(attendant_sessions::created_at.ge(today_utc))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);
    let active_sessions: i64 = attendant_sessions::table
        .filter(attendant_sessions::branch_id.eq(Some(branch_id)))
        .filter(attendant_sessions::status.eq("active"))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);
    let waiting_sessions: i64 = attendant_sessions::table
        .filter(attendant_sessions::branch_id.eq(Some(branch_id)))
        .filter(attendant_sessions::status.eq("waiting"))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);
    let agents_online: i64 = attendant_agent_status::table
        .filter(attendant_agent_status::branch_id.eq(Some(branch_id)))
        .filter(attendant_agent_status::status.eq("online"))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);
    let agents_on_break: i64 = attendant_agent_status::table
        .filter(attendant_agent_status::branch_id.eq(Some(branch_id)))
        .filter(attendant_agent_status::status.eq("break"))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);
    let averages = diesel::sql_query(
        "SELECT COALESCE(AVG(wait_time_seconds), 0)::BIGINT AS avg_wait, \
                COALESCE(AVG(handle_time_seconds), 0)::BIGINT AS avg_handle, \
                COALESCE(AVG(satisfaction_rating), 0)::DOUBLE PRECISION AS satisfaction_avg \
         FROM attendant_sessions WHERE branch_id = $1",
    )
    .bind::<SqlUuid, _>(branch_id)
    .get_result::<AvgRow>(&mut conn)
    .optional()
    .ok()
    .flatten();

    let stats = AttendantStats {
        total_sessions_today,
        active_sessions,
        waiting_sessions,
        avg_wait_time_seconds: averages.as_ref().map(|row| row.avg_wait).unwrap_or(0),
        avg_handle_time_seconds: averages.as_ref().map(|row| row.avg_handle).unwrap_or(0),
        agents_online,
        agents_on_break,
        satisfaction_avg: averages.as_ref().map(|row| row.satisfaction_avg).unwrap_or(0.0),
    };
    Ok(Json(stats))
}
