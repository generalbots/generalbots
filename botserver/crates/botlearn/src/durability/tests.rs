use std::collections::HashSet;

use axum::http::StatusCode;
use serde_json::json;
use uuid::Uuid;

use super::*;
use crate::types::LessonOutline;

fn lesson(course_id: Uuid, order: i32) -> LessonOutline {
    LessonOutline {
        id: Uuid::new_v4(),
        course_id,
        title: format!("Lesson {order}"),
        content: format!("Content {order}"),
        lesson_order: order,
        duration_minutes: 12,
    }
}

fn three_lessons() -> (Uuid, Vec<LessonOutline>) {
    let course_id = Uuid::new_v4();
    let lessons = (1..=3).map(|order| lesson(course_id, order)).collect();
    (course_id, lessons)
}

#[test]
fn three_lesson_course_continues_at_lesson_two_with_one_completion() {
    let (_, lessons) = three_lessons();
    let first = &lessons[0];
    let second = &lessons[1];
    let mut completed = HashSet::new();
    completed.insert(first.id);

    let after_first = next_lesson(&lessons, &completed, first, true);
    assert_eq!(after_first, Some(second.id));

    let progress = build_progress(&lessons, &completed, after_first);
    assert_eq!(progress.lesson_count, 3);
    assert_eq!(progress.lessons_completed, 1);
    assert_eq!(progress.current_lesson_id, Some(second.id));
    assert_eq!(progress.current_lesson_order, Some(2));
    assert!((progress.percent - 100.0 / 3.0).abs() < 0.01);
    assert!(progress.lessons[0].completed);
    assert!(progress.lessons[1].current);
    assert!(!progress.lessons[1].completed);
}

#[test]
fn repeating_a_completion_keeps_one_completion_and_position() {
    let (_, lessons) = three_lessons();
    let first = &lessons[0];
    let second = &lessons[1];
    let mut completed = HashSet::new();
    assert!(completed.insert(first.id));
    assert!(!completed.insert(first.id));
    let current = next_lesson(&lessons, &completed, first, true);
    assert_eq!(current, Some(second.id));

    let progress = build_progress(&lessons, &completed, current);
    assert_eq!(progress.lessons_completed, 1);
    assert_eq!(progress.lessons.iter().filter(|item| item.completed).count(), 1);
    assert_eq!(progress.current_lesson_id, Some(second.id));
}

#[test]
fn opening_a_lesson_moves_continue_without_completing_it() {
    let (_, lessons) = three_lessons();
    let third = &lessons[2];
    let completed = HashSet::new();
    let current = next_lesson(&lessons, &completed, third, false);
    assert_eq!(current, Some(third.id));
    let progress = build_progress(&lessons, &completed, current);
    assert_eq!(progress.lessons_completed, 0);
    assert_eq!(progress.current_lesson_order, Some(3));
}

#[test]
fn finishing_every_lesson_clears_continue_after_the_last_lesson() {
    let (_, lessons) = three_lessons();
    let last = &lessons[2];
    let completed: HashSet<Uuid> = lessons.iter().map(|item| item.id).collect();
    assert_eq!(next_lesson(&lessons, &completed, last, true), None);
    let progress = build_progress(&lessons, &completed, None);
    assert_eq!(progress.lessons_completed, 3);
    assert_eq!(progress.percent, 100.0);
    assert_eq!(progress.current_lesson_id, None);
}

#[test]
fn progress_percent_handles_an_empty_course() {
    assert_eq!(progress_percent(0, 0), 0.0);
    assert_eq!(progress_percent(1, 4), 25.0);
}

#[test]
fn summary_reports_real_zeroes_and_marks_unmeasured_metrics_unavailable() {
    let user_id = Uuid::new_v4();
    let value = progress_summary_value(user_id, 0.0, 0, 0, 3);
    assert_eq!(value["user_id"], json!(user_id));
    assert_eq!(value["courses_completed"], json!(0));
    assert_eq!(value["courses_in_progress"], json!(0));
    assert_eq!(value["courses_total"], json!(3));
    assert_eq!(value["hours_learned"], json!(0.0));
    assert!(value["courses_completed"].is_number());
    assert!(value["hours_learned"].is_number());
    assert!(value["streak"].is_null());
    assert!(value["longest_streak"].is_null());
    assert!(value["avg_session"].is_null());
    assert!(value["badges"].is_null());
    assert_eq!(
        value["unavailable"],
        json!(["streak", "longest_streak", "avg_session", "badges"])
    );
}

#[test]
fn summary_preserves_measured_counts_and_hours() {
    let value = progress_summary_value(Uuid::new_v4(), 1.5, 2, 1, 4);
    assert_eq!(value["courses_completed"], json!(2));
    assert_eq!(value["courses_in_progress"], json!(1));
    assert_eq!(value["courses_total"], json!(4));
    assert_eq!(value["hours_learned"], json!(1.5));
}

#[test]
fn failed_writes_map_to_service_unavailable() {
    let error = LearnError::from(diesel::result::Error::RollbackTransaction);
    assert_eq!(error.into_http().0, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        LearnError::BadRequest("bad".to_string()).into_http().0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        LearnError::NotFound("missing".to_string()).into_http().0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        LearnError::Conflict("conflict".to_string()).into_http().0,
        StatusCode::CONFLICT
    );
}
