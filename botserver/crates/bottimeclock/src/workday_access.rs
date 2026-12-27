//! Identity, branch and task checks shared by the workday allocation runtime (#4532).

use axum::http::StatusCode;
use diesel::sql_types::{Text, Uuid as SqlUuid};
use diesel::{OptionalExtension, RunQueryDsl};
use uuid::Uuid;

use crate::db;
use crate::employee_identity::{
    self, load_employee_links, resolve_employee_access, AllocationUnavailable, EmployeeAccess,
};
use crate::workday_reconcile::WorkdayReconciliation;
use crate::workday_view::{AllocationAccess, AllocationError};

pub(crate) fn connect() -> Result<
    diesel::r2d2::PooledConnection<diesel::r2d2::ConnectionManager<diesel::PgConnection>>,
    AllocationError,
> {
    let pool = db::pool().map_err(|(_, message)| AllocationError::internal("pool", message))?;
    pool.get()
        .map_err(|error| AllocationError::internal("connection", error))
}

pub(crate) fn parse_user(user_id: Option<&str>) -> Result<Uuid, AllocationError> {
    user_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .and_then(|value| Uuid::parse_str(value).ok())
        .filter(|id| !id.is_nil())
        .ok_or_else(|| {
            AllocationError::new(
                StatusCode::UNAUTHORIZED,
                AllocationUnavailable::MissingAuthentication.code(),
                "timeclock-allocation-sign-in",
                AllocationUnavailable::MissingAuthentication.message(),
            )
        })
}

pub(crate) fn db_error(context: &str, error: (StatusCode, String)) -> AllocationError {
    AllocationError::internal(context, error.1)
}

pub(crate) fn static_message_key(key: &str) -> &'static str {
    match key {
        "timeclock-allocation-sign-in" => "timeclock-allocation-sign-in",
        "timeclock-allocation-cross-branch" => "timeclock-allocation-cross-branch",
        "timeclock-allocation-unlinked" => "timeclock-allocation-unlinked",
        "timeclock-allocation-ambiguous" => "timeclock-allocation-ambiguous",
        "timeclock-allocation-delegated" => "timeclock-allocation-delegated",
        "timeclock-allocation-error" => "timeclock-allocation-error",
        "timeclock-allocation-stale" => "timeclock-allocation-stale",
        "timeclock-allocation-on-break" => "timeclock-allocation-on-break",
        "timeclock-allocation-not-clocked-in" => "timeclock-allocation-not-clocked-in",
        "timeclock-allocation-task-unavailable" => "timeclock-allocation-task-unavailable",
        "timeclock-allocation-conflict" => "timeclock-allocation-conflict",
        _ => "timeclock-allocation-error",
    }
}

pub(crate) fn error_from_unavailable(reason: AllocationUnavailable) -> AllocationError {
    let status = if reason == AllocationUnavailable::MissingAuthentication {
        StatusCode::UNAUTHORIZED
    } else if reason == AllocationUnavailable::TaskUnavailable {
        StatusCode::NOT_FOUND
    } else {
        StatusCode::FORBIDDEN
    };
    AllocationError::new(status, reason.code(), reason.message_key(), reason.message())
}

pub(crate) fn access_error(access: &AllocationAccess) -> AllocationError {
    let code = access
        .reason_code
        .as_deref()
        .unwrap_or("unauthorized");
    let message_key = access
        .message_key
        .as_deref()
        .map(static_message_key)
        .unwrap_or("timeclock-allocation-error");
    let message = access
        .message
        .as_deref()
        .unwrap_or("Task hours are not available for this account.");
    AllocationError::new(StatusCode::FORBIDDEN, code, message_key, message)
}

fn access_from_employee_access(access: &EmployeeAccess) -> AllocationAccess {
    match &access.allocation {
        Ok(_) => AllocationAccess::allowed(),
        Err(reason) => {
            AllocationAccess::unavailable(reason.code(), reason.message_key(), reason.message())
        }
    }
}

