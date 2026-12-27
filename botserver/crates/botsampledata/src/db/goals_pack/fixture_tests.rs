//! Offline acceptance tests for the Goals MVP fixture (#4744).
//!
//! No database is needed: the seed writes exactly the rows these pure helpers
//! describe, and every fixture id derives from the deterministic namespace so a
//! rerun targets the same sql rows.

use super::*;
use chrono::{Duration, NaiveDate};

fn fixed_today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 8, 10).unwrap_or(NaiveDate::MIN)
}

fn off_track(pack: &GoalPack) -> Option<&PackKeyResult> {
    pack.objectives
        .iter()
        .flat_map(|objective| objective.key_results.iter())
        .find(|key_result| is_off_track(key_result))
}

#[test]
fn fixture_has_exactly_one_off_track_overdue_key_result() {
    let pack = clothing_retailer_pack();
    let count = pack
        .objectives
        .iter()
        .flat_map(|objective| objective.key_results.iter())
        .filter(|key_result| is_off_track(key_result))
        .count();
    assert_eq!(count, 1);
    let key_result = match off_track(&pack) {
        Some(value) => value,
        None => return,
    };
    let season = season_window(fixed_today());
    let state = key_result_fixture_state(key_result, &season);
    assert_eq!(state.status, OFF_TRACK_STATUS);
    assert!(state.due_date < fixed_today());
    assert_eq!(
        state.due_date,
        season.start + Duration::days(OFF_TRACK_DUE_OFFSET_DAYS)
    );
    let last = match state.check_ins.last() {
        Some(value) => value,
        None => return,
    };
    assert_eq!(last.offset_days, OFF_TRACK_CHECK_IN_OFFSETS[1]);
    let last_date = season.start + Duration::days(last.offset_days);
    assert!((fixed_today() - last_date).num_days() >= 14);
    assert!(last.blockers.is_some());
    assert_eq!(last.confidence, "low");
}

#[test]
fn every_pack_key_result_has_a_recent_deterministic_check_in_history() {
    let pack = clothing_retailer_pack();
    let season = season_window(fixed_today());
    for objective in &pack.objectives {
        for key_result in &objective.key_results {
            let state = key_result_fixture_state(key_result, &season);
            assert_eq!(state.check_ins.len(), 2);
            assert!(state.check_ins[0].offset_days < state.check_ins[1].offset_days);
            let last = &state.check_ins[1];
            assert!((last.new_value - key_result.current_value).abs() < 1e-9);
            if is_off_track(key_result) {
                assert_eq!(state.status, "at_risk");
                assert!(state.due_date < fixed_today());
            } else {
                assert_eq!(state.status, "in_progress");
                assert_eq!(state.due_date, season.end);
                let last_date = season.start + Duration::days(last.offset_days);
                assert!((fixed_today() - last_date).num_days() < 14);
            }
        }
    }
}

#[test]
fn fixture_ids_are_stable_and_distinct_per_row() {
    let pack = clothing_retailer_pack();
    let season = season_window(fixed_today());
    let key_result = match off_track(&pack) {
        Some(value) => value,
        None => return,
    };
    let state = key_result_fixture_state(key_result, &season);
    let first = fixture_id(
        "checkin",
        &format!(
            "branch:{}:{}",
            key_result.title, state.check_ins[0].offset_days
        ),
    );
    let second = fixture_id(
        "checkin",
        &format!(
            "branch:{}:{}",
            key_result.title, state.check_ins[0].offset_days
        ),
    );
    let next = fixture_id(
        "checkin",
        &format!(
            "branch:{}:{}",
            key_result.title, state.check_ins[1].offset_days
        ),
    );
    assert_eq!(first, second);
    assert_ne!(first, next);
    assert_ne!(fixture_id("task", "x"), fixture_id("project", "x"));
}

#[test]
fn fixture_comments_target_real_pack_rows_and_validate() {
    let pack = clothing_retailer_pack();
    assert_eq!(validate_fixture(&pack), Ok(()));
    let comments = pack_comments(&pack);
    assert_eq!(comments.len(), 2);
    let objective_titles: Vec<&str> = pack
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
    let mut objective_comments = 0;
    let mut key_result_comments = 0;
    for comment in &comments {
        assert!(!comment.content.trim().is_empty());
        match &comment.target {
            FixtureCommentTarget::Objective(title) => {
                objective_comments += 1;
                assert!(objective_titles.contains(&title.as_str()));
            }
            FixtureCommentTarget::KeyResult(title) => {
                key_result_comments += 1;
                assert!(key_result_titles.contains(&title.as_str()));
            }
        }
    }
    assert_eq!(objective_comments, 1);
    assert_eq!(key_result_comments, 1);
}

#[test]
fn fixture_links_target_the_company_objective() {
    let pack = clothing_retailer_pack();
    let objective_title = match link_objective_title(&pack) {
        Some(value) => value,
        None => return,
    };
    let sell_through = match pack
        .objectives
        .iter()
        .find(|objective| objective.focus == Focus::SellThrough)
    {
        Some(value) => value,
        None => return,
    };
    assert_eq!(objective_title, sell_through.title);
    assert!(!FIXTURE_TASK_TITLE.trim().is_empty());
    assert!(!FIXTURE_PROJECT_NAME.trim().is_empty());
}

#[test]
fn validation_refuses_a_pack_without_the_off_track_fixture() {
    let mut pack = clothing_retailer_pack();
    for objective in &mut pack.objectives {
        for key_result in &mut objective.key_results {
            if is_off_track(key_result) {
                key_result.title = "Renamed key result".to_string();
            }
        }
    }
    let error = match validate_fixture(&pack) {
        Ok(()) => String::new(),
        Err(error) => error,
    };
    assert!(error.contains("off-track"), "{error}");
}
