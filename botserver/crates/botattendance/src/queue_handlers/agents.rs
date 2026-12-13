use super::*;
use botschema::attendant_agent_status;

const STATUSES: [&str; 4] = ["online", "busy", "away", "offline"];

fn api_fail(status: StatusCode, code: &str, message: &str) -> (StatusCode, Json<serde_json::Value>) {
    (
        status,
        Json(serde_json::json!({ "error": message, "code": code })),
    )
}

/// The chat pipeline addresses a person either by UUID or by the directory id
/// (`zitadel:{sub}`); both must land on the same `users.id` here.
pub(crate) fn normalize_agent_id(raw: &str) -> Option<Uuid> {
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

fn normalize_status(raw: &str) -> Option<&'static str> {
    let value = raw.trim().to_ascii_lowercase();
    STATUSES
        .iter()
        .copied()
        .find(|candidate| *candidate == value.as_str())
}

/// Row id of this agent's presence in the current workspace, or the presence
/// row the organisation already owns (`UNIQUE(org_id, agent_id)`).
fn status_row_id(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    org_id: Uuid,
    agent_id: Uuid,
) -> Option<Uuid> {
    let scoped = attendant_agent_status::table
        .filter(attendant_agent_status::branch_id.eq(Some(branch)))
        .filter(attendant_agent_status::agent_id.eq(agent_id))
        .select(attendant_agent_status::id)
        .first::<Uuid>(conn)
        .ok();
    scoped.or_else(|| {
        attendant_agent_status::table
            .filter(attendant_agent_status::org_id.eq(org_id))
            .filter(attendant_agent_status::agent_id.eq(agent_id))
            .select(attendant_agent_status::id)
            .first::<Uuid>(conn)
            .ok()
    })
}

fn bot_context(conn: &mut diesel::PgConnection, branch: Uuid) -> Option<(Uuid, Uuid)> {
    let scoped = bots::table
        .filter(bots::branch_id.eq(branch))
        .select((bots::org_id, bots::id))
        .first::<(Uuid, Uuid)>(conn);
    match scoped {
        Ok(pair) => Some(pair),
        Err(diesel::result::Error::NotFound) => bots::table
            .select((bots::org_id, bots::id))
            .order(bots::created_at.asc())
            .first::<(Uuid, Uuid)>(conn)
            .ok(),
        Err(e) => {
            log::warn!("attendance join: bot lookup failed: {e}");
            None
        }
    }
}

fn display_name(conn: &mut diesel::PgConnection, agent_id: Uuid, fallback: Option<&str>) -> String {
    let found = users::table
        .filter(users::id.eq(agent_id))
        .select(users::username)
        .first::<String>(conn)
        .ok();
    match found {
        Some(name) if !name.trim().is_empty() => name,
        _ => fallback
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or("Attendant")
            .to_string(),
    }
}

/// `(status, status_message, last_activity_at)` for one joined agent.
type AgentRow = (String, Option<String>, chrono::DateTime<Utc>);

fn agent_row(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    agent_id: Uuid,
) -> Option<AgentRow> {
    attendant_agent_status::table
        .filter(attendant_agent_status::branch_id.eq(Some(branch)))
        .filter(attendant_agent_status::agent_id.eq(agent_id))
        .select((
            attendant_agent_status::status,
            attendant_agent_status::status_message,
            attendant_agent_status::last_activity_at,
        ))
        .first::<AgentRow>(conn)
        .ok()
}

fn to_agent(conn: &mut diesel::PgConnection, agent_id: Uuid, row: AgentRow) -> AttendantAgent {
    let (status, status_message, last_activity_at) = row;
    let online = status == "online";
    AttendantAgent {
        agent_id,
        name: display_name(conn, agent_id, None),
        available: online,
        status,
        status_message,
        last_activity_at: last_activity_at.to_rfc3339(),
        channel: None,
    }
}

pub fn load_agents_inner(
    config: &Arc<AttendanceConfig>,
) -> Result<Vec<AttendantAgent>, (StatusCode, Json<serde_json::Value>)> {
    let mut conn = config
        .pool
        .get()
        .map_err(|e| {
            log::error!("attendance agents: connection pool unavailable: {e}");
            api_fail(
                StatusCode::SERVICE_UNAVAILABLE,
                "DB_UNAVAILABLE",
                "The attendant database is unavailable.",
            )
        })?;
    let branch = (config.get_default_bot)(&mut conn);
    let rows = attendant_agent_status::table
        .filter(attendant_agent_status::branch_id.eq(Some(branch)))
        .order(attendant_agent_status::status.asc())
        .select((
            attendant_agent_status::agent_id,
            attendant_agent_status::status,
            attendant_agent_status::status_message,
            attendant_agent_status::last_activity_at,
        ))
        .load::<(Uuid, String, Option<String>, chrono::DateTime<Utc>)>(&mut conn)
        .map_err(|e| {
            log::error!("attendance agents: query failed: {e}");
            api_fail(
                StatusCode::INTERNAL_SERVER_ERROR,
                "QUERY_FAILED",
                "Could not read the attendant roster.",
            )
        })?;
    Ok(rows
        .into_iter()
        .map(|(agent_id, status, status_message, last_activity_at)| {
            to_agent(
                &mut conn,
                agent_id,
                (status, status_message, last_activity_at),
            )
        })
        .collect())
}

