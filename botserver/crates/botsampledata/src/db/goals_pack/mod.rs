//! The clothing-retailer launch pack (#3229) — data plus the pure rules it must
//! satisfy before a single row is written.
//!
//! The pack is one company objective per launch focus (sell-through, restock,
//! campaign reach), the organization units those levels need, and one template a
//! tenant can apply. Everything here is plain data, so the contract is asserted
//! offline and the seed only translates a validated pack into SQL.
//!
//! The rules mirror the shipped goals contract exactly:
//!
//! * level ↔ unit (`validate_level_units`, `botanalytics/src/goals/hierarchy.rs`);
//! * alignment (`check_alignment`, same file);
//! * key-result bounds and scoring (`validate_key_result`,
//!   `botanalytics/src/goals/templates.rs`, `ScoringType` in `goals/scoring.rs`);
//! * template bounds and stored skeleton shape (`encode_skeleton`,
//!   `botanalytics/src/goals/templates_plan.rs`), so the row the seed writes is
//!   read back and applied by the template endpoints unchanged;
//! * unit slugs (`validate_unit_slug`, `botanalytics/src/goals/org_unit_rules.rs`).
//!
//! `data` holds the shipped pack, `rules` the contract gate the seed runs before
//! writing, and `plan` the stored template shape, the apply period, the season
//! window and the idempotency helpers.

/// Upper bounds published by the template library (`templates.rs`).
pub(crate) const MAX_NAME: usize = 255;
pub(crate) const MAX_CATEGORY: usize = 100;
pub(crate) const MAX_DESCRIPTION: usize = 4_000;
pub(crate) const MAX_TITLE: usize = 500;
pub(crate) const MAX_UNIT: usize = 32;
pub(crate) const MAX_TAGS: usize = 20;
pub(crate) const MAX_TAG: usize = 64;
pub(crate) const MAX_KEY_RESULTS: usize = 20;

/// The three focuses the launch vertical demonstrates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Focus {
    SellThrough,
    Restock,
    CampaignReach,
}

impl Focus {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::SellThrough => "sell-through",
            Self::Restock => "restock",
            Self::CampaignReach => "campaign-reach",
        }
    }

    pub(crate) fn all() -> [Self; 3] {
        [Self::SellThrough, Self::Restock, Self::CampaignReach]
    }
}

/// How often the goal's check-in runs. The goals API has no cadence column, so
/// the human label travels in the key-result description (visible in the UI) and
/// the automation layer owns the actual cron.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cadence {
    Daily,
    WeeklyMonday,
    WeeklyFriday,
}

impl Cadence {
    /// Text every key result repeats in its description, so a reviewer reads the
    /// cadence next to the number instead of guessing.
    pub(crate) fn human(self) -> &'static str {
        match self {
            Self::Daily => "daily at 07:30",
            Self::WeeklyMonday => "weekly, Monday 08:00",
            Self::WeeklyFriday => "weekly, Friday 16:00",
        }
    }

    /// The cron a goal run holds for this cadence. The schedule belongs to the
    /// run (`goal_runs.cron`), never to the program (#3225), so the pack
    /// declares it beside the focus and this is the value it must match.
    pub(crate) fn cron(self) -> &'static str {
        match self {
            Self::Daily => "30 7 * * *",
            Self::WeeklyMonday => "0 8 * * 1",
            Self::WeeklyFriday => "0 16 * * 5",
        }
    }
}

/// One organization unit the pack needs (company → department → team).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PackUnit {
    pub slug: String,
    pub name: String,
    pub kind: String,
    /// Slug of the parent unit; `None` for the company root.
    pub parent: Option<String>,
}

/// One measurable key result.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PackKeyResult {
    pub title: String,
    pub description: String,
    pub metric_type: String,
    pub start_value: f64,
    pub target_value: f64,
    pub current_value: f64,
    pub unit: String,
    pub weight: f64,
    pub scoring_type: String,
    pub cadence: Cadence,
}

/// One focus objective.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PackObjective {
    pub focus: Focus,
    pub title: String,
    pub description: String,
    pub level: String,
    pub department: Option<String>,
    pub team: Option<String>,
    /// Title of the objective this one aligns to (must already appear in the
    /// pack, so the seed writes parents before children).
    pub parent: Option<String>,
    pub visibility: String,
    pub tags: Vec<String>,
    pub key_results: Vec<PackKeyResult>,
}

/// The template a tenant applies to start its own season.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PackTemplate {
    pub name: String,
    pub description: String,
    pub category: String,
    pub period_kind: String,
    pub tags: Vec<String>,
    pub objective_title: String,
    pub objective_description: String,
    pub key_results: Vec<PackKeyResult>,
}

/// The complete pack.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GoalPack {
    pub name: String,
    pub company: PackUnit,
    pub departments: Vec<PackUnit>,
    pub teams: Vec<PackUnit>,
    pub objectives: Vec<PackObjective>,
    pub template: PackTemplate,
}

mod data;
mod fixture;
mod fixture_store;
mod plan;
mod programs;
mod rules;
mod store;

pub(crate) use data::*;
pub(crate) use fixture::*;
pub(crate) use fixture_store::*;
pub(crate) use plan::*;
pub(crate) use programs::*;
pub(crate) use rules::*;
pub(crate) use store::*;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
#[path = "fixture_tests.rs"]
mod fixture_tests;

#[cfg(test)]
#[path = "data_tests.rs"]
mod data_tests;

#[cfg(test)]
#[path = "programs_tests.rs"]
mod programs_tests;