fn employee_in_branch(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    employee_id: Uuid,
) -> Result<bool, AllocationError> {
    employee_identity::employee_exists(conn, branch_id, employee_id)
        .map_err(|error| db_error("employee lookup", error))
}

/// Resolves the signed-in user's own employee through explicit, active links.
/// Name/email matches never participate.
pub(crate) fn resolve_self_employee(
    branch_id: Uuid,
    conn: &mut diesel::PgConnection,
    user_id: Uuid,
) -> Result<Option<(Uuid, AllocationAccess)>, AllocationError> {
    #[derive(diesel::QueryableByName)]
    struct LinkRow {
        #[diesel(sql_type = SqlUuid)]
        employee_id: Uuid,
    }
    employee_identity::ensure_identity_schema(conn)
        .map_err(|error| db_error("identity schema", (StatusCode::INTERNAL_SERVER_ERROR, error.to_string())))?;
    let rows: Vec<LinkRow> = diesel::sql_query(
        "SELECT DISTINCT employee_id FROM timeclock_employee_links
         WHERE branch_id = $1 AND user_id = $2 AND active = true
         ORDER BY employee_id ASC",
    )
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlUuid, _>(user_id)
    .load(conn)
    .map_err(|error| db_error("self link lookup", (StatusCode::INTERNAL_SERVER_ERROR, error.to_string())))?;
    if rows.is_empty() {
        return Ok(None);
    }
    if rows.len() > 1 {
        return Err(error_from_unavailable(AllocationUnavailable::Ambiguous));
    }
    let employee_id = rows[0].employee_id;
    if !employee_in_branch(conn, branch_id, employee_id)? {
        return Ok(None);
    }
    let links = load_employee_links(conn, branch_id, employee_id)
        .map_err(|error| db_error("employee links", error))?;
    let resolved = resolve_employee_access(branch_id, Some(user_id), employee_id, true, &links);
    Ok(Some((employee_id, access_from_employee_access(&resolved))))
}

/// Resolves access to an explicitly selected employee, keeping attendance
/// readable while reporting why task credit is unavailable.
pub(crate) fn resolve_explicit_access(
    branch_id: Uuid,
    conn: &mut diesel::PgConnection,
    user_id: Uuid,
    employee_id: Uuid,
) -> Result<AllocationAccess, AllocationError> {
    if employee_id.is_nil() || !employee_in_branch(conn, branch_id, employee_id)? {
        return Err(error_from_unavailable(AllocationUnavailable::CrossBranch));
    }
    let links = load_employee_links(conn, branch_id, employee_id)
        .map_err(|error| db_error("employee links", error))?;
    let resolved = resolve_employee_access(branch_id, Some(user_id), employee_id, true, &links);
    Ok(access_from_employee_access(&resolved))
}

pub(crate) fn has_any_active_link(
    branch_id: Uuid,
    conn: &mut diesel::PgConnection,
    user_id: Uuid,
    employee_id: Uuid,
) -> Result<bool, AllocationError> {
    let links = load_employee_links(conn, branch_id, employee_id)
        .map_err(|error| db_error("employee links", error))?;
    Ok(links
        .iter()
        .any(|link| link.active && link.branch_id == branch_id && link.user_id == user_id))
}