/// `POST /api/attendance/join` — registers the signed-in person as an
/// attendant and marks them online. No seed row and no CSV are required.
pub async fn join_attendant(
    State(config): State<Arc<AttendanceConfig>>,
    Json(request): Json<JoinAttendantRequest>,
) -> impl IntoResponse {
    let Some(agent_id) = normalize_agent_id(&request.agent_id) else {
        return api_fail(
            StatusCode::BAD_REQUEST,
            "AGENT_ID_INVALID",
            "An attendant id is required to join.",
        );
    };
    let name = request.name.clone();
    let channel = request.channel.clone();
    let result = tokio::task::spawn_blocking(move || {
        let mut db_conn = config
            .pool
            .get()
            .map_err(|e| format!("connection pool unavailable: {e}"))?;
        let branch = (config.get_default_bot)(&mut db_conn);
        let (org_id, bot_id) = bot_context(&mut db_conn, branch)
            .ok_or_else(|| "no bot is configured for this workspace".to_string())?;
        let now = Utc::now();
        let existing = status_row_id(&mut db_conn, branch, org_id, agent_id);
        match existing {
            Some(row_id) => {
                // Re-joining moves the presence into the workspace the person
                // is using now; `UNIQUE(org_id, agent_id)` allows one row.
                diesel::update(attendant_agent_status::table)
                    .filter(attendant_agent_status::id.eq(row_id))
                    .set((
                        attendant_agent_status::org_id.eq(org_id),
                        attendant_agent_status::bot_id.eq(bot_id),
                        attendant_agent_status::branch_id.eq(Some(branch)),
                        attendant_agent_status::status.eq("online"),
                        attendant_agent_status::status_message.eq(Some("available")),
                        attendant_agent_status::available_since.eq(Some(now)),
                        attendant_agent_status::break_started_at.eq(None::<chrono::DateTime<Utc>>),
                        attendant_agent_status::last_activity_at.eq(now),
                        attendant_agent_status::updated_at.eq(now),
                    ))
                    .execute(&mut db_conn)
                    .map_err(|e| format!("update failed: {e}"))?;
            }
            None => {
                diesel::insert_into(attendant_agent_status::table)
                    .values((
                        attendant_agent_status::id.eq(Uuid::new_v4()),
                        attendant_agent_status::org_id.eq(org_id),
                        attendant_agent_status::bot_id.eq(bot_id),
                        attendant_agent_status::agent_id.eq(agent_id),
                        attendant_agent_status::status.eq("online"),
                        attendant_agent_status::status_message.eq(Some("available")),
                        attendant_agent_status::current_sessions.eq(0),
                        attendant_agent_status::max_sessions.eq(5),
                        attendant_agent_status::last_activity_at.eq(now),
                        attendant_agent_status::break_started_at.eq(None::<chrono::DateTime<Utc>>),
                        attendant_agent_status::break_reason.eq(None::<String>),
                        attendant_agent_status::available_since.eq(Some(now)),
                        attendant_agent_status::created_at.eq(now),
                        attendant_agent_status::updated_at.eq(now),
                        attendant_agent_status::branch_id.eq(Some(branch)),
                    ))
                    .execute(&mut db_conn)
                    .map_err(|e| format!("insert failed: {e}"))?;
            }
        }
        let mut agent = agent_row(&mut db_conn, branch, agent_id)
            .map(|row| to_agent(&mut db_conn, agent_id, row))
            .ok_or_else(|| "the attendant row could not be read back".to_string())?;
        if agent.name == "Attendant" {
            agent.name = display_name(&mut db_conn, agent_id, name.as_deref());
        }
        agent.channel = channel;
        Ok::<AttendantAgent, String>(agent)
    })
    .await;

    match result {
        Ok(Ok(agent)) => {
            crate::events::publish(serde_json::json!({
                "type": "queue_update",
                "reason": "attendant_joined",
                "agent_id": agent.agent_id,
                "timestamp": Utc::now().to_rfc3339(),
            }));
            (StatusCode::OK, Json(serde_json::json!(agent)))
        }
        Ok(Err(e)) => {
            log::warn!("attendance join failed: {e}");
            api_fail(
                StatusCode::CONFLICT,
                "JOIN_FAILED",
                "Could not register this attendant. Check the workspace configuration.",
            )
        }
        Err(e) => {
            log::error!("attendance join task failed: {e}");
            api_fail(
                StatusCode::INTERNAL_SERVER_ERROR,
                "JOIN_TASK_FAILED",
                "Could not register this attendant.",
            )
        }
    }
}

