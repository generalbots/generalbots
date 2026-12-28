//! Start/switch/stop task allocation runtime (#4532).
//!
//! A task pick is recorded only inside an open working interval, never on a
//! break and never by clocking the worker in. Stopping clears the active task
//! without ending attendance. Replays keep the first accepted source event and
//! stale revisions are refused so open panes converge.

use axum::http::StatusCode;
use chrono::Utc;
use uuid::Uuid;

use crate::allocation_reconcile::{
    reconcile_task_allocations, AllocationReconcileInput, TaskAttributionEvent,
};
use crate::allocation_sync;
use crate::attribution_store;
use crate::employee_identity::AllocationUnavailable;
use crate::reconcile;
use crate::workday_access::{
    access_error, authorize_start, connect, db_error, error_from_unavailable, gate_error,
    has_any_active_link, load_task_info, parse_user, resolve_explicit_access,
    resolve_self_employee,
};
use crate::workday_queries::{
    assemble_view, load_punches, stale_error, task_unavailable_error, unsynced_flag,
};
use crate::workday_view::{
    AllocationError, TaskAllocationOutcome, TaskAllocationRequest,
};

pub use crate::workday_queries::{
    list_available_tasks, reconcile_workday_for_user, sync_after_punch, workday_view_for_user,
};

