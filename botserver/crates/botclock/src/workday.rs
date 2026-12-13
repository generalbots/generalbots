//! Reconcile a day of punches into a workday timeline (#3534).
//!
//! The timeline is the single source of truth for the dashboard: it folds the
//! raw [`PunchKind`] sequence into worked/break minutes, keeps the open
//! interval live, and names the next punch that keeps the sequence valid.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::punch::PunchKind;

fn non_negative(delta: Duration) -> Duration {
    if delta < Duration::zero() {
        Duration::zero()
    } else {
        delta
    }
}

/// A punch placed on a workday timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkdayPunch {
    /// Kind of punch.
    pub kind: PunchKind,
    /// When the punch was recorded (UTC).
    pub at: DateTime<Utc>,
}

impl WorkdayPunch {
    /// Builds a punch from its kind and timestamp.
    pub fn new(kind: PunchKind, at: DateTime<Utc>) -> Self {
        Self { kind, at }
    }
}

/// One reconciled entry of the workday timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineEntry {
    /// Kind of punch.
    pub kind: PunchKind,
    /// When the punch was recorded (UTC).
    pub at: DateTime<Utc>,
    /// Whole minutes elapsed since the previous entry (zero for the first).
    pub since_previous_min: i64,
}

/// The reconciled day: totals, the currently open interval and the next punch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkdayTimeline {
    /// Punches in chronological order.
    pub entries: Vec<TimelineEntry>,
    /// Whole minutes worked so far (open interval included).
    pub worked_min: i64,
    /// Whole minutes spent on breaks so far (open break included).
    pub break_min: i64,
    /// Start of the currently open work or break interval.
    pub open_since: Option<DateTime<Utc>>,
    /// The primary next punch (keeps the canonical sequence moving).
    pub next_kind: PunchKind,
    /// Other punches that are legal right now (e.g. a break before clock-out).
    pub alternatives: Vec<PunchKind>,
}

impl WorkdayTimeline {
    /// Returns the primary next punch and every legal alternative for a last
    /// punch. `None` means the employee has not punched on this timeline yet.
    pub fn valid_next_kinds(last: Option<PunchKind>) -> (PunchKind, Vec<PunchKind>) {
        match last {
            None | Some(PunchKind::Out) => (PunchKind::In, Vec::new()),
            Some(PunchKind::In) => (PunchKind::Out, vec![PunchKind::BreakStart]),
            Some(PunchKind::BreakStart) => (PunchKind::BreakEnd, Vec::new()),
            Some(PunchKind::BreakEnd) => (PunchKind::Out, vec![PunchKind::BreakStart]),
        }
    }

    /// True when `kind` may follow `last` without breaking the sequence.
    pub fn is_valid_next(last: Option<PunchKind>, kind: PunchKind) -> bool {
        let (primary, alternatives) = Self::valid_next_kinds(last);
        primary == kind || alternatives.contains(&kind)
    }

    /// Reconciles punches up to `now`, including the currently open interval.
    ///
    /// Punches are sorted by timestamp; duplicate or out-of-order kinds are
    /// kept on the timeline but cannot move the totals backwards (the state
    /// machine only closes an interval it actually opened).
    pub fn reconcile_at(punches: &[WorkdayPunch], now: DateTime<Utc>) -> Self {
        let mut ordered = punches.to_vec();
        ordered.sort_by_key(|punch| punch.at);

        let mut entries = Vec::with_capacity(ordered.len());
        let mut previous_at = None;
        let mut work_started: Option<DateTime<Utc>> = None;
        let mut break_started: Option<DateTime<Utc>> = None;
        let mut worked = Duration::zero();
        let mut break_time = Duration::zero();

        for punch in &ordered {
            let since_previous_min = previous_at
                .map(|previous: DateTime<Utc>| (punch.at - previous).num_minutes().max(0))
                .unwrap_or(0);
            previous_at = Some(punch.at);
            entries.push(TimelineEntry {
                kind: punch.kind,
                at: punch.at,
                since_previous_min,
            });

            match punch.kind {
                PunchKind::In => {
                    if work_started.is_none() && break_started.is_none() {
                        work_started = Some(punch.at);
                    }
                }
                PunchKind::BreakStart => {
                    if let Some(started) = work_started.take() {
                        worked = worked + (punch.at - started).max(Duration::zero());
                    }
                    if break_started.is_none() {
                        break_started = Some(punch.at);
                    }
                }
                PunchKind::BreakEnd => {
                    if let Some(started) = break_started.take() {
                        break_time = break_time + (punch.at - started).max(Duration::zero());
                    }
                    if work_started.is_none() {
                        work_started = Some(punch.at);
                    }
                }
                PunchKind::Out => {
                    if let Some(started) = work_started.take() {
                        worked = worked + (punch.at - started).max(Duration::zero());
                    }
                    if let Some(started) = break_started.take() {
                        break_time = break_time + (punch.at - started).max(Duration::zero());
                    }
                }
            }
        }

        if let Some(started) = work_started {
            worked = worked + (now - started).max(Duration::zero());
        } else if let Some(started) = break_started {
            break_time = break_time + (now - started).max(Duration::zero());
        }

        let last_kind = ordered.last().map(|punch| punch.kind);
        let (next_kind, alternatives) = Self::valid_next_kinds(last_kind);

        Self {
            entries,
            worked_min: worked.num_minutes().max(0),
            break_min: break_time.num_minutes().max(0),
            open_since: work_started.or(break_started),
            next_kind,
            alternatives,
        }
    }

