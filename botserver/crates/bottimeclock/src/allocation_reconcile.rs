//! Pure task-allocation reconciliation for Timeclock (#4531).
//!
//! Task switches are replayed in a deterministic order against the accepted
//! workday intervals. A switch closes the previous allocation and opens the
//! next at the same instant; breaks and clock-outs clear the active task.
//! Allocations are bounded by actual worked intervals, are half-open, and
//! retain exact seconds until the final whole-minute conversion.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

use crate::allocation::{AllocationStatus, TimeclockAllocation};
use crate::workday_reconcile::{reconcile_workday, AcceptedInterval, WorkdayReconciliation};

pub use crate::allocation_reconcile_types::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActionKind {
    Assign(Uuid),
    Clear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Action {
    at: DateTime<Utc>,
    rank: u8,
    source_event_id: Uuid,
    order: usize,
    kind: ActionKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RawSpan {
    task_id: Uuid,
    start: DateTime<Utc>,
    end: Option<DateTime<Utc>>,
    start_event_id: Uuid,
    end_event_id: Option<Uuid>,
}

fn whole_minutes(seconds: i64) -> u32 {
    let minutes = seconds.max(0) / 60;
    if minutes > u32::MAX as i64 {
        u32::MAX
    } else {
        minutes as u32
    }
}

fn scoped_attributions<'a>(
    input: &AllocationReconcileInput<'_>,
    attributions: &'a [TaskAttributionEvent],
) -> Vec<&'a TaskAttributionEvent> {
    let mut seen: HashSet<Uuid> = HashSet::new();
    let mut events: Vec<&TaskAttributionEvent> = Vec::new();
    for event in attributions {
        if event.branch_id != input.branch_id
            || event.employee_id != input.employee_id
            || event.workday != input.workday
            || event.source_event_id.is_nil()
            || event.task_id == Some(Uuid::nil())
        {
            continue;
        }
        // Retried switches keep the original outcome: the first accepted
        // source event wins and the replay is ignored.
        if seen.insert(event.source_event_id) {
            events.push(event);
        }
    }
    events
}

fn build_actions(
    work: &WorkdayReconciliation,
    attributions: &[&TaskAttributionEvent],
) -> Vec<Action> {
    let mut actions: Vec<Action> = Vec::new();
    for (order, event) in attributions.iter().enumerate() {
        // A correction can move a previously accepted pick into a break.
        // It must not implicitly restart the task in the next interval.
        if event.task_id.is_some()
            && !work.working.iter().any(|interval| {
                interval.contains(event.at, work.reconciled_at)
                    || (interval.open && event.at == work.reconciled_at && event.at >= interval.start)
            })
        {
            continue;
        }
        let kind = match event.task_id {
            Some(task_id) => ActionKind::Assign(task_id),
            None => ActionKind::Clear,
        };
        actions.push(Action {
            at: event.at,
            rank: 0,
            source_event_id: event.source_event_id,
            order,
            kind,
        });
    }
    // Breaks and clock-outs end any active allocation at the accepted punch.
    for (order, event) in work.events.iter().enumerate() {
        if matches!(
            event.kind,
            botclock::punch::PunchKind::BreakStart | botclock::punch::PunchKind::Out
        ) {
            actions.push(Action {
                at: event.at,
                rank: 1,
                source_event_id: event.source_event_id,
                order: attributions.len() + order,
                kind: ActionKind::Clear,
            });
        }
    }
    actions.sort_by(|left, right| {
        left.at
            .cmp(&right.at)
            .then(left.rank.cmp(&right.rank))
            .then(left.source_event_id.cmp(&right.source_event_id))
            .then(left.order.cmp(&right.order))
    });
    actions
}

