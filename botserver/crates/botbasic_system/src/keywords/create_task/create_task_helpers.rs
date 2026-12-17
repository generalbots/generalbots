//! Helpers for CREATE_TASK (#2065/#3229), split out to keep the keyword file
//! inside the AGENTS.md size limit.

use std::sync::Arc;

use botbasic_types::{BasicRuntime, UserSession};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use diesel::prelude::*;
use log::trace;
use uuid::Uuid;

/// Resolve a task assignee: a UUID is used as-is, an email is looked up in
/// `users`. An unknown address leaves the task unassigned instead of failing
/// the automation that opened it.
pub(super) fn resolve_user_id(conn: &mut diesel::PgConnection, assignee: &str) -> Option<Uuid> {
    if let Ok(id) = Uuid::parse_str(assignee.trim()) {
        return Some(id);
    }
    #[derive(diesel::QueryableByName)]
    struct UserRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    diesel::sql_query("SELECT id FROM users WHERE email = $1 LIMIT 1")
        .bind::<diesel::sql_types::Text, _>(assignee.trim())
        .get_result::<UserRow>(conn)
        .optional()
        .map_err(|error| log::debug!("CREATE_TASK assignee lookup failed: {error}"))
        .ok()
        .flatten()
        .map(|row| row.id)
}

pub(super) fn smart_assign_task(
    state: &Arc<dyn BasicRuntime>,
    _user: &UserSession,
    task_id: &str,
    team: Vec<String>,
    load_balance: bool,
) -> Result<String, String> {
    // An empty team used to panic on `team[0]`; report it instead so the BASIC
    // script gets an error it can handle.
    if team.is_empty() {
        return Err("ASSIGN_SMART needs at least one team member".to_string());
    }

    if !load_balance {
        return Ok(team[0].clone());
    }

    let mut conn = state.db_pool().get().map_err(|e| format!("DB error: {}", e))?;
    let mut best_assignee = team[0].clone();
    let mut best_id: Option<Uuid> = None;
    let mut min_workload = i64::MAX;

    for member in &team {
        let Some(member_id) = resolve_user_id(&mut conn, member) else {
            continue;
        };
        #[derive(QueryableByName)]
        struct TaskCount {
            #[diesel(sql_type = diesel::sql_types::BigInt)]
            task_count: i64,
        }
        let counts: Vec<TaskCount> = diesel::sql_query(
            "SELECT COUNT(*) as task_count FROM tasks \
             WHERE assignee_id = $1 AND status IN ('todo', 'in_progress')",
        )
        .bind::<diesel::sql_types::Uuid, _>(member_id)
        .load(&mut *conn)
        .unwrap_or_default();
        if let Some(count) = counts.first() {
            if count.task_count < min_workload {
                min_workload = count.task_count;
                best_assignee.clone_from(member);
                best_id = Some(member_id);
            }
        }
    }

    if let (Some(assignee_id), Ok(task_uuid)) = (best_id, Uuid::parse_str(task_id)) {
        diesel::sql_query("UPDATE tasks SET assignee_id = $1 WHERE id = $2")
            .bind::<diesel::sql_types::Uuid, _>(assignee_id)
            .bind::<diesel::sql_types::Uuid, _>(task_uuid)
            .execute(&mut *conn)
            .map_err(|e| {
                log::error!("Failed to update task assignment: {}", e);
                format!("Failed to update task assignment: {}", e)
            })?;
    }

    trace!(
        "Smart-assigned task {} to {} (workload: {})",
        task_id,
        best_assignee,
        min_workload
    );

    Ok(best_assignee)
}

pub(super) fn auto_assign_task(state: &Arc<dyn BasicRuntime>, project_id: Option<&str>) -> Result<String, String> {
    let mut conn = state.db_pool().get().map_err(|e| format!("DB error: {}", e))?;

    #[derive(QueryableByName)]
    struct TeamMember {
        #[diesel(sql_type = diesel::sql_types::Text)]
        assignee: String,
    }

    let team: Vec<TeamMember> = match project_id {
        Some(proj_id) => diesel::sql_query(
            "SELECT DISTINCT assignee FROM tasks
             WHERE project_id = $1::uuid AND assignee IS NOT NULL
             ORDER BY COUNT(*) ASC LIMIT 5",
        )
        .bind::<diesel::sql_types::Text, _>(proj_id)
        .load(&mut *conn),
        None => diesel::sql_query(
            "SELECT DISTINCT assignee FROM tasks
             WHERE assignee IS NOT NULL
             ORDER BY COUNT(*) ASC LIMIT 5",
        )
        .load(&mut *conn),
    }
    .unwrap_or_else(|e| {
        log::warn!("Failed to load team members: {e}");
        Vec::new()
    });

    if team.is_empty() {
        return Ok("unassigned".to_string());
    }

    Ok(team[0].assignee.clone())
}

