//! Read-side workday allocation queries and runtime sync helpers (#4532).

use std::collections::HashMap;

use axum::http::StatusCode;
use chrono::{NaiveDate, Utc};
use diesel::{Connection, RunQueryDsl};
use uuid::Uuid;

use crate::allocation_reconcile::{
    reconcile_task_allocations, AllocationReconcileInput, AllocationReconciliation,
};
use crate::allocation_sync;
use crate::attribution_store;
use crate::employee_identity::AllocationUnavailable;
use crate::reconcile;
use crate::workday_access::{
    access_error, connect, db_error, error_from_unavailable, load_task_info, parse_user,
    resolve_explicit_access, resolve_self_employee, task_assignable, TaskInfo,
};
use crate::workday_reconcile::SourcePunch;
use crate::workday_view::{
    AllocationAccess, AllocationError, RunningTask, TaskAllocationRow, TaskOption, WorkdayView,
};

pub(crate) fn stale_error() -> AllocationError {
    AllocationError::new(
        StatusCode::CONFLICT,
        "stale_workday",
        "timeclock-allocation-stale",
        "This workday changed in another window. Refresh and try again.",
    )
}

pub(crate) fn task_unavailable_error() -> AllocationError {
    AllocationError::new(
        StatusCode::CONFLICT,
        AllocationUnavailable::TaskUnavailable.code(),
        "timeclock-allocation-task-unavailable",
        "This task is no longer available. Choose another task; you can still stop the current task.",
    )
}

pub(crate) fn load_punches(
    branch_id: Uuid,
    employee_id: Uuid,
    workday: NaiveDate,
) -> Result<Vec<SourcePunch>, AllocationError> {
    let mut conn = connect()?;
    load_punches_on(&mut conn, branch_id, employee_id, workday)
}

pub(crate) fn load_punches_on(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    employee_id: Uuid,
    workday: NaiveDate,
) -> Result<Vec<SourcePunch>, AllocationError> {
    let events = reconcile::events_for_day_on(conn, branch_id, employee_id, workday)
        .map_err(|error| db_error("load punches", error))?;
    Ok(events
        .into_iter()
        .map(|event| SourcePunch::new(branch_id, employee_id, event.id, event.kind, event.at))
        .collect())
}

fn add_task_info(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    task_id: Uuid,
    cache: &mut HashMap<Uuid, Option<TaskInfo>>,
) -> Result<Option<TaskInfo>, AllocationError> {
    if let Some(existing) = cache.get(&task_id) {
        return Ok(existing.clone());
    }
    let info = load_task_info(conn, branch_id, task_id)?;
    cache.insert(task_id, info.clone());
    Ok(info)
}

pub(crate) fn assemble_view(
    branch_id: Uuid,
    employee_id: Uuid,
    workday: NaiveDate,
    reconciliation: &AllocationReconciliation,
    revision: u64,
    pending: bool,
    access: AllocationAccess,
) -> Result<WorkdayView, AllocationError> {
    let mut conn = connect()?;
    assemble_view_on(
        &mut conn,
        branch_id,
        employee_id,
        workday,
        reconciliation,
        revision,
        pending,
        access,
    )
}

pub(crate) fn assemble_view_on(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    employee_id: Uuid,
    workday: NaiveDate,
    reconciliation: &AllocationReconciliation,
    revision: u64,
    pending: bool,
    access: AllocationAccess,
) -> Result<WorkdayView, AllocationError> {
    let mut cache: HashMap<Uuid, Option<TaskInfo>> = HashMap::new();
    let mut allocations: Vec<TaskAllocationRow> = Vec::new();
    for allocation in &reconciliation.allocations {
        let info = add_task_info(conn, branch_id, allocation.task_id, &mut cache)?;
        allocations.push(TaskAllocationRow {
            task_id: allocation.task_id,
            title: info.as_ref().map(|task| task.title.clone()),
            project_id: info.as_ref().and_then(|task| task.project_id),
            minutes: allocation.minutes,
            status: allocation.status,
            provisional: allocation.provisional,
        });
    }
    let running_task = match reconciliation
        .segments
        .iter()
        .find(|segment| segment.open)
        .map(|segment| segment.task_id)
    {
        Some(task_id) => {
            let info = add_task_info(conn, branch_id, task_id, &mut cache)?;
            Some(RunningTask {
                task_id,
                title: info.as_ref().map(|task| task.title.clone()),
                project_id: info.as_ref().and_then(|task| task.project_id),
                available: info
                    .as_ref()
                    .map(|task| task_assignable(&task.status))
                    .unwrap_or(false),
            })
        }
        None => None,
    };
    let on_break = reconciliation
        .work
        .breaks
        .iter()
        .any(|interval| interval.open);
    let clocked_in = on_break
        || reconciliation
            .work
            .working
            .iter()
            .any(|interval| interval.open);
    let status = if on_break {
        "break"
    } else if reconciliation.open {
        if reconciliation.allocations.is_empty() {
            "unassigned"
        } else {
            "open_shift"
        }
    } else if reconciliation.allocations.is_empty() {
        "unassigned"
    } else {
        "confirmed"
    };
    let assigned_minutes = reconciliation
        .allocations
        .iter()
        .map(|allocation| allocation.minutes)
        .sum();
    Ok(WorkdayView {
        employee_id: Some(employee_id),
        workday: Some(workday),
        revision: revision.max(1),
        status: status.to_string(),
        open: reconciliation.open,
        clocked_in,
        on_break,
        worked_minutes: reconciliation.worked_minutes,
        break_minutes: reconciliation.break_minutes,
        assigned_minutes,
        unassigned_minutes: reconciliation.unallocated_minutes,
        allocations,
        running_task,
        can_allocate: access.can_allocate,
        allocation_reason_code: access.reason_code,
        allocation_message_key: access.message_key,
        allocation_message: access.message,
        pending,
    })
}

