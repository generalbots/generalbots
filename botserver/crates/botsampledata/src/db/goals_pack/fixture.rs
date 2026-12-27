//! Deterministic MVP fixture for the Goals launch pack (#4744).
//!
//! The clothing-retailer pack already ships objectives, key results and a
//! template. The MVP issue adds the evidence those rows lacked: a check-in
//! history for every key result, one off-track and overdue key result that the
//! weekly review can surface, comments on a goal and a key result, and links to
//! a task and a project. Everything here is pure data so the seed can validate
//! it offline and rerun without duplicating rows.

use super::*;
use chrono::{Duration, NaiveDate};
use uuid::Uuid;

/// Deterministic UUID namespace for every fixture row written by the seed.
pub(crate) const FIXTURE_NAMESPACE: Uuid =
    Uuid::from_u128(0x4744_0000_0000_0000_0000_0000_0000_0001);

/// The pack key result the fixture marks off track and overdue.
pub(crate) const OFF_TRACK_KEY_RESULT_TITLE: &str = "Low-stock alerts resolved same day";
/// Stored status of the off-track key result.
pub(crate) const OFF_TRACK_STATUS: &str = "at_risk";
/// Due date relative to the season start; the season starts 42 days before
/// "today", so offset 30 is twelve days overdue on the day the seed runs.
pub(crate) const OFF_TRACK_DUE_OFFSET_DAYS: i64 = 30;

/// Check-in offsets from the season start. Normal results have a recent
/// reading (offset 38 = four days ago); the off-track result is stale
/// (offset 21 = twenty-one days ago, past the 14-day cadence).
pub(crate) const HEALTHY_CHECK_IN_OFFSETS: [i64; 2] = [7, 38];
pub(crate) const OFF_TRACK_CHECK_IN_OFFSETS: [i64; 2] = [7, 21];

/// Fixture link subjects. Both are scoped to the sample tenant and guarded by
/// their natural title/name, never by a random identifier.
pub(crate) const FIXTURE_TASK_TITLE: &str = "Prepare the summer sell-through report";
pub(crate) const FIXTURE_TASK_DESCRIPTION: &str =
    "Summarize sell-through, full-price units and stock cover for the weekly review.";
