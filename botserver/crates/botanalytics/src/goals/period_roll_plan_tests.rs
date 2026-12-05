//! Executed tests for the rollover plan (#3250): carry opt-in, reset policy,
//! idempotency and history preservation.

use chrono::{NaiveDate, Utc};
use std::collections::HashMap;

use super::{plan_roll, RollSource};
use super::*;

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    match NaiveDate::from_ymd_opt(year, month, day) {
        Some(value) => value,
        None => panic!("test date {year}-{month}-{day} must be valid"),
    }
}

fn objective(id: Uuid, title: &str, parent_id: Option<Uuid>) -> ObjectiveRecord {
    ObjectiveRecord {
        id,
        org_id: Uuid::from_u128(1),
        bot_id: Uuid::from_u128(2),
        owner_id: Uuid::from_u128(3),
        parent_id,
        title: title.to_string(),
        description: Some("desc".to_string()),
        period: "q2-2026".to_string(),
        period_start: Some(date(2026, 4, 1)),
        period_end: Some(date(2026, 6, 30)),
        status: "active".to_string(),
        progress: BigDecimal::from(70),
        visibility: "team".to_string(),
        weight: BigDecimal::from(2),
        tags: vec![Some("growth".to_string())],
        created_at: Utc::now(),
        updated_at: Utc::now(),
        branch_id: Uuid::from_u128(4),
        archived_at: None,
        level: "team".to_string(),
        department_id: Some(Uuid::from_u128(5)),
        team_id: Some(Uuid::from_u128(6)),
    }
}

fn key_result(objective_id: Uuid, key: u128) -> KeyResultRecord {
    KeyResultRecord {
        id: Uuid::from_u128(key),
        org_id: Uuid::from_u128(1),
        bot_id: Uuid::from_u128(2),
        objective_id,
        owner_id: Uuid::from_u128(3),
        title: format!("KR {key}"),
        description: None,
        metric_type: "number".to_string(),
        start_value: BigDecimal::from(10),
        target_value: BigDecimal::from(100),
        current_value: BigDecimal::from(85),
        unit: Some("count".to_string()),
        weight: BigDecimal::from(1),
        status: "on_track".to_string(),
        due_date: Some(date(2026, 6, 30)),
        scoring_type: "linear".to_string(),
        created_at: Utc::now(),
        updated_at: Utc::now(),
        branch_id: Uuid::from_u128(4),
    }
}

fn target() -> (&'static str, NaiveDate, NaiveDate) {
    ("q3-2026", date(2026, 7, 1), date(2026, 9, 30))
}

fn flags(values: &[(Uuid, bool)]) -> HashMap<Uuid, bool> {
    values.iter().copied().collect()
}

#[test]
fn a_carried_objective_starts_the_new_cycle_from_its_start_value() {
    let id = Uuid::from_u128(10);
    let sources = vec![RollSource {
        objective: objective(id, "Grow ARR", None),
        key_results: vec![key_result(id, 11), key_result(id, 12)],
    }];
    let carry = flags(&[(id, true)]);
    let (key, start, end) = target();
    let plan = plan_roll(
        &sources,
        &carry,
        None,
        &HashMap::new(),
        key,
        start,
        end,
        Utc::now(),
    );

    assert_eq!(plan.items.len(), 1);
    assert_eq!(plan.items[0].status, RollItemStatus::Carried);
    assert_eq!(plan.items[0].key_results, 2);
    assert_eq!(plan.inserts.len(), 1);
    let planned = &plan.inserts[0];
    let new_objective = &planned.objective;
    assert_eq!(planned.source_id, id);
    assert_eq!(new_objective.period, key);
    assert_eq!(new_objective.period_start, Some(start));
    assert_eq!(new_objective.period_end, Some(end));
    assert_eq!(new_objective.status, "draft");
    assert_eq!(new_objective.progress, BigDecimal::from(0));
    assert_eq!(new_objective.title, "Grow ARR");
    // Structure travels with the objective; only the cycle state resets.
    assert_eq!(new_objective.visibility, "team");
    assert_eq!(new_objective.weight, BigDecimal::from(2));
    assert_eq!(new_objective.level, "team");
    assert_eq!(new_objective.department_id, Some(Uuid::from_u128(5)));
    assert_eq!(new_objective.team_id, Some(Uuid::from_u128(6)));

    for key_result in &planned.key_results {
        assert_eq!(key_result.objective_id, new_objective.id);
        assert_eq!(key_result.current_value, key_result.start_value);
        assert_eq!(key_result.status, "not_started");
        assert_eq!(key_result.target_value, BigDecimal::from(100));
        // The due date moved with the period (Apr 1 → Jul 1 = 91 days).
        assert_eq!(key_result.due_date, Some(date(2026, 9, 29)));
    }
}

#[test]
fn the_source_rows_are_never_mutated() {
    let id = Uuid::from_u128(10);
    let source = RollSource {
        objective: objective(id, "Grow ARR", None),
        key_results: vec![key_result(id, 11)],
    };
    let before = source.objective.clone();
    let before_kr = source.key_results[0].clone();
    let sources = vec![source];
    let (key, start, end) = target();
    let _ = plan_roll(
        &sources,
        &flags(&[(id, true)]),
        None,
        &HashMap::new(),
        key,
        start,
        end,
        Utc::now(),
    );
    assert_eq!(sources[0].objective.period, before.period);
    assert_eq!(sources[0].objective.status, before.status);
    assert_eq!(sources[0].objective.progress, before.progress);
    assert_eq!(sources[0].key_results[0].current_value, before_kr.current_value);
    assert_eq!(sources[0].key_results[0].status, before_kr.status);
    // History: the source key result keeps the id the check-ins point at.
    assert_eq!(sources[0].key_results[0].id, before_kr.id);
}