pub(crate) fn unsynced_flag(
    branch_id: Uuid,
    employee_id: Uuid,
    workday: NaiveDate,
    reconciliation: &AllocationReconciliation,
) -> bool {
    match connect() {
        Ok(mut conn) => {
            unsynced_flag_on(&mut conn, branch_id, employee_id, workday, reconciliation)
        }
        Err(error) => {
            log::warn!("timeclock allocation sync check failed: {}", error.message);
            true
        }
    }
}

pub(crate) fn unsynced_flag_on(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    employee_id: Uuid,
    workday: NaiveDate,
    reconciliation: &AllocationReconciliation,
) -> bool {
    match allocation_sync::workday_allocations_synced_on(
        conn,
        branch_id,
        employee_id,
        workday,
        reconciliation,
    ) {
        Ok(synced) => !synced,
        Err((_, message)) => {
            log::warn!("timeclock allocation sync check failed: {message}");
            true
        }
    }
}

/// Reads the reconciled workday view for the signed-in worker or for an
/// explicitly selected employee inside the same branch.
pub fn workday_view_for_user(
    branch_id: Uuid,
    user_id: Option<&str>,
    employee_id: Option<Uuid>,
    workday: Option<NaiveDate>,
) -> Result<WorkdayView, AllocationError> {
    if branch_id.is_nil() {
        return Err(error_from_unavailable(AllocationUnavailable::MissingBranch));
    }
    let user = parse_user(user_id)?;
    let mut conn = connect()?;
    let (employee, access) = match employee_id {
        Some(employee) => {
            let access = resolve_explicit_access(branch_id, &mut conn, user, employee)?;
            // An employee selector is not a grant. Keep the attendance pane
            // independent, but never fetch another worker's attribution.
            if !access.can_allocate {
                return Ok(WorkdayView::empty(access, workday));
            }
            (Some(employee), access)
        }
        None => match resolve_self_employee(branch_id, &mut conn, user)? {
            Some((_, access)) if !access.can_allocate => {
                return Ok(WorkdayView::empty(access, workday));
            }
            Some(value) => (Some(value.0), value.1),
            None => {
                let access = AllocationAccess::unavailable(
                    AllocationUnavailable::Unlinked.code(),
                    AllocationUnavailable::Unlinked.message_key(),
                    AllocationUnavailable::Unlinked.message(),
                );
                return Ok(WorkdayView::empty(access, workday));
            }
        },
    };
    drop(conn);
    let Some(employee) = employee else {
        return Ok(WorkdayView::empty(access, workday));
    };
    let now = Utc::now();
    let day = match workday {
        Some(day) => day,
        None => reconcile::workday_date_for(branch_id, employee, now)
            .map_err(|error| db_error("workday date", error))?,
    };
    let punches = load_punches(branch_id, employee, day)?;
    let attributions = attribution_store::load_attributions(branch_id, employee, day)
        .map_err(|error| db_error("load attributions", error))?;
    let revision = allocation_sync::workday_revision(branch_id, employee, day)
        .map_err(|error| db_error("workday revision", error))?;
    let reconciliation = reconcile_task_allocations(&AllocationReconcileInput {
        branch_id,
        employee_id: employee,
        workday: day,
        now,
        revision,
        punches: &punches,
        attributions: &attributions,
    });
    let pending = unsynced_flag(branch_id, employee, day, &reconciliation);
    assemble_view(
        branch_id,
        employee,
        day,
        &reconciliation,
        revision,
        pending,
        access,
    )
}

