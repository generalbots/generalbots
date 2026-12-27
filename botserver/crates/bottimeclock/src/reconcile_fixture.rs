//! Deterministic, reusable fixtures for #4531 reconciliation tests.
//!
//! Every id is a UUID v5 derived from the branch and a stable logical key, so
//! replaying a fixture never creates a different scenario.

use botclock::punch::PunchKind;
use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

use crate::allocation_reconcile::TaskAttributionEvent;
use crate::employee_identity::{EmployeeIdentityLink, EmployeeRelation};
use crate::fixture::timeclock_row_id;
use crate::workday_reconcile::SourcePunch;

/// Stable fixture id scoped to a branch.
pub fn reconcile_fixture_id(branch_id: Uuid, key: &str) -> Uuid {
    timeclock_row_id(branch_id, &format!("reconcile:{key}"))
}

fn at(date: NaiveDate, hour: u32, minute: u32, second: u32) -> Option<DateTime<Utc>> {
    date.and_hms_opt(hour, minute, second)
        .map(|naive| naive.and_utc())
}

fn date(year: i32, month: u32, day: u32) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(year, month, day)
}

/// Shared scope for one branch, one employee and two tasks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReconcileScope {
    pub branch_id: Uuid,
    pub user_id: Uuid,
    pub employee_id: Uuid,
    pub task_a: Uuid,
    pub task_b: Uuid,
}

impl ReconcileScope {
    pub fn new(branch_id: Uuid, user_id: Uuid, employee_id: Uuid, task_a: Uuid, task_b: Uuid) -> Self {
        Self {
            branch_id,
            user_id,
            employee_id,
            task_a,
            task_b,
        }
    }

    pub fn punch_id(&self, key: &str) -> Uuid {
        reconcile_fixture_id(self.branch_id, key)
    }

    pub fn task_event_id(&self, key: &str) -> Uuid {
        reconcile_fixture_id(self.branch_id, key)
    }

    pub fn identity_link(&self) -> EmployeeIdentityLink {
        EmployeeIdentityLink {
            id: reconcile_fixture_id(self.branch_id, "identity-link"),
            branch_id: self.branch_id,
            employee_id: self.employee_id,
            user_id: self.user_id,
            relation: EmployeeRelation::SelfAccount,
            active: true,
        }
    }
}

/// Punches, attribution events and now for one reference-day scenario.
#[derive(Debug, Clone)]
pub struct ReconcileDayFixture {
    pub workday: NaiveDate,
    pub now: DateTime<Utc>,
    pub punches: Vec<SourcePunch>,
    pub attributions: Vec<TaskAttributionEvent>,
}

fn punch(
    scope: &ReconcileScope,
    key: &str,
    kind: PunchKind,
    when: DateTime<Utc>,
) -> SourcePunch {
    SourcePunch::new(
        scope.branch_id,
        scope.employee_id,
        scope.punch_id(key),
        kind,
        when,
    )
}

/// 09:00-17:00 with a 12:00-13:00 break, a task switch at 11:00 and an
/// explicit resume at 13:15. Worked = 420m; A = 335m, B = 60m, unallocated = 25m.
pub fn reference_day(scope: &ReconcileScope) -> Option<ReconcileDayFixture> {
    let workday = date(2026, 12, 15)?;
    let punches = vec![
        punch(scope, "ref-in", PunchKind::In, at(workday, 9, 0, 0)?),
        punch(
            scope,
            "ref-break-start",
            PunchKind::BreakStart,
            at(workday, 12, 0, 0)?,
        ),
        punch(
            scope,
            "ref-break-end",
            PunchKind::BreakEnd,
            at(workday, 13, 0, 0)?,
        ),
        punch(scope, "ref-out", PunchKind::Out, at(workday, 17, 0, 0)?),
    ];
    let attributions = vec![
        TaskAttributionEvent::assign(
            scope.branch_id,
            scope.employee_id,
            workday,
            scope.task_event_id("ref-assign-a"),
            scope.task_a,
            at(workday, 9, 10, 0)?,
        ),
        TaskAttributionEvent::assign(
            scope.branch_id,
            scope.employee_id,
            workday,
            scope.task_event_id("ref-switch-b"),
            scope.task_b,
            at(workday, 11, 0, 0)?,
        ),
        TaskAttributionEvent::assign(
            scope.branch_id,
            scope.employee_id,
            workday,
            scope.task_event_id("ref-resume-a"),
            scope.task_a,
            at(workday, 13, 15, 0)?,
        ),
    ];
    Some(ReconcileDayFixture {
        workday,
        now: at(workday, 17, 30, 0)?,
        punches,
        attributions,
    })
}