/// Starts, switches or stops the signed-in worker's task allocation.
pub fn set_task_allocation(
    branch_id: Uuid,
    user_id: Option<&str>,
    request: &TaskAllocationRequest,
) -> Result<TaskAllocationOutcome, AllocationError> {
    if branch_id.is_nil() {
        return Err(error_from_unavailable(AllocationUnavailable::MissingBranch));
    }
    let user = parse_user(user_id)?;
    let mut conn = connect()?;
    let (employee_id, access) = match request.employee_id {
        Some(employee) => {
            if employee.is_nil() {
                return Err(error_from_unavailable(AllocationUnavailable::CrossBranch));
            }
            let access = resolve_explicit_access(branch_id, &mut conn, user, employee)?;
            (employee, access)
        }
        None => match resolve_self_employee(branch_id, &mut conn, user)? {
            Some(value) => value,
            None => return Err(error_from_unavailable(AllocationUnavailable::Unlinked)),
        },
    };
    let requested_task = match request.task_id {
        Some(task_id) if task_id.is_nil() => return Err(task_unavailable_error()),
        other => other,
    };
    if let Some(task_id) = requested_task {
        if !access.can_allocate {
            return Err(access_error(&access));
        }
        let info = load_task_info(&mut conn, branch_id, task_id)?;
        authorize_start(&access, info.as_ref())?;
    } else if !access.can_allocate
        && !has_any_active_link(branch_id, &mut conn, user, employee_id)?
    {
        return Err(access_error(&access));
    }
    drop(conn);
    let _worker = crate::worker_lock::acquire(branch_id, employee_id);
    let now = Utc::now();
    let current_day = reconcile::workday_date_for(branch_id, employee_id, now)
        .map_err(|error| db_error("workday date", error))?;
    if let Some(day) = request.workday {
        if day != current_day {
            return Err(stale_error());
        }
    }
    let punches = load_punches(branch_id, employee_id, current_day)?;
    let mut attributions = attribution_store::load_attributions(branch_id, employee_id, current_day)
        .map_err(|error| db_error("load attributions", error))?;
    let current_revision = allocation_sync::workday_revision(branch_id, employee_id, current_day)
        .map_err(|error| db_error("workday revision", error))?;
    let pre = reconcile_task_allocations(&AllocationReconcileInput {
        branch_id,
        employee_id,
        workday: current_day,
        now,
        revision: current_revision,
        punches: &punches,
        attributions: &attributions,
    });
    let previous_task_id = pre
        .segments
        .iter()
        .find(|segment| segment.open)
        .map(|segment| segment.task_id);

    if let Some(source_id) = request.source_event_id.filter(|id| !id.is_nil()) {
        if let Some(existing) = attributions
            .iter()
            .find(|event| event.source_event_id == source_id)
        {
            if existing.task_id != requested_task {
                return Err(AllocationError::new(
                    StatusCode::CONFLICT,
                    "idempotency_conflict",
                    "timeclock-allocation-conflict",
                    "This task update conflicts with an earlier request. Refresh and try again.",
                ));
            }
            let pending = unsynced_flag(branch_id, employee_id, current_day, &pre);
            let view = assemble_view(
                branch_id,
                employee_id,
                current_day,
                &pre,
                current_revision,
                pending,
                access,
            )?;
            let current_task = view.running_task.clone();
            return Ok(TaskAllocationOutcome {
                previous_task_id: current_task.as_ref().map(|task| task.task_id),
                current_task,
                idempotent: true,
                changed: false,
                pending,
                workday: view,
            });
        }
    }

    if let Some(task_id) = requested_task {
        if let Some(error) = gate_error(&pre.work) {
            return Err(error);
        }
        if previous_task_id == Some(task_id) {
            let pending = unsynced_flag(branch_id, employee_id, current_day, &pre);
            let view = assemble_view(
                branch_id,
                employee_id,
                current_day,
                &pre,
                current_revision,
                pending,
                access,
            )?;
            let current_task = view.running_task.clone();
            return Ok(TaskAllocationOutcome {
                previous_task_id,
                current_task,
                idempotent: true,
                changed: false,
                pending,
                workday: view,
            });
        }
    } else if previous_task_id.is_none() {
        let pending = unsynced_flag(branch_id, employee_id, current_day, &pre);
        let view = assemble_view(
            branch_id,
            employee_id,
            current_day,
            &pre,
            current_revision,
            pending,
            access,
        )?;
        let current_task = view.running_task.clone();
        return Ok(TaskAllocationOutcome {
            previous_task_id: None,
            current_task,
            idempotent: true,
            changed: false,
            pending,
            workday: view,
        });
    }

    if let Some(expected) = request.expected_revision {
        if expected != current_revision {
            return Err(stale_error());
        }
    }
    let source_event_id = request
        .source_event_id
        .filter(|id| !id.is_nil())
        .unwrap_or_else(Uuid::new_v4);
    let event = match requested_task {
        Some(task_id) => TaskAttributionEvent::assign(
            branch_id,
            employee_id,
            current_day,
            source_event_id,
            task_id,
            now,
        ),
        None => TaskAttributionEvent::clear(
            branch_id,
            employee_id,
            current_day,
            source_event_id,
            now,
        ),
    };
    let inserted = attribution_store::insert_attribution(&event, Some(user))
        .map_err(|error| db_error("store attribution", error))?;
    if !inserted {
        return Err(AllocationError::new(
            StatusCode::CONFLICT,
            "idempotency_conflict",
            "timeclock-allocation-conflict",
            "This task update conflicts with an earlier request. Refresh and try again.",
        ));
    }
    attributions.push(event);
    let next_revision = current_revision.saturating_add(1).max(1);
    let after = reconcile_task_allocations(&AllocationReconcileInput {
        branch_id,
        employee_id,
        workday: current_day,
        now,
        revision: next_revision,
        punches: &punches,
        attributions: &attributions,
    });
    let (revision, pending) = match allocation_sync::sync_reconciled_allocations(
        branch_id,
        employee_id,
        current_day,
        &after,
    ) {
        Ok(revision) => (revision, false),
        Err((_, message)) => {
            log::warn!("timeclock allocation sync pending: {message}");
            (next_revision, true)
        }
    };
    let view = assemble_view(
        branch_id,
        employee_id,
        current_day,
        &after,
        revision,
        pending,
        access,
    )?;
    let current_task = view.running_task.clone();
    Ok(TaskAllocationOutcome {
        previous_task_id,
        current_task,
        idempotent: false,
        changed: true,
        pending,
        workday: view,
    })
}