/// `GET /api/attendance/agents` — the joined roster, with live status.
pub async fn list_agents(State(config): State<Arc<AttendanceConfig>>) -> impl IntoResponse {
    let result = tokio::task::spawn_blocking({
        let config = config.clone();
        move || load_agents_inner(&config)
    })
    .await;
    match result {
        Ok(Ok(agents)) => (StatusCode::OK, Json(serde_json::json!(agents))),
        Ok(Err((status, body))) => (status, body),
        Err(e) => {
            log::error!("attendance agents task failed: {e}");
            api_fail(
                StatusCode::INTERNAL_SERVER_ERROR,
                "AGENTS_TASK_FAILED",
                "Could not read the attendant roster.",
            )
        }
    }
}

/// `PUT /api/attendance/agents/{id}/status` — online/busy/away/offline.
pub async fn update_agent_status(
    State(config): State<Arc<AttendanceConfig>>,
    Path(agent_id): Path<Uuid>,
    Json(request): Json<AgentStatusRequest>,
) -> impl IntoResponse {
    let Some(status) = normalize_status(&request.status) else {
        return api_fail(
            StatusCode::BAD_REQUEST,
            "STATUS_INVALID",
            "Status must be online, busy, away or offline.",
        );
    };
    let message = request.status_message.clone();
    let result = tokio::task::spawn_blocking(move || {
        let mut db_conn = config
            .pool
            .get()
            .map_err(|e| format!("connection pool unavailable: {e}"))?;
        let branch = (config.get_default_bot)(&mut db_conn);
        let now = Utc::now();
        let available_since = if status == "online" { Some(now) } else { None };
        let break_started = if status == "busy" || status == "away" {
            Some(now)
        } else {
            None
        };
        let updated = diesel::update(
            attendant_agent_status::table
                .filter(attendant_agent_status::branch_id.eq(Some(branch)))
                .filter(attendant_agent_status::agent_id.eq(agent_id)),
        )
        .set((
            attendant_agent_status::status.eq(status),
            attendant_agent_status::status_message.eq(message.clone()),
            attendant_agent_status::last_activity_at.eq(now),
            attendant_agent_status::available_since.eq(available_since),
            attendant_agent_status::break_started_at.eq(break_started),
            attendant_agent_status::updated_at.eq(now),
        ))
        .execute(&mut db_conn)
        .map_err(|e| format!("update failed: {e}"))?;
        if updated == 0 {
            return Err("not joined".to_string());
        }
        agent_row(&mut db_conn, branch, agent_id)
            .map(|row| to_agent(&mut db_conn, agent_id, row))
            .ok_or_else(|| "the attendant row could not be read back".to_string())
    })
    .await;

    match result {
        Ok(Ok(agent)) => {
            crate::events::publish(serde_json::json!({
                "type": "queue_update",
                "reason": "attendant_status",
                "agent_id": agent.agent_id,
                "status": agent.status,
                "timestamp": Utc::now().to_rfc3339(),
            }));
            (StatusCode::OK, Json(serde_json::json!(agent)))
        }
        Ok(Err(e)) if e == "not joined" => api_fail(
            StatusCode::NOT_FOUND,
            "AGENT_NOT_JOINED",
            "Join as an attendant before changing your status.",
        ),
        Ok(Err(e)) => {
            log::warn!("attendance status update failed: {e}");
            api_fail(
                StatusCode::INTERNAL_SERVER_ERROR,
                "STATUS_UPDATE_FAILED",
                "Could not update the attendant status.",
            )
        }
        Err(e) => {
            log::error!("attendance status task failed: {e}");
            api_fail(
                StatusCode::INTERNAL_SERVER_ERROR,
                "STATUS_TASK_FAILED",
                "Could not update the attendant status.",
            )
        }
    }
}

/// Resolves the roster entry for a claim/transfer target. `None` means the
/// agent never joined, so the console must not offer that identity.
pub fn joined_agent(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    agent_id: Uuid,
) -> Option<AttendantAgent> {
    agent_row(conn, branch, agent_id).map(|row| to_agent(conn, agent_id, row))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_uuid_agent_id_is_kept() {
        let id = Uuid::new_v4();
        assert_eq!(normalize_agent_id(&id.to_string()), Some(id));
        assert_eq!(normalize_agent_id("  "), None);
    }

    #[test]
    fn a_directory_id_maps_to_a_stable_uuid() {
        let first = normalize_agent_id("zitadel-user-42");
        let second = normalize_agent_id("zitadel-user-42");
        assert_eq!(first, second);
        assert!(first.is_some());
        assert_ne!(first, normalize_agent_id("zitadel-user-43"));
    }

    #[test]
    fn only_known_statuses_are_accepted() {
        assert_eq!(normalize_status("ONLINE"), Some("online"));
        assert_eq!(normalize_status(" away "), Some("away"));
        assert_eq!(normalize_status("sleeping"), None);
    }
}