pub(crate) const FIXTURE_PROJECT_NAME: &str = "Summer sell-through campaign";
pub(crate) const FIXTURE_PROJECT_DESCRIPTION: &str =
    "Cross-department campaign to sell through the summer collection without deep markdowns.";

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FixtureCheckIn {
    pub offset_days: i64,
    pub previous_value: f64,
    pub new_value: f64,
    pub note: &'static str,
    pub confidence: &'static str,
    pub blockers: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct KeyResultFixtureState {
    pub status: &'static str,
    pub due_date: NaiveDate,
    pub check_ins: Vec<FixtureCheckIn>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum FixtureCommentTarget {
    Objective(String),
    KeyResult(String),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FixtureComment {
    pub target: FixtureCommentTarget,
    pub content: &'static str,
    pub offset_days: i64,
}

/// Stable id for one fixture row so a rerun converges on the same row instead
/// of appending a second copy.
pub(crate) fn fixture_id(kind: &str, key: &str) -> Uuid {
    Uuid::new_v5(
        &FIXTURE_NAMESPACE,
        format!("goals-fixture:{kind}:{key}").as_bytes(),
    )
}

pub(crate) fn is_off_track(key_result: &PackKeyResult) -> bool {
    key_result.title == OFF_TRACK_KEY_RESULT_TITLE
}

/// The delivered state and deterministic check-in history for one key result.
/// Normal results stay in progress and receive two readings ending at their
/// current value; the off-track result is due before today and its last
/// check-in is stale, carrying a blocker note.
pub(crate) fn key_result_fixture_state(
    key_result: &PackKeyResult,
    season: &SeasonWindow,
) -> KeyResultFixtureState {
    if is_off_track(key_result) {
        let due_date = season.start + Duration::days(OFF_TRACK_DUE_OFFSET_DAYS);
        let first = key_result.start_value;
        let last = key_result.current_value;
        return KeyResultFixtureState {
            status: OFF_TRACK_STATUS,
            due_date,
            check_ins: vec![
                FixtureCheckIn {
                    offset_days: OFF_TRACK_CHECK_IN_OFFSETS[0],
                    previous_value: key_result.start_value,
                    new_value: first,
                    note: "Low-stock alert queue was not triaged this cycle.",
                    confidence: "low",
                    blockers: Some("Store replenishment is waiting on a supplier confirmation."),
                },
                FixtureCheckIn {
                    offset_days: OFF_TRACK_CHECK_IN_OFFSETS[1],
                    previous_value: first,
                    new_value: last,
                    note: "Alert backlog remains open past the due date.",
                    confidence: "low",
                    blockers: Some("Store replenishment is waiting on a supplier confirmation."),
                },
            ],
        };
    }

    let span = key_result.current_value - key_result.start_value;
    let midpoint = key_result.start_value + span * 0.5;
    KeyResultFixtureState {
        status: "in_progress",
        due_date: season.end,
        check_ins: vec![
            FixtureCheckIn {
                offset_days: HEALTHY_CHECK_IN_OFFSETS[0],
                previous_value: key_result.start_value,
                new_value: midpoint,
                note: "Launch pack baseline reading recorded.",
                confidence: "medium",
                blockers: None,
            },
            FixtureCheckIn {
                offset_days: HEALTHY_CHECK_IN_OFFSETS[1],
                previous_value: midpoint,
                new_value: key_result.current_value,
                note: "Latest reading from the store and campaign feeds.",
                confidence: "high",
                blockers: None,
            },
        ],
    }
}

/// Comments seeded on the company sell-through objective and on the off-track
/// key result, so both API threads and the activity backing data are non-empty.
pub(crate) fn pack_comments(pack: &GoalPack) -> Vec<FixtureComment> {
    let objective_title = pack
        .objectives
        .iter()
        .find(|objective| objective.focus == Focus::SellThrough)
        .map(|objective| objective.title.clone())
        .unwrap_or_default();
    let key_result_title = pack
        .objectives
        .iter()
        .flat_map(|objective| objective.key_results.iter())
        .find(|key_result| is_off_track(key_result))
        .map(|key_result| key_result.title.clone())
        .unwrap_or_else(|| OFF_TRACK_KEY_RESULT_TITLE.to_string());
    vec![
        FixtureComment {
            target: FixtureCommentTarget::Objective(objective_title),
            content: "Operations confirmed the stock cover baseline with the supplier; restock remains the main risk this season.",
            offset_days: 30,
        },
        FixtureComment {
            target: FixtureCommentTarget::KeyResult(key_result_title),
            content: "The low-stock alert queue was not triaged this cycle. Recovery is tracked in the restock task.",
            offset_days: 24,
        },
    ]
}

/// The objective that owns the fixture's task and project links.
pub(crate) fn link_objective_title(pack: &GoalPack) -> Option<&str> {
    pack.objectives
        .iter()
        .find(|objective| objective.focus == Focus::SellThrough)
        .map(|objective| objective.title.as_str())
}

/// The off-track key result exists in the pack, the fixture comments target
/// real rows, and the link objective is present. Pure so the seed refuses an
/// inconsistent fixture before writing any row.
pub(crate) fn validate_fixture(pack: &GoalPack) -> Result<(), String> {
    let off_track = pack
        .objectives
        .iter()
        .flat_map(|objective| objective.key_results.iter())
        .filter(|key_result| is_off_track(key_result))
        .count();
    if off_track != 1 {
        return Err(format!(
            "fixture: expected one off-track key result, found {off_track}"
        ));
    }
    let titles: Vec<&str> = pack
        .objectives
        .iter()
        .map(|objective| objective.title.as_str())
        .collect();
    let key_result_titles: Vec<&str> = pack
        .objectives
        .iter()
        .flat_map(|objective| objective.key_results.iter())
        .map(|key_result| key_result.title.as_str())
        .collect();
    for comment in pack_comments(pack) {
        let content = comment.content;
        match comment.target {
            FixtureCommentTarget::Objective(title) => {
                if !titles.contains(&title.as_str()) {
                    return Err(format!("fixture: comment objective {title} missing"));
                }
            }
            FixtureCommentTarget::KeyResult(title) => {
                if !key_result_titles.contains(&title.as_str()) {
                    return Err(format!("fixture: comment key result {title} missing"));
                }
            }
        }
        if content.trim().is_empty() {
            return Err("fixture: comment content required".to_string());
        }
    }
    if link_objective_title(pack).is_none() {
        return Err("fixture: link objective missing".to_string());
    }
    if FIXTURE_TASK_TITLE.trim().is_empty() || FIXTURE_PROJECT_NAME.trim().is_empty() {
        return Err("fixture: link subject title required".to_string());
    }
    Ok(())
}
