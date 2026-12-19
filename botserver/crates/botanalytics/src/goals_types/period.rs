//! Custom and rolling period contract (#3250).
//!
//! A period has one immutable `key` per workspace (`q3-2026`, `aug-nov-2026`,
//! `rolling:quarter`), a label, an inclusive start/end pair and the IANA zone
//! its calendar is read in. `source` says where the bounds come from:
//!
//! * `custom` — the stored dates are authoritative (a fiscal range such as
//!   Aug 15 – Nov 30).
//! * `rolling` — the stored dates are the snapshot the row was created with;
//!   every read derives the live window from `rule` and today's date, so a
//!   dashboard moves without rewriting history.
//! * `preset` — one of the built-in `q1-2026` … `annual-2026` keys. Presets are
//!   not stored; the resolver derives them from the key and the calendar, which
//!   keeps the old strings working (#2032).
//!
//! Every window also publishes the window that follows it, so a client can
//! offer "roll to the next cycle" without duplicating the calendar rules.

use super::*;

/// Where a window's bounds come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeriodSource {
    Custom,
    Rolling,
    Preset,
}

impl PeriodSource {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Custom => "custom",
            Self::Rolling => "rolling",
            Self::Preset => "preset",
        }
    }

    #[must_use]
    pub fn from_db(raw: &str) -> Self {
        match raw {
            "rolling" => Self::Rolling,
            "preset" => Self::Preset,
            _ => Self::Custom,
        }
    }
}

/// One resolved period. `next_*` is the window that follows this one (the next
/// calendar quarter for a preset, the shifted window for a rolling rule, the
/// same span starting the day after the end for a custom range).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeriodWindow {
    pub key: String,
    pub label: String,
    pub source: PeriodSource,
    /// Canonical rolling spec; `None` for a custom period or a preset.
    pub rule: Option<String>,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub timezone: String,
    /// Whether today falls inside `[start_date, end_date]` (inclusive).
    pub is_current: bool,
    pub next_start_date: NaiveDate,
    pub next_end_date: NaiveDate,
}

/// `GET /api/goals/periods` — the registry plus the resolved current key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeriodList {
    pub current: String,
    pub periods: Vec<PeriodWindow>,
}

/// `POST /api/goals/periods`.
///
/// A custom period names `key`, `label`, `start_date` and `end_date`. A rolling
/// period names `rule` (`rolling:month`, `rolling:weeks:13`, …); its key is the
/// canonical rule string and its dates are derived, so supplying them is
/// refused instead of silently ignored.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CreatePeriodRequest {
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub start_date: Option<NaiveDate>,
    #[serde(default)]
    pub end_date: Option<NaiveDate>,
    #[serde(default)]
    pub timezone: Option<String>,
    #[serde(default)]
    pub rule: Option<String>,
}

/// `PUT /api/goals/periods/:key`.
///
/// `key` is accepted only to prove immutability: a different value is the typed
/// `period_key_immutable` refusal, never a rename. Dates may not be edited on a
/// rolling row (they are derived) and a period may not be moved onto another
/// one's span.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdatePeriodRequest {
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub start_date: Option<NaiveDate>,
    #[serde(default)]
    pub end_date: Option<NaiveDate>,
    #[serde(default)]
    pub timezone: Option<String>,
}

/// `PUT /api/goals/periods/:key/carry` — the per-objective opt-in a rollover
/// reads. Objectives outside the period (or the workspace) are refused.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetCarryRequest {
    pub objective_ids: Vec<Uuid>,
    pub carry_over: bool,
}

/// `GET /api/goals/periods/:key/carry`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarryList {
    pub period: String,
    pub objective_ids: Vec<Uuid>,
}

/// `POST /api/goals/periods/:key/roll`.
///
/// `to` names an existing registered period; when omitted the next window is
/// derived (`next_rule`, or the source's own calendar). `objective_ids` is an
/// explicit selection that overrides the stored carry flags — the caller's
/// "confirm these" list — and `dry_run` returns the same plan without writing.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RollPeriodRequest {
    #[serde(default)]
    pub to: Option<String>,
    #[serde(default)]
    pub to_label: Option<String>,
    #[serde(default)]
    pub next_rule: Option<String>,
    #[serde(default)]
    pub objective_ids: Option<Vec<Uuid>>,
    #[serde(default)]
    pub dry_run: Option<bool>,
}

/// The typed outcome of one source objective in a rollover.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RollItemStatus {
    /// A new objective (and its key results) was inserted in the target.
    Carried,
    /// The target period already holds the copy of this objective; nothing was
    /// written. This is what makes a second roll idempotent.
    AlreadyCarried,
    /// The objective did not opt in (and was not in an explicit selection).
    SkippedNotOptedIn,
    /// The objective is archived, so it stays out of the new cycle.
    SkippedArchived,
    /// An explicitly selected objective is not part of the source period.
    SkippedNotInPeriod,
}

impl RollItemStatus {
    /// Machine code returned to the client (localized by the UI).
    #[must_use]
    pub fn as_code(self) -> &'static str {
        match self {
            Self::Carried => "carried",
            Self::AlreadyCarried => "already_carried",
            Self::SkippedNotOptedIn => "skipped_not_opted_in",
            Self::SkippedArchived => "skipped_archived",
            Self::SkippedNotInPeriod => "skipped_not_in_period",
        }
    }
}

/// One per-objective line of the roll report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollItem {
    pub objective_id: Uuid,
    pub title: String,
    pub status: RollItemStatus,
    /// The objective created in the target period (also filled for
    /// `already_carried`, naming the copy that the previous roll created).
    pub new_objective_id: Option<Uuid>,
    /// Key results copied with the objective (0 for a skipped line).
    pub key_results: usize,
}

/// `POST /api/goals/periods/:key/roll` — the full report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollOutcome {
    pub from_period: String,
    pub to_period: String,
    pub target: PeriodWindow,
    /// `true` when the request only previewed the plan.
    pub dry_run: bool,
    /// `true` when this request registered the target period.
    pub created_period: bool,
    pub carried: usize,
    pub already_carried: usize,
    pub skipped_not_opted_in: usize,
    pub skipped_archived: usize,
    pub items: Vec<RollItem>,
}

/// `GET /api/goals/dashboard?period=&level=&owner_id=` — the same resolver and
/// scope filters the list and the export use, so every surface agrees on what
/// "current" means and which objectives are in view.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DashboardQuery {
    #[serde(default)]
    pub period: Option<String>,
    #[serde(default)]
    pub level: Option<String>,
    #[serde(default)]
    pub owner_id: Option<Uuid>,
}
