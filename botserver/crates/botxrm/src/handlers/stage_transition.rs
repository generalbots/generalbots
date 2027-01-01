//! #4402 — one scoped transition for every XRM deal stage write.
//!
//! Close, the board move, the edit forms and bulk stage moves all used to
//! write pieces of the terminal state in separate statements: Close missed
//! `closed_at`, the board and edit paths missed `won`/`actual_close_date`,
//! and editing a closed row back to an open stage left stale closure fields.
//! Keeping the transition here makes the saved row answer the same question
//! everywhere and makes an interrupted write impossible to observe halfway
//! through.

use chrono::{DateTime, NaiveDate, Utc};
use diesel::prelude::*;
use uuid::Uuid;

use crate::models::XrmDeal;
use crate::schema::xrm_deals;

pub const STAGE_WON: &str = "won";
pub const STAGE_LOST: &str = "lost";
pub const STAGE_CONVERTED: &str = "converted";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalKind {
    Won,
    Lost,
    Converted,
}

pub fn terminal_kind(stage: &str) -> Option<TerminalKind> {
    if stage.eq_ignore_ascii_case(STAGE_WON) {
        Some(TerminalKind::Won)
    } else if stage.eq_ignore_ascii_case(STAGE_LOST) {
        Some(TerminalKind::Lost)
    } else if stage.eq_ignore_ascii_case(STAGE_CONVERTED) {
        Some(TerminalKind::Converted)
    } else {
        None
    }
}

pub fn is_terminal_stage(stage: &str) -> bool {
    terminal_kind(stage).is_some()
}

/// Initial closure fields for newly created rows whose stage is terminal, so
/// they never enter the open pipeline before a transition can run.
#[derive(Debug, Clone, Copy)]
pub struct InitialCloseState {
    pub won: Option<bool>,
    pub actual_close_date: Option<NaiveDate>,
    pub closed_at: Option<DateTime<Utc>>,
}

pub fn initial_close_state(stage: &str, now: DateTime<Utc>) -> InitialCloseState {
    initial_close_for_kind(terminal_kind(stage), now)
}

pub(crate) fn initial_close_for_kind(
    kind: Option<TerminalKind>,
    now: DateTime<Utc>,
) -> InitialCloseState {
    match kind {
        Some(TerminalKind::Won) => InitialCloseState {
            won: Some(true),
            actual_close_date: Some(now.date_naive()),
            closed_at: Some(now),
        },
        Some(TerminalKind::Lost) => InitialCloseState {
            won: Some(false),
            actual_close_date: Some(now.date_naive()),
            closed_at: Some(now),
        },
        Some(TerminalKind::Converted) => InitialCloseState {
            won: None,
            actual_close_date: Some(now.date_naive()),
            closed_at: Some(now),
        },
        None => InitialCloseState {
            won: None,
            actual_close_date: None,
            closed_at: None,
        },
    }
}

pub struct StageTransition<'a> {
    pub branch_id: Uuid,
    pub deal_id: Uuid,
    pub stage: &'a str,
    pub probability: i32,
    /// Pipeline stage metadata can mark a custom stage as terminal. Built-in
    /// names still resolve through `terminal_kind` when this is absent.
    pub terminal: Option<TerminalKind>,
    pub close_date: Option<NaiveDate>,
    pub lost_reason: Option<&'a str>,
    pub now: DateTime<Utc>,
}

pub struct StageTransitionOutcome {
    pub before: XrmDeal,
    pub after: XrmDeal,
    pub changed: bool,
}

struct NextState {
    stage: String,
    won: Option<bool>,
    probability: i32,
    actual_close_date: Option<NaiveDate>,
    closed_at: Option<DateTime<Utc>>,
    lost_reason: Option<String>,
}

fn clean_lost_reason(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|reason| !reason.is_empty())
        .map(str::to_string)
}