    /// Reconciles punches up to the current time.
    pub fn reconcile(punches: &[WorkdayPunch]) -> Self {
        Self::reconcile_at(punches, Utc::now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at(hour: u32, minute: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 13, hour, minute, 0)
            .single()
            .expect("valid test timestamp")
    }

    fn punch(kind: PunchKind, hour: u32, minute: u32) -> WorkdayPunch {
        WorkdayPunch::new(kind, at(hour, minute))
    }

    #[test]
    fn entry_then_exit_totals_the_worked_time() {
        let timeline = WorkdayTimeline::reconcile_at(
            &[
                punch(PunchKind::In, 8, 0),
                punch(PunchKind::Out, 17, 30),
            ],
            at(17, 30),
        );
        assert_eq!(timeline.worked_min, 570);
        assert_eq!(timeline.break_min, 0);
        assert_eq!(timeline.open_since, None);
        assert_eq!(timeline.next_kind, PunchKind::In);
    }

    #[test]
    fn a_break_is_excluded_from_worked_minutes() {
        let timeline = WorkdayTimeline::reconcile_at(
            &[
                punch(PunchKind::In, 8, 0),
                punch(PunchKind::BreakStart, 12, 0),
                punch(PunchKind::BreakEnd, 13, 0),
                punch(PunchKind::Out, 17, 0),
            ],
            at(17, 0),
        );
        assert_eq!(timeline.worked_min, 480);
        assert_eq!(timeline.break_min, 60);
        assert_eq!(timeline.entries.len(), 4);
    }

    #[test]
    fn an_open_workday_accrues_to_the_reconciliation_time() {
        let timeline =
            WorkdayTimeline::reconcile_at(&[punch(PunchKind::In, 8, 0)], at(9, 15));
        assert_eq!(timeline.worked_min, 75);
        assert_eq!(timeline.open_since, Some(at(8, 0)));
        assert_eq!(timeline.next_kind, PunchKind::Out);
        assert_eq!(timeline.alternatives, vec![PunchKind::BreakStart]);
    }

    #[test]
    fn next_punch_follows_the_canonical_sequence() {
        assert_eq!(
            WorkdayTimeline::valid_next_kinds(None),
            (PunchKind::In, Vec::new())
        );
        assert_eq!(
            WorkdayTimeline::valid_next_kinds(Some(PunchKind::In)),
            (PunchKind::Out, vec![PunchKind::BreakStart])
        );
        assert_eq!(
            WorkdayTimeline::valid_next_kinds(Some(PunchKind::BreakStart)),
            (PunchKind::BreakEnd, Vec::new())
        );
        assert!(WorkdayTimeline::is_valid_next(
            Some(PunchKind::In),
            PunchKind::BreakStart
        ));
        assert!(!WorkdayTimeline::is_valid_next(
            Some(PunchKind::In),
            PunchKind::BreakEnd
        ));
        assert!(!WorkdayTimeline::is_valid_next(None, PunchKind::Out));
    }

    #[test]
    fn out_of_order_punches_are_sorted_before_reconciliation() {
        let timeline = WorkdayTimeline::reconcile_at(
            &[
                punch(PunchKind::Out, 12, 0),
                punch(PunchKind::In, 8, 0),
            ],
            at(12, 0),
        );
        assert_eq!(timeline.worked_min, 240);
        assert_eq!(timeline.entries[0].kind, PunchKind::In);
        assert_eq!(timeline.entries[0].since_previous_min, 0);
        assert_eq!(timeline.entries[1].since_previous_min, 240);
    }
}