pub(crate) fn authorize_start(
    access: &AllocationAccess,
    task_info: Option<&TaskInfo>,
) -> Result<(), AllocationError> {
    if !access.can_allocate {
        return Err(access_error(access));
    }
    let Some(task) = task_info else {
        return Err(AllocationError::new(
            StatusCode::NOT_FOUND,
            AllocationUnavailable::TaskUnavailable.code(),
            "timeclock-allocation-task-unavailable",
            "This task is no longer available. Choose another task; you can still stop the current task.",
        ));
    };
    if !task_assignable(&task.status) {
        return Err(AllocationError::new(
            StatusCode::CONFLICT,
            AllocationUnavailable::TaskUnavailable.code(),
            "timeclock-allocation-task-unavailable",
            "This task is no longer available. Choose another task; you can still stop the current task.",
        ));
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub(crate) struct TaskInfo {
    pub title: String,
    pub status: String,
    pub project_id: Option<Uuid>,
}

pub(crate) fn load_task_info(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    task_id: Uuid,
) -> Result<Option<TaskInfo>, AllocationError> {
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        title: String,
        #[diesel(sql_type = Text)]
        status: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<SqlUuid>)]
        project_id: Option<Uuid>,
    }
    let row: Option<Row> = diesel::sql_query(
        "SELECT title, status, project_id FROM tasks WHERE id = $1 AND branch_id = $2",
    )
    .bind::<SqlUuid, _>(task_id)
    .bind::<SqlUuid, _>(branch_id)
    .get_result(conn)
    .optional()
    .map_err(|error| db_error("task lookup", (StatusCode::INTERNAL_SERVER_ERROR, error.to_string())))?;
    Ok(row.map(|value| TaskInfo {
        title: value.title,
        status: value.status,
        project_id: value.project_id,
    }))
}

pub(crate) fn task_assignable(status: &str) -> bool {
    !matches!(
        status.trim().to_ascii_lowercase().as_str(),
        "archived" | "cancelled" | "canceled" | "completed" | "complete" | "done" | "deleted"
    )
}

pub(crate) fn gate_error(work: &WorkdayReconciliation) -> Option<AllocationError> {
    if work.breaks.iter().any(|interval| interval.open) {
        return Some(AllocationError::new(
            StatusCode::CONFLICT,
            "on_break",
            "timeclock-allocation-on-break",
            "You are on a break. After the break, choose a task to resume.",
        ));
    }
    if !work.working.iter().any(|interval| interval.open) {
        return Some(AllocationError::new(
            StatusCode::CONFLICT,
            "not_clocked_in",
            "timeclock-allocation-not-clocked-in",
            "Clock in to start tracking task hours.",
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workday_reconcile::{reconcile_workday, SourcePunch};
    use botclock::punch::PunchKind;
    use chrono::{NaiveDate, Utc};

    fn at(hour: u32, minute: u32) -> Option<chrono::DateTime<Utc>> {
        NaiveDate::from_ymd_opt(2026, 12, 14)?
            .and_hms_opt(hour, minute, 0)
            .map(|naive| naive.and_utc())
    }

    fn workday(punches: Vec<SourcePunch>, now: chrono::DateTime<Utc>) -> WorkdayReconciliation {
        let day = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap_or(NaiveDate::MIN);
        reconcile_workday(
            Uuid::from_u128(1),
            Uuid::from_u128(2),
            day,
            &punches,
            now,
        )
    }

    #[test]
    fn task_action_gate_explains_not_clocked_in_break_and_working() {
        let branch = Uuid::from_u128(1);
        let employee = Uuid::from_u128(2);
        let now = at(12, 30).unwrap_or_else(Utc::now);
        let punch = |id: u128, kind: PunchKind, hour: u32, minute: u32| {
            at(hour, minute).map(|when| SourcePunch::new(branch, employee, Uuid::from_u128(id), kind, when))
        };
        let none = gate_error(&workday(Vec::new(), now));
        assert_eq!(none.map(|error| error.code), Some("not_clocked_in".to_string()));

        let mut clocked_in = Vec::new();
        if let Some(entry) = punch(10, PunchKind::In, 8, 0) {
            clocked_in.push(entry);
        }
        assert!(gate_error(&workday(clocked_in.clone(), now)).is_none());

        let mut on_break = clocked_in;
        if let Some(entry) = punch(11, PunchKind::BreakStart, 12, 0) {
            on_break.push(entry);
        }
        assert_eq!(
            gate_error(&workday(on_break, now)).map(|error| error.code),
            Some("on_break".to_string())
        );
    }

    #[test]
    fn unavailable_and_archived_tasks_are_not_assignable() {
        assert!(task_assignable("pending"));
        assert!(task_assignable("in_progress"));
        assert!(!task_assignable("archived"));
        assert!(!task_assignable("cancelled"));
        assert!(!task_assignable("completed"));
    }
}
