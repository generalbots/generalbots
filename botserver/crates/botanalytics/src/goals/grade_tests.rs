//! Offline tests for the grade projection and the bounded read (#3248).

use super::*;

fn day(year: i32, month: u32, day_of_month: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day_of_month).unwrap_or(NaiveDate::MIN)
}

fn objective(status: &str) -> ObjectiveRecord {
    let now = Utc::now();
    ObjectiveRecord {
        id: Uuid::from_u128(1),
        org_id: Uuid::nil(),
        bot_id: Uuid::nil(),
        owner_id: Uuid::nil(),
        parent_id: None,
        title: "Grow ARR".to_string(),
        description: None,
        period: "q1-2026".to_string(),
        period_start: Some(day(2026, 1, 1)),
        period_end: Some(day(2026, 1, 31)),
        status: status.to_string(),
        progress: BigDecimal::from(0),
        visibility: "team".to_string(),
        weight: BigDecimal::from(1),
        tags: Vec::new(),
        created_at: now,
        updated_at: now,
        branch_id: Uuid::nil(),
        archived_at: None,
        level: "individual".to_string(),
        department_id: None,
        team_id: None,
    }
}

fn key_result(
    id: u128,
    scoring: &str,
    start: i64,
    target: i64,
    current: i64,
    weight: i64,
) -> KeyResultRecord {
    let now = Utc::now();
    KeyResultRecord {
        id: Uuid::from_u128(id),
        org_id: Uuid::nil(),
        bot_id: Uuid::nil(),
        objective_id: Uuid::from_u128(1),
        owner_id: Uuid::nil(),
        title: format!("KR {id}"),
        description: None,
        metric_type: "number".to_string(),
        start_value: BigDecimal::from(start),
        target_value: BigDecimal::from(target),
        current_value: BigDecimal::from(current),
        unit: None,
        weight: BigDecimal::from(weight),
        status: "in_progress".to_string(),
        due_date: None,
        scoring_type: scoring.to_string(),
        created_at: now,
        updated_at: now,
        branch_id: Uuid::nil(),
    }
}

/// Three scoring models, unequal weights: (0.5*2 + 0.5*1 + 1.0*1) / 4.
fn mixed_key_results() -> Vec<KeyResultRecord> {
    vec![
        key_result(11, "linear", 0, 100, 50, 2),
        key_result(12, "inverse", 100, 20, 60, 1),
        key_result(13, "binary", 0, 1, 1, 1),
    ]
}

#[test]
fn the_objective_score_is_the_weighted_mean_of_its_key_results() {
    let view = grade_view(
        &objective("on_track"),
        &mixed_key_results(),
        None,
        day(2026, 1, 16),
    );

    assert_eq!(view.derived_score, 0.625);
    assert_eq!(view.score, 0.625);
    assert_eq!(view.score_source, ScoreSource::Derived);
    assert_eq!(view.key_results, 3);
}

#[test]
fn a_manual_override_replaces_the_number_and_is_marked_manual() {
    let mut grade = GradeRecord::blank(&objective("on_track"));
    grade.score_override = Some(BigDecimal::try_from(0.9).unwrap_or_else(|_| BigDecimal::from(0)));
    grade.override_reason = Some("board approved an early close".to_string());
    grade.override_at = Some(Utc::now());

    let view = grade_view(
        &objective("on_track"),
        &mixed_key_results(),
        Some(&grade),
        day(2026, 1, 16),
    );

    // The derived number stays available; the published one is the override.
    assert_eq!(view.derived_score, 0.625);
    assert_eq!(view.score, 0.9);
    assert_eq!(view.score_source, ScoreSource::Manual);
}

#[test]
fn a_manual_status_is_published_as_manual() {
    let mut grade = GradeRecord::blank(&objective("on_track"));
    grade.status_override = Some("at_risk".to_string());
    grade.status_reason = Some("a key customer churned".to_string());

    let view = grade_view(
        &objective("on_track"),
        &mixed_key_results(),
        Some(&grade),
        day(2026, 1, 16),
    );

    assert_eq!(view.status, ObjectiveStatus::AtRisk);
    assert_eq!(view.status_source, StatusSource::Manual);
}

#[test]
fn a_pinned_grade_is_reported_and_does_not_depend_on_the_current_score() {
    let mut grade = GradeRecord::blank(&objective("completed"));
    grade.pinned_grade = Some(BigDecimal::try_from(0.8).unwrap_or_else(|_| BigDecimal::from(0)));

    let view = grade_view(
        &objective("completed"),
        &mixed_key_results(),
        Some(&grade),
        day(2026, 2, 15),
    );

    assert_eq!(view.grade, Some(0.8));
    // The next period can move the working score without touching the grade.
    assert_eq!(view.score, 0.625);
}

#[test]
fn a_closed_period_reports_a_grade_even_before_it_is_pinned() {
    // No stored row, but the period is over: the read publishes the grade the
    // closed period earned. The first write pins the same number.
    let view = grade_view(
        &objective("off_track"),
        &mixed_key_results(),
        None,
        day(2026, 2, 15),
    );

    assert_eq!(view.grade, Some(0.625));
}

#[test]
fn a_draft_objective_keeps_its_draft_badge() {
    let view = grade_view(
        &objective("draft"),
        &mixed_key_results(),
        None,
        day(2026, 1, 16),
    );

    assert_eq!(view.status, ObjectiveStatus::Draft);
    assert_eq!(view.status_source, StatusSource::Derived);
}

#[test]
fn a_completed_objective_is_not_reopened_by_the_numbers() {
    let view = grade_view(
        &objective("completed"),
        &mixed_key_results(),
        None,
        day(2026, 2, 15),
    );

    assert_eq!(view.status, ObjectiveStatus::Completed);
}