pub(super) fn parse_due_date(due_date: &str) -> Result<Option<DateTime<Utc>>, String> {
    let due_lower = due_date.to_lowercase();

    if due_lower == "null" || due_lower.is_empty() {
        return Ok(None);
    }

    let now = Utc::now();

    if due_lower.starts_with('+') {
        let days_str = due_lower
            .trim_start_matches('+')
            .split_whitespace()
            .next()
            .unwrap_or("0");
        if let Ok(days) = days_str.parse::<i64>() {
            return Ok(Some(now + Duration::days(days)));
        }
    }

    if due_lower == "today" {
        if let Some(time) = now.date_naive().and_hms_opt(0, 0, 0) {
            return Ok(Some(time.and_utc()));
        }
    }

    if due_lower == "tomorrow" {
        if let Some(time) = (now + Duration::days(1)).date_naive().and_hms_opt(17, 0, 0) {
            return Ok(Some(time.and_utc()));
        }
    }

    if due_lower.contains("next week") {
        return Ok(Some(now + Duration::days(7)));
    }

    if due_lower.contains("next month") {
        return Ok(Some(now + Duration::days(30)));
    }

    if let Ok(date) = NaiveDate::parse_from_str(due_date, "%Y-%m-%d") {
        if let Some(time) = date.and_hms_opt(0, 0, 0) {
            return Ok(Some(time.and_utc()));
        }
    }

    Ok(Some(now + Duration::days(3)))
}

pub(super) fn determine_priority(due_date: Option<DateTime<Utc>>) -> String {
    if let Some(due) = due_date {
        let now = Utc::now();
        let days_until = (due - now).num_days();

        if days_until <= 1 {
            "high".to_string()
        } else if days_until <= 7 {
            "medium".to_string()
        } else {
            "low".to_string()
        }
    } else {
        "medium".to_string()
    }
}

fn locale_for_recipient(
    conn: &mut diesel::PgConnection,
    state: &Arc<dyn BasicRuntime>,
    user_id: Uuid,
) -> botlib::i18n::Locale {
    #[derive(diesel::QueryableByName)]
    struct PrefRow {
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        value: Option<String>,
    }
    let preference = diesel::sql_query(
        "SELECT preference_value::text AS value FROM user_preferences \
         WHERE user_id = $1 AND preference_key = 'locale' LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .get_result::<PrefRow>(conn)
    .optional()
    .ok()
    .flatten()
    .and_then(|row| row.value)
    .and_then(|raw| serde_json::from_str::<String>(&raw).ok());
    preference
        .or_else(|| state.config_value("locale"))
        .and_then(|code| botlib::i18n::Locale::new(code.trim()))
        .unwrap_or_default()
}

/// Stores the in-app task assignment notification for the resolved assignee.
/// Returns `Ok(false)` when the task is unassigned instead of claiming a
/// delivery; database failures propagate so the caller can log them honestly.
pub(super) fn send_task_notification(
    state: &Arc<dyn BasicRuntime>,
    conn: &mut diesel::PgConnection,
    task_id: Uuid,
    title: &str,
    assignee_id: Option<Uuid>,
) -> Result<bool, String> {
    let Some(recipient_id) = assignee_id else {
        return Ok(false);
    };
    let locale = locale_for_recipient(conn, state, recipient_id);
    let notification_title =
        botlib::i18n::translate(&locale, "notification-title-task-assigned", &[]);
    let notification_body = botlib::i18n::translate(
        &locale,
        "notification-task-assigned-to-you",
        &[("task", title)],
    );
    let params = serde_json::json!({
        "id": task_id.to_string(),
        "task_id": task_id.to_string()
    })
    .to_string();
    diesel::sql_query(
        "INSERT INTO user_notifications \
         (user_id, org_id, kind, resource_type, resource_id, title, body, \
          deep_app, deep_params, actor_id) \
         VALUES ($1, NULL, 'task_assigned', 'task', $2, $3, $4, 'tasks', $5::jsonb, NULL) \
         ON CONFLICT (user_id, kind, resource_type, resource_id) DO NOTHING",
    )
    .bind::<diesel::sql_types::Uuid, _>(recipient_id)
    .bind::<diesel::sql_types::Text, _>(&task_id.to_string())
    .bind::<diesel::sql_types::Text, _>(&notification_title)
    .bind::<diesel::sql_types::Text, _>(&notification_body)
    .bind::<diesel::sql_types::Text, _>(&params)
    .execute(conn)
    .map_err(|error| format!("Task notification insert error: {error}"))?;
    Ok(true)
}