fn next_state(before: &XrmDeal, transition: &StageTransition<'_>) -> NextState {
    let stage = transition.stage.trim().to_string();
    let kind = transition.terminal.or_else(|| terminal_kind(&stage));
    let close_date = transition
        .close_date
        .unwrap_or_else(|| transition.now.date_naive());
    match kind {
        Some(TerminalKind::Won) => NextState {
            stage,
            won: Some(true),
            probability: 100,
            actual_close_date: Some(close_date),
            closed_at: Some(transition.now),
            lost_reason: None,
        },
        Some(TerminalKind::Lost) => NextState {
            stage,
            won: Some(false),
            probability: 0,
            actual_close_date: Some(close_date),
            closed_at: Some(transition.now),
            lost_reason: clean_lost_reason(transition.lost_reason).or_else(|| {
                if before.stage.as_deref() == Some(STAGE_LOST) {
                    before.lost_reason.clone()
                } else {
                    None
                }
            }),
        },
        Some(TerminalKind::Converted) => NextState {
            stage,
            won: None,
            probability: transition.probability,
            actual_close_date: Some(close_date),
            closed_at: Some(transition.now),
            lost_reason: None,
        },
        None => NextState {
            stage,
            won: None,
            probability: transition.probability,
            actual_close_date: None,
            closed_at: None,
            lost_reason: None,
        },
    }
}

fn same_values(before: &XrmDeal, next: &NextState) -> bool {
    before.stage.as_deref() == Some(next.stage.as_str())
        && before.won == next.won
        && before.probability == Some(next.probability)
        && before.actual_close_date == next.actual_close_date
        && before.closed_at == next.closed_at
        && before.lost_reason == next.lost_reason
}

/// Applies one branch-scoped stage transition in a single UPDATE and returns
/// the saved row. Repeating the same transition keeps the original closure
/// timestamp/business date and reports `changed = false` so callers skip
/// duplicate audit/event work.
pub fn apply_stage_transition(
    conn: &mut PgConnection,
    transition: StageTransition<'_>,
) -> Result<StageTransitionOutcome, diesel::result::Error> {
    conn.transaction::<StageTransitionOutcome, diesel::result::Error, _>(|tx| {
        apply_stage_transition_locked(tx, transition)
    })
}

fn apply_stage_transition_locked(
    conn: &mut PgConnection,
    transition: StageTransition<'_>,
) -> Result<StageTransitionOutcome, diesel::result::Error> {
    let before: XrmDeal = xrm_deals::table
        .filter(xrm_deals::id.eq(transition.deal_id))
        .filter(xrm_deals::branch_id.eq(transition.branch_id))
        .for_update()
        .first(conn)?;

    let mut next = next_state(&before, &transition);
    let kind = terminal_kind(&next.stage);
    let already_terminal = kind.is_some()
        && before.stage.as_deref() == Some(next.stage.as_str())
        && before.won == next.won
        && before.closed_at.is_some();
    if already_terminal {
        next.closed_at = before.closed_at;
        if transition.close_date.is_none() {
            next.actual_close_date = before.actual_close_date.or(next.actual_close_date);
        }
        if matches!(kind, Some(TerminalKind::Lost))
            && clean_lost_reason(transition.lost_reason).is_none()
        {
            next.lost_reason = before.lost_reason.clone();
        }
    }

    if same_values(&before, &next) {
        let after = before.clone();
        return Ok(StageTransitionOutcome {
            before,
            after,
            changed: false,
        });
    }

    diesel::update(
        xrm_deals::table
            .filter(xrm_deals::id.eq(transition.deal_id))
            .filter(xrm_deals::branch_id.eq(transition.branch_id)),
    )
    .set((
        xrm_deals::stage.eq(Some(next.stage)),
        xrm_deals::won.eq(next.won),
        xrm_deals::probability.eq(Some(next.probability)),
        xrm_deals::actual_close_date.eq(next.actual_close_date),
        xrm_deals::closed_at.eq(next.closed_at),
        xrm_deals::lost_reason.eq(next.lost_reason),
        xrm_deals::updated_at.eq(Some(transition.now)),
    ))
    .execute(conn)?;

    let after: XrmDeal = xrm_deals::table
        .filter(xrm_deals::id.eq(transition.deal_id))
        .filter(xrm_deals::branch_id.eq(transition.branch_id))
        .first(conn)?;
    Ok(StageTransitionOutcome {
        before,
        after,
        changed: true,
    })
}

#[cfg(test)]
#[path = "stage_transition_tests.rs"]
mod tests;
