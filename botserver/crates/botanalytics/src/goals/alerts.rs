//! Goals alert semantics (#3217) — pure, database-free core.
//!
//! A rule names one `rule_kind` and, optionally, one objective or key result
//! (absent means the whole branch). Every evaluation turns the observed data
//! into a *signal*: active or not, plus a machine-readable payload. The
//! decision to insert, resolve or keep an alert depends only on the rows that
//! are currently live, which makes the state machine ([`decide`]) testable
//! without a database:
//!
//! * active and nothing live → insert one alert (a crossing);
//! * active and a live alert (open or acknowledged) → keep it (no duplicates);
//! * inactive and a live alert → resolve it (recovery, and the rule re-arms).
//!
//! `ack` only moves an alert from `open` to `acked`; it stays live, so the
//! same condition never alerts twice. Resolution — the condition clearing —
//! is what allows a later crossing to insert again.

use super::cadence::{
    evaluate_cadence, is_closed_status, CadenceInput, DEFAULT_CADENCE_DAYS,
};
use super::metric_pace::{derive_pace, PaceStatus};
use super::*;
use chrono::Duration;

/// Every rule kind the evaluator understands.
pub(crate) const ALERT_RULE_KINDS: [AlertRuleKind; 5] = [
    AlertRuleKind::AtRisk,
    AlertRuleKind::OffTrack,
    AlertRuleKind::DueSoon,
    AlertRuleKind::CheckInOverdue,
    AlertRuleKind::TargetHit,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertRuleKind {
    AtRisk,
    OffTrack,
    DueSoon,
    CheckInOverdue,
    TargetHit,
}

impl AlertRuleKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AtRisk => "at_risk",
            Self::OffTrack => "off_track",
            Self::DueSoon => "due_soon",
            Self::CheckInOverdue => "check_in_overdue",
            Self::TargetHit => "target_hit",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        ALERT_RULE_KINDS
            .into_iter()
            .find(|kind| kind.as_str() == raw.trim().to_ascii_lowercase())
    }

    /// Alert rows carry this code; clients localize from it, the server never
    /// ships prose.
    pub fn code(self) -> &'static str {
        match self {
            Self::AtRisk => "goal_key_result_at_risk",
            Self::OffTrack => "goal_key_result_off_track",
            Self::DueSoon => "goal_key_result_due_soon",
            Self::CheckInOverdue => "goal_check_in_overdue",
            Self::TargetHit => "goal_key_result_target_hit",
        }
    }

    pub fn severity(self) -> &'static str {
        match self {
            Self::OffTrack => "critical",
            Self::AtRisk | Self::DueSoon => "warning",
            Self::CheckInOverdue | Self::TargetHit => "info",
        }
    }

    /// `None` means the kind has no time window (it is a state, not a
    /// countdown). `Some` is the default the rule table stores.
    pub fn default_threshold_days(self) -> Option<i32> {
        match self {
            Self::DueSoon => Some(7),
            Self::CheckInOverdue => Some(14),
            Self::AtRisk | Self::OffTrack | Self::TargetHit => None,
        }
    }

    pub fn applies_to(self, scope: AlertScope) -> bool {
        match scope {
            AlertScope::KeyResult => true,
            AlertScope::Objective => matches!(self, Self::AtRisk | Self::OffTrack | Self::DueSoon),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertScope {
    KeyResult,
    Objective,
}

impl AlertScope {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::KeyResult => "key_result",
            Self::Objective => "objective",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "key_result" | "key-result" | "kr" => Some(Self::KeyResult),
            "objective" | "okr" => Some(Self::Objective),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertChannel {
    InApp,
    Email,
    Whatsapp,
    Chat,
}

impl AlertChannel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InApp => "in_app",
            Self::Email => "email",
            Self::Whatsapp => "whatsapp",
            Self::Chat => "chat",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "in_app" | "in-app" | "inapp" => Some(Self::InApp),
            "email" | "mail" => Some(Self::Email),
            "whatsapp" | "wa" => Some(Self::Whatsapp),
            "chat" => Some(Self::Chat),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertState {
    Open,
    Acked,
    Resolved,
}

impl AlertState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Acked => "acked",
            Self::Resolved => "resolved",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "open" | "active" => Some(Self::Open),
            "acked" | "acknowledged" => Some(Self::Acked),
            "resolved" | "cleared" => Some(Self::Resolved),
            _ => None,
        }
    }

    pub fn is_live(self) -> bool {
        !matches!(self, Self::Resolved)
    }
}