fn replay_spans(actions: &[Action]) -> Vec<RawSpan> {
    let mut spans: Vec<RawSpan> = Vec::new();
    let mut active_task: Option<Uuid> = None;
    let mut active_start: Option<DateTime<Utc>> = None;
    let mut active_event: Option<Uuid> = None;

    let close_active = |spans: &mut Vec<RawSpan>,
                        task: Uuid,
                        start: Option<DateTime<Utc>>,
                        start_event: Option<Uuid>,
                        at: DateTime<Utc>,
                        end_event: Uuid| {
        if let (Some(start), Some(start_event)) = (start, start_event) {
            if at > start {
                spans.push(RawSpan {
                    task_id: task,
                    start,
                    end: Some(at),
                    start_event_id: start_event,
                    end_event_id: Some(end_event),
                });
            }
        }
    };

    for action in actions {
        match action.kind {
            ActionKind::Assign(task_id) => {
                if active_task == Some(task_id) {
                    continue;
                }
                if let Some(previous) = active_task.take() {
                    close_active(
                        &mut spans,
                        previous,
                        active_start.take(),
                        active_event.take(),
                        action.at,
                        action.source_event_id,
                    );
                }
                active_task = Some(task_id);
                active_start = Some(action.at);
                active_event = Some(action.source_event_id);
            }
            ActionKind::Clear => {
                if let Some(previous) = active_task.take() {
                    close_active(
                        &mut spans,
                        previous,
                        active_start.take(),
                        active_event.take(),
                        action.at,
                        action.source_event_id,
                    );
                }
            }
        }
    }

    if let Some(task_id) = active_task {
        if let (Some(start), Some(start_event)) = (active_start, active_event) {
            spans.push(RawSpan {
                task_id,
                start,
                end: None,
                start_event_id: start_event,
                end_event_id: None,
            });
        }
    }
    spans
}

fn intersect_span(
    span: &RawSpan,
    interval: &AcceptedInterval,
    now: DateTime<Utc>,
    segments: &mut Vec<AllocationSegment>,
) {
    let interval_end = interval.effective_end(now);
    let start = if span.start > interval.start {
        span.start
    } else {
        interval.start
    };
    let (end, end_event_id, open) = match (span.end, interval.open) {
        (Some(span_end), _) => {
            let clipped = if span_end < interval_end {
                span_end
            } else {
                interval_end
            };
            if clipped <= start {
                return;
            }
            let end_event = if interval_end <= span_end {
                interval.end_event_id
            } else {
                span.end_event_id
            };
            (Some(clipped), end_event, false)
        }
        (None, false) => {
            if interval_end <= start {
                return;
            }
            (Some(interval_end), interval.end_event_id, false)
        }
        (None, true) => {
            // A just-accepted switch is already active at now, with zero elapsed time.
            if start > now {
                return;
            }
            (None, None, true)
        }
    };
    let exact_end = match end {
        Some(value) => value,
        None => now,
    };
    let exact_seconds = (exact_end - start).num_seconds().max(0);
    segments.push(AllocationSegment {
        task_id: span.task_id,
        workday: interval.workday,
        start,
        end,
        open,
        start_event_id: span.start_event_id,
        end_event_id: end_event_id.or(span.end_event_id),
        work_start_event_id: interval.start_event_id,
        work_end_event_id: interval.end_event_id,
        exact_seconds,
    });
}