#[test]
fn only_opted_in_objectives_are_carried() {
    let opted_in = Uuid::from_u128(10);
    let absent = Uuid::from_u128(11);
    let sources = vec![
        RollSource {
            objective: objective(opted_in, "Opted in", None),
            key_results: vec![],
        },
        RollSource {
            objective: objective(absent, "No flag", None),
            key_results: vec![],
        },
    ];
    let (key, start, end) = target();
    let plan = plan_roll(
        &sources,
        &flags(&[(opted_in, true), (absent, false)]),
        None,
        &HashMap::new(),
        key,
        start,
        end,
        Utc::now(),
    );
    assert_eq!(plan.items[0].status, RollItemStatus::Carried);
    assert_eq!(
        plan.items[1].status,
        RollItemStatus::SkippedNotOptedIn
    );
    assert!(plan.items[1].new_objective_id.is_none());
    assert_eq!(plan.inserts.len(), 1);
}

#[test]
fn an_explicit_selection_overrides_the_flags_for_preview_and_confirmation() {
    let id = Uuid::from_u128(10);
    let sources = vec![RollSource {
        objective: objective(id, "No flag", None),
        key_results: vec![],
    }];
    let (key, start, end) = target();
    let plan = plan_roll(
        &sources,
        &flags(&[]),
        Some(&[id]),
        &HashMap::new(),
        key,
        start,
        end,
        Utc::now(),
    );
    assert_eq!(plan.items[0].status, RollItemStatus::Carried);
}

#[test]
fn an_archived_objective_stays_out_of_the_new_cycle() {
    let id = Uuid::from_u128(10);
    let mut archived = objective(id, "Old", None);
    archived.archived_at = Some(Utc::now());
    let sources = vec![RollSource {
        objective: archived,
        key_results: vec![],
    }];
    let (key, start, end) = target();
    let plan = plan_roll(
        &sources,
        &flags(&[(id, true)]),
        None,
        &HashMap::new(),
        key,
        start,
        end,
        Utc::now(),
    );
    assert_eq!(plan.items[0].status, RollItemStatus::SkippedArchived);
    assert!(plan.inserts.is_empty());
}

#[test]
fn a_child_points_at_the_copy_of_its_carried_parent_and_loses_it_otherwise() {
    let parent = Uuid::from_u128(10);
    let child = Uuid::from_u128(11);
    let sources = vec![
        RollSource {
            objective: objective(parent, "Parent", None),
            key_results: vec![],
        },
        RollSource {
            objective: objective(child, "Child", Some(parent)),
            key_results: vec![],
        },
    ];
    let (key, start, end) = target();

    let carried = plan_roll(
        &sources,
        &flags(&[(parent, true), (child, true)]),
        None,
        &HashMap::new(),
        key,
        start,
        end,
        Utc::now(),
    );
    let parent_copy = carried.inserts[0].objective.id;
    assert_eq!(carried.inserts[1].objective.parent_id, Some(parent_copy));

    let parent_skipped = plan_roll(
        &sources,
        &flags(&[(parent, false), (child, true)]),
        None,
        &HashMap::new(),
        key,
        start,
        end,
        Utc::now(),
    );
    assert!(parent_skipped.inserts[0].objective.parent_id.is_none());
}

#[test]
fn rolling_twice_is_idempotent() {
    let id = Uuid::from_u128(10);
    let sources = vec![RollSource {
        objective: objective(id, "Grow ARR", None),
        key_results: vec![key_result(id, 11)],
    }];
    let (key, start, end) = target();
    let first = plan_roll(
        &sources,
        &flags(&[(id, true)]),
        None,
        &HashMap::new(),
        key,
        start,
        end,
        Utc::now(),
    );
    let existing: HashMap<Uuid, Uuid> = first
        .inserts
        .iter()
        .map(|insert| (insert.source_id, insert.objective.id))
        .collect();
    let second = plan_roll(
        &sources,
        &flags(&[(id, true)]),
        None,
        &existing,
        key,
        start,
        end,
        Utc::now(),
    );
    assert_eq!(second.items[0].status, RollItemStatus::AlreadyCarried);
    assert_eq!(second.items[0].new_objective_id, Some(first.inserts[0].objective.id));
    assert!(second.inserts.is_empty(), "a second roll writes nothing");
}

#[test]
fn the_report_keeps_the_source_order() {
    let ids: Vec<Uuid> = (10..13).map(Uuid::from_u128).collect();
    let sources: Vec<RollSource> = ids
        .iter()
        .map(|id| RollSource {
            objective: objective(*id, &format!("Objective {id}"), None),
            key_results: vec![],
        })
        .collect();
    let carry = flags(&ids.iter().map(|id| (*id, true)).collect::<Vec<_>>());
    let (key, start, end) = target();
    let plan = plan_roll(&sources, &carry, None, &HashMap::new(), key, start, end, Utc::now());
    let reported: Vec<Uuid> = plan.items.iter().map(|item| item.objective_id).collect();
    assert_eq!(reported, ids);
}

#[test]
fn every_item_carries_a_machine_code() {
    for (status, code) in [
        (RollItemStatus::Carried, "carried"),
        (RollItemStatus::AlreadyCarried, "already_carried"),
        (RollItemStatus::SkippedNotOptedIn, "skipped_not_opted_in"),
        (RollItemStatus::SkippedArchived, "skipped_archived"),
        (RollItemStatus::SkippedNotInPeriod, "skipped_not_in_period"),
    ] {
        assert_eq!(status.as_code(), code);
    }
}