/// What one evaluation must do to the stored rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AlertAction {
    Insert,
    Resolve,
    Keep,
}

/// The dedup contract: exactly one live alert per subject and rule kind.
pub(crate) fn decide(existing: &[AlertState], active: bool) -> AlertAction {
    let live = existing.iter().any(|state| state.is_live());
    match (active, live) {
        (true, false) => AlertAction::Insert,
        (false, true) => AlertAction::Resolve,
        _ => AlertAction::Keep,
    }
}

/// Data one key result contributes to a decision.
#[derive(Debug, Clone, Copy)]
pub(crate) struct KeyResultSignal<'a> {
    pub rule: AlertRuleKind,
    pub threshold_days: Option<i32>,
    pub today: NaiveDate,
    pub status: &'a str,
    pub start_value: f64,
    pub target_value: f64,
    pub current_value: f64,
    pub due_date: Option<NaiveDate>,
    pub period_start: Option<NaiveDate>,
    pub period_end: Option<NaiveDate>,
    pub last_check_in: Option<NaiveDate>,
    pub created_on: NaiveDate,
}

/// `(active, machine payload)` for one key result against one rule.
pub(crate) fn key_result_signal(input: &KeyResultSignal<'_>) -> (bool, serde_json::Value) {
    let pace = derive_pace(
        input.period_start,
        input.period_end,
        input.start_value,
        input.target_value,
        input.current_value,
        input.today,
    );
    let status = input.status.to_ascii_lowercase();
    let completed = is_closed_status(&status);
    let evaluation = evaluate_cadence(&CadenceInput {
        today: input.today,
        status: input.status,
        objective_status: None,
        start_value: input.start_value,
        target_value: input.target_value,
        current_value: input.current_value,
        due_date: input.due_date,
        period_start: input.period_start,
        period_end: input.period_end,
        last_evidence_on: input.last_check_in,
        last_evidence_at: None,
        created_on: input.created_on,
        threshold_days: i64::from(input.threshold_days.unwrap_or(DEFAULT_CADENCE_DAYS as i32)),
        run_status: None,
        run_reason: None,
        last_run_at: None,
        auto_check_in: None,
        has_open_task: false,
    });
    let span = input.target_value - input.start_value;
    let target_hit = if span.abs() < f64::EPSILON {
        false
    } else if span > 0.0 {
        input.current_value >= input.target_value - f64::EPSILON
    } else {
        input.current_value <= input.target_value + f64::EPSILON
    };
    let threshold = input.threshold_days.unwrap_or(0).max(0);
    let horizon = input.today + Duration::days(i64::from(threshold));
    let due_soon = input
        .due_date
        .map(|due| due >= input.today && due <= horizon)
        .unwrap_or(false)
        && !completed
        && !target_hit;
    let days_since_check_in = evaluation.evidence_age_days;
    let (actual_progress, expected_progress, _pace_on_track, pace_off_track) = match &pace {
        Some(pace) => (
            pace.actual_progress,
            pace.expected_progress,
            matches!(pace.status, PaceStatus::OnTrack),
            matches!(pace.status, PaceStatus::OffTrack),
        ),
        None => (0.0, 0.0, false, false),
    };
    let behind_pace = evaluation.behind_pace;
    let check_in_due = input.last_check_in.map_or(true, |last| {
        input
            .today
            .signed_duration_since(last)
            .num_days()
            >= input
                .threshold_days
                .unwrap_or(DEFAULT_CADENCE_DAYS as i32)
                .max(1) as i64
    });

    let active = match input.rule {
        AlertRuleKind::AtRisk => status == "at_risk",
        AlertRuleKind::OffTrack => status == "off_track" || status == "behind" || pace_off_track,
        AlertRuleKind::DueSoon => due_soon,
        AlertRuleKind::CheckInOverdue => check_in_due && behind_pace && !completed,
        AlertRuleKind::TargetHit => target_hit,
    };

    let payload = serde_json::json!({
        "status": input.status,
        "progress_percent": actual_progress,
        "expected_progress_percent": expected_progress,
        "current_value": input.current_value,
        "target_value": input.target_value,
        "due_date": input.due_date.map(|date| date.to_string()),
        "period_end": input.period_end.map(|date| date.to_string()),
        "last_check_in": input.last_check_in.map(|date| date.to_string()),
        "days_since_check_in": days_since_check_in,
        "threshold_days": input.threshold_days,
        "behind_pace": behind_pace,
    });
    (active, payload)
}

