//! Pure workday reconciliation for task allocation (#4531).
//!
//! Reads the accepted punch log once and exposes half-open working and break
//! intervals with stable source event ids, the workday date and open state.
//! Exact seconds are kept through aggregation; the whole-minute convention
//! (`seconds / 60`) is applied once at the end.

use std::collections::HashSet;

use botclock::punch::PunchKind;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// One accepted punch as persisted in the event log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourcePunch {
    pub branch_id: Uuid,
    pub employee_id: Uuid,
    pub source_event_id: Uuid,
    pub kind: PunchKind,
    pub at: DateTime<Utc>,
}

impl SourcePunch {
    pub fn new(
        branch_id: Uuid,
        employee_id: Uuid,
        source_event_id: Uuid,
        kind: PunchKind,
        at: DateTime<Utc>,
    ) -> Self {
        Self {
            branch_id,
            employee_id,
            source_event_id,
            kind,
            at,
        }
    }
}

/// Kind of reconciled interval.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcceptedIntervalKind {
    Work,
    Break,
}

/// A half-open `[start, end)` working or break interval. An open interval has
/// no end yet; its duration is bounded by the reconciliation time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcceptedInterval {
    pub kind: AcceptedIntervalKind,
    pub workday: NaiveDate,
    pub start: DateTime<Utc>,
    pub end: Option<DateTime<Utc>>,
    pub start_event_id: Uuid,
    pub end_event_id: Option<Uuid>,
    pub open: bool,
}

impl AcceptedInterval {
    /// End used for duration and range checks. Open intervals stop at `now`.
    pub fn effective_end(&self, now: DateTime<Utc>) -> DateTime<Utc> {
        match self.end {
            Some(end) => end,
            None => {
                if now > self.start {
                    now
                } else {
                    self.start
                }
            }
        }
    }

    /// Exact elapsed seconds, never negative.
    pub fn exact_seconds(&self, now: DateTime<Utc>) -> i64 {
        (self.effective_end(now) - self.start).num_seconds().max(0)
    }

    /// Half-open membership: the start is included and the end is excluded so
    /// adjacent intervals share a boundary without overlapping.
    pub fn contains(&self, instant: DateTime<Utc>, now: DateTime<Utc>) -> bool {
        instant >= self.start && instant < self.effective_end(now)
    }

    /// True when the interval has no positive width at `now`.
    pub fn is_empty_at(&self, now: DateTime<Utc>) -> bool {
        self.effective_end(now) <= self.start
    }
}

/// Stable reference to one accepted source event used by a workday.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceEventRef {
    pub source_event_id: Uuid,
    pub kind: PunchKind,
    pub at: DateTime<Utc>,
}

/// Reconciled view of one employee's workday.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkdayReconciliation {
    pub branch_id: Uuid,
    pub employee_id: Uuid,
    pub workday: NaiveDate,
    pub reconciled_at: DateTime<Utc>,
    pub working: Vec<AcceptedInterval>,
    pub breaks: Vec<AcceptedInterval>,
    pub events: Vec<SourceEventRef>,
    pub total_work_seconds: i64,
    pub total_break_seconds: i64,
    pub worked_minutes: i64,
    pub break_minutes: i64,
    /// True when an interval is still open; time is provisional until closed.
    pub open: bool,
}

impl WorkdayReconciliation {
    /// True while the employee is on the clock (working or on an open break).
    pub fn is_provisional(&self) -> bool {
        self.open
    }
}

fn dedup_events(punches: &[SourcePunch]) -> Vec<SourcePunch> {
    let mut seen: HashSet<Uuid> = HashSet::new();
    let mut events: Vec<SourcePunch> = Vec::with_capacity(punches.len());
    for punch in punches {
        // A retried submission carries the original source event id; keep the
        // first accepted occurrence and ignore the replay.
        if seen.insert(punch.source_event_id) {
            events.push(punch.clone());
        }
    }
    events
}

fn run_contains_in(run: &[SourcePunch]) -> bool {
    run.first().map(|event| event.kind == PunchKind::In).unwrap_or(false)
}

/// Splits chronological punches into runs. An `In` opens a run and its `Out`
/// closes it; breaks stay inside the run so an overnight run is never split.
fn split_runs(mut events: Vec<SourcePunch>) -> Vec<Vec<SourcePunch>> {
    events.sort_by_key(|event| event.at);
    let mut runs: Vec<Vec<SourcePunch>> = Vec::new();
    let mut current: Option<Vec<SourcePunch>> = None;
    for event in events {
        if event.kind == PunchKind::In {
            if let Some(run) = current.take() {
                runs.push(run);
            }
            current = Some(vec![event]);
            continue;
        }
        let mut run = current.take().unwrap_or_default();
        run.push(event.clone());
        if event.kind == PunchKind::Out {
            runs.push(run);
        } else {
            current = Some(run);
        }
    }
    if let Some(run) = current.take() {
        runs.push(run);
    }
    runs
}

fn push_closed(
    target: &mut Vec<AcceptedInterval>,
    kind: AcceptedIntervalKind,
    workday: NaiveDate,
    start: DateTime<Utc>,
    start_event_id: Uuid,
    end: DateTime<Utc>,
    end_event_id: Uuid,
) {
    if end <= start {
        return;
    }
    target.push(AcceptedInterval {
        kind,
        workday,
        start,
        end: Some(end),
        start_event_id,
        end_event_id: Some(end_event_id),
        open: false,
    });
}