/// Reconciles accepted punches and task attribution events into bounded,
/// non-overlapping allocations and unallocated time for one workday.
pub fn reconcile_task_allocations(input: &AllocationReconcileInput<'_>) -> AllocationReconciliation {
    let work = reconcile_workday(
        input.branch_id,
        input.employee_id,
        input.workday,
        input.punches,
        input.now,
    );
    let attributions = scoped_attributions(input, input.attributions);
    let actions = build_actions(&work, &attributions);
    let spans = replay_spans(&actions);

    let mut segments: Vec<AllocationSegment> = Vec::new();
    for span in &spans {
        for interval in &work.working {
            intersect_span(span, interval, input.now, &mut segments);
        }
    }
    segments.sort_by(|left, right| {
        left.start
            .cmp(&right.start)
            .then(left.end.cmp(&right.end))
            .then(left.task_id.cmp(&right.task_id))
    });

    let mut grouped: BTreeMap<Uuid, Vec<&AllocationSegment>> = BTreeMap::new();
    for segment in &segments {
        grouped.entry(segment.task_id).or_default().push(segment);
    }
    let mut allocations: Vec<ReconciledAllocation> = Vec::with_capacity(grouped.len());
    let mut allocated = chrono::Duration::zero();
    for (task_id, task_segments) in grouped {
        let duration: chrono::Duration = task_segments
            .iter()
            .map(|item| item.effective_end(input.now) - item.start)
            .sum();
        allocated += duration;
        let exact_seconds = duration.num_seconds();
        let mut sources: BTreeSet<Uuid> = BTreeSet::new();
        for segment in &task_segments {
            sources.insert(segment.start_event_id);
            if let Some(event_id) = segment.end_event_id {
                sources.insert(event_id);
            }
            sources.insert(segment.work_start_event_id);
            if let Some(event_id) = segment.work_end_event_id {
                sources.insert(event_id);
            }
        }
        allocations.push(ReconciledAllocation {
            task_id,
            employee_id: input.employee_id,
            workday: input.workday,
            exact_seconds,
            minutes: whole_minutes(exact_seconds),
            status: if work.open {
                AllocationStatus::OpenShift
            } else {
                AllocationStatus::Confirmed
            },
            revision: input.revision.max(1),
            provisional: work.open,
            source_event_ids: sources.into_iter().collect(),
        });
    }

    let worked = crate::workday_reconcile::elapsed(&work.working, input.now);
    let unallocated_seconds = (worked - allocated).num_seconds().max(0);

    AllocationReconciliation {
        branch_id: input.branch_id,
        employee_id: input.employee_id,
        workday: input.workday,
        reconciled_at: input.now,
        revision: input.revision.max(1),
        worked_minutes: work.worked_minutes,
        break_seconds: work.total_break_seconds,
        break_minutes: work.break_minutes,
        open: work.open,
        work,
        segments,
        allocations,
        unallocated_seconds,
        unallocated_minutes: whole_minutes(unallocated_seconds),
    }
}

/// Every segment produced while downstream writes are unavailable is exposed
/// as pending reconciliation keyed by its stable source event id.
pub fn pending_for_downstream(reconciliation: &AllocationReconciliation) -> Vec<PendingReconciliation> {
    reconciliation
        .segments
        .iter()
        .map(|segment| PendingReconciliation {
            source_event_id: segment.start_event_id,
            task_id: segment.task_id,
            employee_id: reconciliation.employee_id,
            workday: reconciliation.workday,
            revision: reconciliation.revision,
            exact_seconds: segment.exact_seconds_at(reconciliation.reconciled_at),
            reason: PendingReason::DownstreamUnavailable,
        })
        .collect()
}

/// Recovers one pending reconciliation from its source id.
pub fn recover_pending<'a>(
    pending: &'a [PendingReconciliation],
    source_event_id: Uuid,
) -> Option<&'a PendingReconciliation> {
    pending
        .iter()
        .find(|item| item.source_event_id == source_event_id)
}

/// Reconciles and either publishes or exposes pending work when the downstream
/// store is unavailable. Attendance totals are retained in both cases.
pub fn reconcile_with_downstream(
    input: &AllocationReconcileInput<'_>,
    downstream_available: bool,
) -> AllocationOutcome {
    let reconciliation = reconcile_task_allocations(input);
    if downstream_available {
        AllocationOutcome {
            reconciliation,
            pending: Vec::new(),
            applied: true,
        }
    } else {
        let pending = pending_for_downstream(&reconciliation);
        AllocationOutcome {
            reconciliation,
            pending,
            applied: false,
        }
    }
}

/// Computes the next revision for one task/employee/workday from stored rows.
pub fn next_allocation_revision(
    existing: &[TimeclockAllocation],
    branch_id: Uuid,
    employee_id: Uuid,
    workday: NaiveDate,
    task_id: Uuid,
) -> u64 {
    existing
        .iter()
        .filter(|row| {
            row.branch_id == branch_id
                && row.employee_id == employee_id
                && row.workday == workday
                && row.source_task_id == task_id
        })
        .map(|row| row.revision)
        .max()
        .unwrap_or(0)
        .saturating_add(1)
        .max(1)
}