/// #4530 reference day: 08:00-17:00 with 08:00-11:00 A, 11:00-12:00 B,
/// 12:00-13:00 break and 13:00-17:00 A. With `unassigned_tail`, A stops at
/// 16:30 so 30 worked minutes stay unallocated. Worked = 480m, break = 60m.
pub fn epic_reference_day(
    scope: &ReconcileScope,
    unassigned_tail: bool,
) -> Option<ReconcileDayFixture> {
    let workday = date(2026, 12, 14)?;
    let punches = vec![
        punch(scope, "epic-in", PunchKind::In, at(workday, 8, 0, 0)?),
        punch(
            scope,
            "epic-break-start",
            PunchKind::BreakStart,
            at(workday, 12, 0, 0)?,
        ),
        punch(
            scope,
            "epic-break-end",
            PunchKind::BreakEnd,
            at(workday, 13, 0, 0)?,
        ),
        punch(scope, "epic-out", PunchKind::Out, at(workday, 17, 0, 0)?),
    ];
    let mut attributions = vec![
        TaskAttributionEvent::assign(
            scope.branch_id,
            scope.employee_id,
            workday,
            scope.task_event_id("epic-assign-a-morning"),
            scope.task_a,
            at(workday, 8, 0, 0)?,
        ),
        TaskAttributionEvent::assign(
            scope.branch_id,
            scope.employee_id,
            workday,
            scope.task_event_id("epic-switch-b"),
            scope.task_b,
            at(workday, 11, 0, 0)?,
        ),
        TaskAttributionEvent::assign(
            scope.branch_id,
            scope.employee_id,
            workday,
            scope.task_event_id("epic-resume-a"),
            scope.task_a,
            at(workday, 13, 0, 0)?,
        ),
    ];
    if unassigned_tail {
        attributions.push(TaskAttributionEvent::clear(
            scope.branch_id,
            scope.employee_id,
            workday,
            scope.task_event_id("epic-stop-a"),
            at(workday, 16, 30, 0)?,
        ));
    }
    Some(ReconcileDayFixture {
        workday,
        now: at(workday, 17, 30, 0)?,
        punches,
        attributions,
    })
}

/// Same reference punches with no task choice: zero allocations.
pub fn zero_allocation_day(scope: &ReconcileScope) -> Option<ReconcileDayFixture> {
    let mut fixture = reference_day(scope)?;
    fixture.attributions.clear();
    Some(fixture)
}

/// Open shift 09:00-now 11:30 with task A chosen at 09:30.
pub fn open_shift_day(scope: &ReconcileScope) -> Option<ReconcileDayFixture> {
    let workday = date(2026, 12, 16)?;
    let punches = vec![punch(scope, "open-in", PunchKind::In, at(workday, 9, 0, 0)?)];
    let attributions = vec![TaskAttributionEvent::assign(
        scope.branch_id,
        scope.employee_id,
        workday,
        scope.task_event_id("open-assign-a"),
        scope.task_a,
        at(workday, 9, 30, 0)?,
    )];
    Some(ReconcileDayFixture {
        workday,
        now: at(workday, 11, 30, 0)?,
        punches,
        attributions,
    })
}

/// 22:00-06:00 overnight shift with a 00:00-00:30 break across midnight.
pub fn overnight_day(scope: &ReconcileScope) -> Option<ReconcileDayFixture> {
    let workday = date(2026, 12, 17)?;
    let next = date(2026, 12, 18)?;
    let punches = vec![
        punch(scope, "night-in", PunchKind::In, at(workday, 22, 0, 0)?),
        punch(
            scope,
            "night-break-start",
            PunchKind::BreakStart,
            at(next, 0, 0, 0)?,
        ),
        punch(
            scope,
            "night-break-end",
            PunchKind::BreakEnd,
            at(next, 0, 30, 0)?,
        ),
        punch(scope, "night-out", PunchKind::Out, at(next, 6, 0, 0)?),
    ];
    let attributions = vec![
        TaskAttributionEvent::assign(
            scope.branch_id,
            scope.employee_id,
            workday,
            scope.task_event_id("night-assign-a"),
            scope.task_a,
            at(workday, 22, 0, 0)?,
        ),
        TaskAttributionEvent::assign(
            scope.branch_id,
            scope.employee_id,
            workday,
            scope.task_event_id("night-resume-a"),
            scope.task_a,
            at(next, 0, 30, 0)?,
        ),
    ];
    Some(ReconcileDayFixture {
        workday,
        now: at(next, 6, 30, 0)?,
        punches,
        attributions,
    })
}

/// Short adjacent segments across the 2026-03-29 timezone-transition date.
/// Work is 50s + 45s = 95s total (one whole minute); per-segment truncation
/// would wrongly report zero.
pub fn short_segments_across_transition(scope: &ReconcileScope) -> Option<ReconcileDayFixture> {
    let workday = date(2026, 3, 29)?;
    let punches = vec![
        punch(scope, "short-in", PunchKind::In, at(workday, 1, 0, 0)?),
        punch(
            scope,
            "short-break-start",
            PunchKind::BreakStart,
            at(workday, 1, 0, 50)?,
        ),
        punch(
            scope,
            "short-break-end",
            PunchKind::BreakEnd,
            at(workday, 1, 0, 55)?,
        ),
        punch(scope, "short-out", PunchKind::Out, at(workday, 1, 1, 40)?),
    ];
    let attributions = vec![
        TaskAttributionEvent::assign(
            scope.branch_id,
            scope.employee_id,
            workday,
            scope.task_event_id("short-assign-a"),
            scope.task_a,
            at(workday, 1, 0, 0)?,
        ),
        TaskAttributionEvent::assign(
            scope.branch_id,
            scope.employee_id,
            workday,
            scope.task_event_id("short-resume-a"),
            scope.task_a,
            at(workday, 1, 0, 55)?,
        ),
    ];
    Some(ReconcileDayFixture {
        workday,
        now: at(workday, 1, 30, 0)?,
        punches,
        attributions,
    })
}