/// Lists branch-scoped tasks that the verified worker may select.
pub fn list_available_tasks(
    branch_id: Uuid,
    user_id: Option<&str>,
    employee_id: Option<Uuid>,
) -> Result<Vec<TaskOption>, AllocationError> {
    if branch_id.is_nil() {
        return Err(error_from_unavailable(AllocationUnavailable::MissingBranch));
    }
    let user = parse_user(user_id)?;
    let mut conn = connect()?;
    let access = match employee_id {
        Some(employee) => resolve_explicit_access(branch_id, &mut conn, user, employee)?,
        None => match resolve_self_employee(branch_id, &mut conn, user)? {
            Some((_, access)) => access,
            None => return Err(error_from_unavailable(AllocationUnavailable::Unlinked)),
        },
    };
    if !access.can_allocate {
        return Err(access_error(&access));
    }
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        title: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        status: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
        project_id: Option<Uuid>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, title, status, project_id FROM tasks
         WHERE branch_id = $1 ORDER BY title ASC, id ASC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .load(&mut conn)
    .map_err(|error| {
        db_error(
            "task list",
            (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
        )
    })?;
    Ok(rows
        .into_iter()
        .filter(|row| task_assignable(&row.status))
        .map(|row| TaskOption {
            task_id: row.id,
            title: row.title,
            project_id: row.project_id,
            status: row.status,
        })
        .collect())
}

/// Reconciles pending stored events into `timeclock_allocations` for the
/// verified worker and returns the refreshed workday view.
pub fn reconcile_workday_for_user(
    branch_id: Uuid,
    user_id: Option<&str>,
    employee_id: Option<Uuid>,
    workday: Option<NaiveDate>,
) -> Result<WorkdayView, AllocationError> {
    if branch_id.is_nil() {
        return Err(error_from_unavailable(AllocationUnavailable::MissingBranch));
    }
    let user = parse_user(user_id)?;
    let mut conn = connect()?;
    let (employee, access) = match employee_id {
        Some(employee) => {
            let access = resolve_explicit_access(branch_id, &mut conn, user, employee)?;
            (employee, access)
        }
        None => match resolve_self_employee(branch_id, &mut conn, user)? {
            Some(value) => value,
            None => return Err(error_from_unavailable(AllocationUnavailable::Unlinked)),
        },
    };
    drop(conn);
    if !access.can_allocate {
        return Err(access_error(&access));
    }
    let _worker = crate::worker_lock::acquire(branch_id, employee);
    with_locked_worker(branch_id, employee, |conn| {
        let (day, reconciliation, revision) =
            refresh_projection(conn, branch_id, employee, workday)?;
        assemble_view_on(
            conn,
            branch_id,
            employee,
            day,
            &reconciliation,
            revision,
            false,
            access,
        )
    })
}

/// Reconciles after an accepted punch so breaks clear the active task and
/// clock-out finalizes confirmed allocations for Project. Attendance succeeds
/// even when this downstream write fails.
pub fn sync_after_punch(
    branch_id: Uuid,
    employee_id: Uuid,
    workday: NaiveDate,
) -> Result<(), String> {
    if branch_id.is_nil() || employee_id.is_nil() {
        return Ok(());
    }
    with_locked_worker(branch_id, employee_id, |conn| {
        refresh_projection(conn, branch_id, employee_id, Some(workday)).map(|_| ())
    })
    .map_err(|error| error.message)
}

impl From<diesel::result::Error> for AllocationError {
    fn from(error: diesel::result::Error) -> Self {
        Self::internal("allocation transaction", error)
    }
}

// Callers hold the local worker guard. Serialize gateways before reading
// source events, keeping the same connection through the projection writes.
pub(crate) fn with_locked_worker<T>(
    branch_id: Uuid,
    employee_id: Uuid,
    run: impl FnOnce(&mut diesel::PgConnection) -> Result<T, AllocationError>,
) -> Result<T, AllocationError> {
    let mut conn = connect()?;
    crate::storage::ensure_schema_sync_conn(&mut conn)?;
    conn.transaction(|conn| {
        allocation_sync::lock_worker_on(conn, branch_id, employee_id)
            .map_err(|error| db_error("worker lock", error))?;
        run(conn)
    })
}

fn refresh_projection(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    employee_id: Uuid,
    workday: Option<NaiveDate>,
) -> Result<(NaiveDate, AllocationReconciliation, u64), AllocationError> {
    let now = Utc::now();
    let workday = match workday {
        Some(day) => day,
        None => reconcile::workday_date_for_on(conn, branch_id, employee_id, now)
            .map_err(|error| db_error("workday date", error))?,
    };
    let punches = load_punches_on(conn, branch_id, employee_id, workday)?;
    let attributions =
        attribution_store::load_attributions_on(conn, branch_id, employee_id, workday)
            .map_err(|error| db_error("load attributions", error))?;
    let revision = allocation_sync::workday_revision_on(conn, branch_id, employee_id, workday)
        .map_err(|error| db_error("workday revision", error))?;
    let reconciliation = reconcile_task_allocations(&AllocationReconcileInput {
        branch_id,
        employee_id,
        workday,
        now,
        revision,
        punches: &punches,
        attributions: &attributions,
    });
    let stored =
        allocation_sync::sync_on_connection(conn, branch_id, employee_id, workday, &reconciliation)
            .map_err(|error| db_error("sync allocations", error))?;
    Ok((workday, reconciliation, stored))
}
