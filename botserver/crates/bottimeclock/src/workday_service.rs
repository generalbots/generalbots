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
    load_task_info, parse_user, resolve_explicit_access, resolve_self_employee,
};
use crate::workday_queries::{stale_error, task_unavailable_error};
use crate::workday_view::{AllocationError, TaskAllocationOutcome, TaskAllocationRequest};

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
    // A stop changes another worker's allocation just as a switch would.
    if !access.can_allocate {
        return Err(access_error(&access));
    }
    if let Some(task_id) = requested_task {
        let info = load_task_info(&mut conn, branch_id, task_id)?;
        authorize_start(&access, info.as_ref())?;
    }

    drop(conn);
    let _worker = crate::worker_lock::acquire(branch_id, employee_id);
    crate::workday_queries::with_locked_worker(branch_id, employee_id, |conn| {
        let now = Utc::now();
        let current_day = reconcile::workday_date_for_on(conn, branch_id, employee_id, now)
            .map_err(|error| db_error("allocation transaction", error))?;
        if let Some(day) = request.workday {
            if day != current_day {
                return Err(stale_error());
            }
        }
        let punches =
            crate::workday_queries::load_punches_on(conn, branch_id, employee_id, current_day)?;
        let mut attributions =
            attribution_store::load_attributions_on(conn, branch_id, employee_id, current_day)
                .map_err(|error| db_error("allocation transaction", error))?;
        let current_revision =
            allocation_sync::workday_revision_on(conn, branch_id, employee_id, current_day)
                .map_err(|error| db_error("allocation transaction", error))?;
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

        let replay = request
            .source_event_id
            .filter(|id| !id.is_nil())
            .and_then(|id| {
                attributions
                    .iter()
                    .find(|event| event.source_event_id == id)
            });
        if let Some(existing) = replay {
            if existing.task_id != requested_task {
                return Err(AllocationError::new(
                    StatusCode::CONFLICT,
                    "idempotency_conflict",
                    "timeclock-allocation-conflict",
                    "This task update conflicts with an earlier request. Refresh and try again.",
                ));
            }
        } else if requested_task.is_some() {
            if let Some(error) = gate_error(&pre.work) {
                return Err(error);
            }
        }
        if replay.is_some() || previous_task_id == requested_task {
            let pending = crate::workday_queries::unsynced_flag_on(
                conn,
                branch_id,
                employee_id,
                current_day,
                &pre,
            );
            let view = crate::workday_queries::assemble_view_on(
                conn,
                branch_id,
                employee_id,
                current_day,
                &pre,
                current_revision,
                pending,
                access,
            )?;
            return Ok(TaskAllocationOutcome {
                previous_task_id,
                current_task: view.running_task.clone(),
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
        let inserted = attribution_store::insert_attribution_on(conn, &event, Some(user))
            .map_err(|error| db_error("allocation transaction", error))?;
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
        let (revision, pending) = match allocation_sync::sync_on_connection(
            conn,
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
        let view = crate::workday_queries::assemble_view_on(
            conn,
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
    })
}