/// Data one objective contributes to a decision. Objective rules cover the
/// status and the period end; the other kinds are key-result only.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ObjectiveSignal<'a> {
    pub rule: AlertRuleKind,
    pub threshold_days: Option<i32>,
    pub today: NaiveDate,
    pub status: &'a str,
    pub progress_percent: f32,
    pub period_end: Option<NaiveDate>,
}

pub(crate) fn objective_signal(input: &ObjectiveSignal<'_>) -> Option<(bool, serde_json::Value)> {
    let status = input.status.to_ascii_lowercase();
    let completed = status == "completed" || status == "cancelled";
    let threshold = input.threshold_days.unwrap_or(7).max(0);
    let horizon = input.today + Duration::days(i64::from(threshold));
    let active = match input.rule {
        AlertRuleKind::AtRisk => status == "at_risk",
        AlertRuleKind::OffTrack => matches!(status.as_str(), "behind" | "off_track"),
        AlertRuleKind::DueSoon => {
            input
                .period_end
                .map(|end| end >= input.today && end <= horizon)
                .unwrap_or(false)
                && !completed
        }
        AlertRuleKind::CheckInOverdue | AlertRuleKind::TargetHit => return None,
    };
    let payload = serde_json::json!({
        "status": input.status,
        "progress_percent": input.progress_percent,
        "period_end": input.period_end.map(|date| date.to_string()),
        "threshold_days": input.threshold_days,
    });
    Some((active, payload))
}

/// Every alert query is branch-scoped in SQL; this predicate is the defensive
/// re-check applied to rows a digest already loaded, so a bug in a filter can
/// never leak another branch's alerts into a summary.
pub(crate) fn scope_ok(
    record_org: Uuid,
    record_branch: Uuid,
    org_id: Uuid,
    branch_id: Uuid,
) -> bool {
    record_org == org_id && record_branch == branch_id
}

/// `created_at` inside `[now - days, now]`; used by the digest window.
pub(crate) fn within_window(created_at: DateTime<Utc>, now: DateTime<Utc>, days: i64) -> bool {
    let since = now - Duration::days(days.max(1));
    created_at >= since && created_at <= now
}

/// Severity tally used by the weekly digest. Kept pure so the counts the
/// endpoint reports can be asserted without a database.
pub(crate) fn count_by_severity<'a, I>(severities: I) -> std::collections::BTreeMap<String, i64>
where
    I: IntoIterator<Item = &'a str>,
{
    let mut counts = std::collections::BTreeMap::new();
    for severity in severities {
        *counts.entry(severity.to_string()).or_insert(0) += 1;
    }
    counts
}

#[cfg(test)]
#[path = "alerts_tests.rs"]
mod tests;