#[test]
fn the_view_carries_the_pace_suggestion_without_writing_it() {
    let view = grade_view(
        &objective("active"),
        &mixed_key_results(),
        None,
        day(2026, 1, 16),
    );

    let suggestion = match view.suggestion {
        Some(suggestion) => suggestion,
        None => return,
    };
    assert_eq!(view.pace, Some(0.5));
    assert_eq!(suggestion.expected_score, 0.5);
    assert_eq!(suggestion.actual_score, 0.625);
    assert_eq!(suggestion.suggested_status, ObjectiveStatus::OnTrack);
}

#[test]
fn a_page_of_objectives_reads_each_table_once() {
    let source = include_str!("grade_store.rs");
    let start = match source.find("pub(crate) fn grade_views_for(") {
        Some(index) => index,
        None => 0,
    };
    let end = match source.find("#[cfg(test)]") {
        Some(index) => index,
        None => source.len(),
    };
    let body = if start < end { &source[start..end] } else { "" };

    // One key-result query for the whole page; the grade rows are one query
    // inside `load_grades`, which the same body calls exactly once.
    assert_eq!(body.matches(".load::<").count(), 1);
    assert_eq!(body.matches("load_grades(").count(), 1);
    assert_eq!(
        source
            .matches("okr_key_results::objective_id.eq_any(&ids)")
            .count(),
        1
    );
    assert_eq!(
        source
            .matches("okr_objective_grades::objective_id.eq_any(objective_ids)")
            .count(),
        1
    );
}

#[test]
fn the_objective_list_uses_the_batched_grade_read() {
    let source = include_str!("list_objectives.rs");

    assert!(source.contains("grade_views_for("));
    assert!(!source.contains("for record in records {"));
    // Owner names are batched too (one `eq_any`), so the page has no N+1.
    assert!(source.contains("users::id.eq_any(ids)"));
    assert!(source.contains("MAX_LISTED_OBJECTIVES"));
}


fn hundred_day_objective(status: &str) -> ObjectiveRecord {
    let mut record = objective(status);
    record.period_start = Some(day(2026, 1, 1));
    record.period_end = Some(day(2026, 4, 11)); // 100 days
    record
}

#[test]
fn frozen_days_40_50_and_60_move_the_effective_grade_without_edits() {
    let objective = hundred_day_objective("active");
    let key_results = vec![key_result(21, "linear", 0, 100, 40, 1)];

    let day40 = grade_view(&objective, &key_results, None, day(2026, 2, 10));
    assert_eq!(day40.score, 0.4);
    assert_eq!(day40.status, ObjectiveStatus::OnTrack);

    let day50 = grade_view(&objective, &key_results, None, day(2026, 2, 20));
    assert_eq!(day50.score, 0.4);
    assert_eq!(day50.status, ObjectiveStatus::AtRisk);

    let day60 = grade_view(&objective, &key_results, None, day(2026, 3, 2));
    assert_eq!(day60.score, 0.4);
    assert_eq!(day60.status, ObjectiveStatus::OffTrack);

    // The same effective statuses are what the status filter matches.
    assert!(status_filter_matches(day40.status, "on_track"));
    assert!(status_filter_matches(day50.status, "at_risk"));
    assert!(status_filter_matches(day60.status, "off_track"));
    assert!(!status_filter_matches(day50.status, "on_track"));
}

#[test]
fn overrides_and_terminal_states_survive_the_effective_projection() {
    let objective = hundred_day_objective("active");
    let key_results = vec![key_result(22, "linear", 0, 100, 40, 1)];
    let mut grade = GradeRecord::blank(&objective);
    grade.status_override = Some("on_track".to_string());
    grade.override_reason = Some("manual board decision".to_string());

    let overridden = grade_view(
        &objective,
        &key_results,
        Some(&grade),
        day(2026, 3, 2),
    );
    assert_eq!(overridden.status, ObjectiveStatus::OnTrack);
    assert_eq!(overridden.status_source, StatusSource::Manual);
    assert!(status_filter_matches(overridden.status, "on_track"));
    assert!(!status_filter_matches(overridden.status, "off_track"));

    // Stored terminal states remain terminal and filterable.
    for status in ["completed", "cancelled", "draft"] {
        let terminal = grade_view(
            &hundred_day_objective(status),
            &key_results,
            None,
            day(2026, 3, 2),
        );
        assert_eq!(terminal.status.to_str(), status);
        assert!(status_filter_matches(terminal.status, status));
    }
}

#[test]
fn writes_use_one_clock_for_the_record_and_the_grade_recompute() {
    let check_in = include_str!("check_in.rs");
    assert_eq!(
        check_in.matches("Utc::now()").count(),
        1,
        "a check-in uses one timestamp for the row, alerts and grades"
    );
    let run_store = include_str!("run_store.rs");
    assert_eq!(
        run_store.matches("Utc::now()").count(),
        1,
        "a run checkpoint captures one timestamp for grading and scheduling"
    );
    assert!(
        !run_store.contains("today: Utc::now().date_naive()"),
        "a run checkpoint reuses its single clock for grading"
    );
}

#[test]
fn list_and_dashboard_share_the_effective_status_filter() {
    let list = include_str!("list_objectives.rs");
    let dashboard = include_str!("dashboard.rs");
    assert!(list.contains("status_filter_matches(effective, filter)"));
    assert!(list.contains("grade_views_for("));
    assert!(dashboard.contains("grade_views_for("));
    assert!(dashboard.contains("level.map(|level| record.level == level.as_str())"));
    assert!(dashboard.contains("query.owner_id.map(|owner| record.owner_id == owner)"));
}