fn push_open(
    target: &mut Vec<AcceptedInterval>,
    kind: AcceptedIntervalKind,
    workday: NaiveDate,
    start: DateTime<Utc>,
    start_event_id: Uuid,
) {
    target.push(AcceptedInterval {
        kind,
        workday,
        start,
        end: None,
        start_event_id,
        end_event_id: None,
        open: true,
    });
}

/// Resolves the workday of `now` from accepted punches, keeping an overnight
/// shift on its starting day after midnight.
pub fn workday_date_for_punches(
    punches: &[SourcePunch],
    branch_id: Uuid,
    employee_id: Uuid,
    now: DateTime<Utc>,
) -> NaiveDate {
    let filtered: Vec<SourcePunch> = dedup_events(punches)
        .into_iter()
        .filter(|punch| punch.branch_id == branch_id && punch.employee_id == employee_id)
        .collect();
    let day_punches: Vec<botclock::workday::WorkdayPunch> = filtered
        .iter()
        .map(|punch| botclock::workday::WorkdayPunch::new(punch.kind, punch.at))
        .collect();
    botclock::workday::workday_date(&day_punches, now)
}

/// Reconciles accepted punches into half-open working and break intervals.
pub fn reconcile_workday(
    branch_id: Uuid,
    employee_id: Uuid,
    workday: NaiveDate,
    punches: &[SourcePunch],
    now: DateTime<Utc>,
) -> WorkdayReconciliation {
    let scoped: Vec<SourcePunch> = dedup_events(punches)
        .into_iter()
        .filter(|punch| punch.branch_id == branch_id && punch.employee_id == employee_id)
        .collect();
    let mut accepted_events: Vec<SourceEventRef> = Vec::new();
    let mut working: Vec<AcceptedInterval> = Vec::new();
    let mut breaks: Vec<AcceptedInterval> = Vec::new();

    for run in split_runs(scoped) {
        if !run_contains_in(&run) {
            continue;
        }
        let starts_on_day = run
            .first()
            .map(|event| event.at.date_naive() == workday)
            .unwrap_or(false);
        if !starts_on_day {
            continue;
        }
        for event in &run {
            accepted_events.push(SourceEventRef {
                source_event_id: event.source_event_id,
                kind: event.kind,
                at: event.at,
            });
        }
        let mut work_start: Option<(DateTime<Utc>, Uuid)> = None;
        let mut break_start: Option<(DateTime<Utc>, Uuid)> = None;
        for event in run {
            match event.kind {
                PunchKind::In => {
                    if work_start.is_none() && break_start.is_none() {
                        work_start = Some((event.at, event.source_event_id));
                    }
                }
                PunchKind::BreakStart => {
                    if let Some((start, start_id)) = work_start.take() {
                        push_closed(
                            &mut working,
                            AcceptedIntervalKind::Work,
                            workday,
                            start,
                            start_id,
                            event.at,
                            event.source_event_id,
                        );
                    }
                    if break_start.is_none() {
                        break_start = Some((event.at, event.source_event_id));
                    }
                }
                PunchKind::BreakEnd => {
                    if let Some((start, start_id)) = break_start.take() {
                        push_closed(
                            &mut breaks,
                            AcceptedIntervalKind::Break,
                            workday,
                            start,
                            start_id,
                            event.at,
                            event.source_event_id,
                        );
                    }
                    if work_start.is_none() {
                        work_start = Some((event.at, event.source_event_id));
                    }
                }
                PunchKind::Out => {
                    if let Some((start, start_id)) = work_start.take() {
                        push_closed(
                            &mut working,
                            AcceptedIntervalKind::Work,
                            workday,
                            start,
                            start_id,
                            event.at,
                            event.source_event_id,
                        );
                    }
                    if let Some((start, start_id)) = break_start.take() {
                        push_closed(
                            &mut breaks,
                            AcceptedIntervalKind::Break,
                            workday,
                            start,
                            start_id,
                            event.at,
                            event.source_event_id,
                        );
                    }
                }
            }
        }
        if let Some((start, start_id)) = work_start {
            push_open(
                &mut working,
                AcceptedIntervalKind::Work,
                workday,
                start,
                start_id,
            );
        }
        if let Some((start, start_id)) = break_start {
            push_open(
                &mut breaks,
                AcceptedIntervalKind::Break,
                workday,
                start,
                start_id,
            );
        }
    }

    let total_work_seconds: i64 = working.iter().map(|item| item.exact_seconds(now)).sum();
    let total_break_seconds: i64 = breaks.iter().map(|item| item.exact_seconds(now)).sum();
    let open = working.iter().any(|item| item.open) || breaks.iter().any(|item| item.open);

    WorkdayReconciliation {
        branch_id,
        employee_id,
        workday,
        reconciled_at: now,
        working,
        breaks,
        events: accepted_events,
        total_work_seconds,
        total_break_seconds,
        // Whole-minute convention applied once after exact aggregation.
        worked_minutes: total_work_seconds / 60,
        break_minutes: total_break_seconds / 60,
        open,
    }
}
