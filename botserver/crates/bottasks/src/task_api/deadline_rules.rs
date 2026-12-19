//! Shared human-task deadline rules (#4306).
//!
//! Counters, list fragments, badges, chat filters and any deadline follow-up
//! worker read the same predicates from this module so a task can never be
//! "overdue" in one surface and ignored in another.
//!
//! * Terminal work (`done`/`complete`/`completed`/`resolved` and both
//!   `canceled`/`cancelled` spellings) is never at risk and never queues a
//!   reminder.
//! * Paused work (`paused`/`on_hold`) stays non-terminal and remains in the
//!   total/list buckets, but its deadline clock is suspended: it does not
//!   enter overdue/due-soon counts or reminders until resumed.
//! * `blocked`/`awaiting` work is still at risk for deadline reporting, but it
//!   is distinguishable from owner silence (`needs_owner_followup`), so a
//!   blocked task routes to the blocking owner instead of penalizing its
//!   assignee.

use chrono::{DateTime, Duration, Utc};

pub(crate) const TERMINAL_STATUSES: &[&str] = &[
    "done",
    "complete",
    "completed",
    "resolved",
    "canceled",
    "cancelled",
];

pub(crate) const PAUSED_STATUSES: &[&str] = &["paused", "on_hold"];

pub(crate) const BLOCKED_STATUSES: &[&str] = &[
    "blocked",
    "awaiting",
    "waiting",
    "pending_approval",
    "paused",
    "on_hold",
];

/// SQL list of terminal states used by counters and list filters.
pub(crate) const TERMINAL_STATUS_SQL: &str =
    "'done','complete','completed','resolved','canceled','cancelled'";

/// SQL list of states excluded from at-risk counts and reminders.
pub(crate) const RISK_EXCLUDED_STATUS_SQL: &str =
    "'done','complete','completed','resolved','canceled','cancelled','paused','on_hold'";

/// Deadline side of an overdue predicate (the status predicate is joined from
/// `RISK_EXCLUDED_STATUS_SQL` by every caller).
pub(crate) const OVERDUE_DUE_SQL: &str = "due_date IS NOT NULL AND due_date < NOW()";

/// Deadline side of the inclusive 24-hour due-soon window.
pub(crate) const DUE_SOON_DUE_SQL: &str =
    "due_date IS NOT NULL AND due_date >= NOW() AND due_date <= NOW() + INTERVAL '24 hours'";

pub(crate) const DUE_SOON_HOURS: i64 = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DueBucket {
    None,
    Overdue,
    DueSoon,
    Upcoming,
}

pub(crate) fn is_terminal_status(status: &str) -> bool {
    let normalized = status.trim().to_ascii_lowercase();
    TERMINAL_STATUSES.contains(&normalized.as_str())
}

pub(crate) fn is_paused_status(status: &str) -> bool {
    let normalized = status.trim().to_ascii_lowercase();
    PAUSED_STATUSES.contains(&normalized.as_str())
}

pub(crate) fn is_blocked_status(status: &str) -> bool {
    let normalized = status.trim().to_ascii_lowercase();
    BLOCKED_STATUSES.contains(&normalized.as_str())
}

/// Whether a task can appear in overdue/due-soon views and reminders.
pub(crate) fn is_risk_eligible(status: &str) -> bool {
    !is_terminal_status(status) && !is_paused_status(status)
}

/// Whether a reminder should ask the assignee for a response. Blocked work is
/// routed to the blocker/lead instead of being recorded as owner silence.
pub(crate) fn needs_owner_followup(status: &str) -> bool {
    is_risk_eligible(status) && !is_blocked_status(status)
}

/// Classifies a deadline using the shared inclusive 24-hour window. The window
/// is `[now, now + 24h]`, so a task due exactly now or exactly 24 hours from now
/// is due soon, and one second beyond is not.
pub(crate) fn due_bucket(
    status: &str,
    due_date: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> DueBucket {
    if !is_risk_eligible(status) {
        return DueBucket::None;
    }
    let Some(due) = due_date else {
        return DueBucket::None;
    };
    if due < now {
        DueBucket::Overdue
    } else if due <= now + Duration::hours(DUE_SOON_HOURS) {
        DueBucket::DueSoon
    } else {
        DueBucket::Upcoming
    }
}

#[cfg(test)]
mod tests {
    use super::{due_bucket, is_risk_eligible, needs_owner_followup, DueBucket};
    use chrono::{Duration, TimeZone, Utc};

    fn noon() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 16, 12, 0, 0)
            .single()
            .expect("valid frozen instant")
    }

    #[test]
    fn canceled_work_is_never_at_risk() {
        assert!(!is_risk_eligible("cancelled"));
        assert!(!is_risk_eligible("canceled"));
        assert_eq!(
            due_bucket("cancelled", Some(noon() - Duration::hours(1)), noon()),
            DueBucket::None
        );
    }

    #[test]
    fn due_window_is_inclusive_and_has_no_overlap_ambiguity() {
        assert_eq!(due_bucket("todo", Some(noon()), noon()), DueBucket::DueSoon);
        assert_eq!(
            due_bucket("todo", Some(noon() + Duration::hours(24)), noon()),
            DueBucket::DueSoon
        );
        assert_eq!(
            due_bucket(
                "todo",
                Some(noon() + Duration::hours(24) + Duration::seconds(1)),
                noon()
            ),
            DueBucket::Upcoming
        );
        assert_eq!(
            due_bucket("todo", Some(noon() - Duration::seconds(1)), noon()),
            DueBucket::Overdue
        );
    }

    #[test]
    fn paused_work_keeps_its_status_but_suspends_deadlines() {
        assert!(!is_risk_eligible("paused"));
        assert!(!is_risk_eligible("on_hold"));
        assert_eq!(
            due_bucket("paused", Some(noon() - Duration::hours(1)), noon()),
            DueBucket::None
        );
    }

    #[test]
    fn blocked_work_is_distinct_from_owner_silence() {
        assert!(is_risk_eligible("blocked"));
        assert!(!needs_owner_followup("blocked"));
        assert!(needs_owner_followup("in_progress"));
    }
}
