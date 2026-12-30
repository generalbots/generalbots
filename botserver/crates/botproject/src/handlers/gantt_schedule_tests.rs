//! Handler regressions for #4828 server-side Gantt schedule preview/confirm.
use super::gantt_schedule_test_support::*;
use super::*;

use crate::types::{ProjectSettings, TaskConstraintType};

#[tokio::test]
async fn preview_accepts_standard_days_and_never_mutates() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let user = caller(org);
    let (project, task) = stored_fixture(&service, org, user.user_id, ProjectSettings::default()).await;

    // botooxml::gantt::WorkCalendar::standard(): days 0-2 (Mon-Wed) work.
    for day in 0..=2_i64 {
        let request = GanttScheduleChangeRequest {
            task_uid: Some(7),
            proposed_start_day: Some(day),
            proposed_end_day: Some(day + 1),
            base_revision: Some(2),
            ..GanttScheduleChangeRequest::default()
        };
        let Json(preview) = change(&service, &user, project.id, task.id, request)
            .await
            .expect("standard day preview");
        assert!(preview.accepted, "day {day} accepted");
        assert!(!preview.refused, "day {day} not refused");
        assert!(!preview.applied, "day {day} preview only");
        assert!(preview.preview_only);
        assert!(preview.requires_explicit_commit);
        assert!(!preview.durable);
        assert_eq!(preview.mode, "preview");
        assert_eq!(preview.task_uid, 7);
        assert_eq!(preview.old.start_date, date("2026-09-07"));
        assert_eq!(preview.old.end_date, date("2026-09-08"));
        assert_eq!(preview.new.start_day, day);
        assert_eq!(preview.new.end_day, day + 1);
        assert_eq!(preview.new.start_date, date("1970-01-05") + chrono::Duration::days(day));
        assert!(preview.refusal.is_none());
        assert_eq!(preview.code, None);
        assert_eq!(preview.resulting_revision, None);
        assert!(preview.task.is_none());
        assert_eq!(preview.calendar.working_weekdays, [true, true, true, true, true, false, false]);
        assert_unchanged(&service, project.id, task.id, 2, "2026-09-07", "2026-09-08").await;
    }
}

#[tokio::test]
async fn preview_refusals_match_botooxml_rules_without_mutation() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let user = caller(org);
    let (project, task) = stored_fixture(&service, org, user.user_id, ProjectSettings::default()).await;

    let weekend = GanttScheduleChangeRequest {
        proposed_start_day: Some(5),
        proposed_end_day: Some(6),
        base_revision: Some(2),
        ..GanttScheduleChangeRequest::default()
    };
    let Json(refused) = change(&service, &user, project.id, task.id, weekend)
        .await
        .expect("weekend preview response");
    assert!(refused.refused);
    assert!(!refused.accepted);
    assert!(!refused.applied);
    assert_eq!(refused.code.as_deref(), Some("non_working_start"));
    assert_eq!(refused.refusal.as_ref().map(|item| item.code.as_str()), Some("non_working_start"));
    assert_unchanged(&service, project.id, task.id, 2, "2026-09-07", "2026-09-08").await;

    let holiday = GanttScheduleChangeRequest {
        proposed_start_day: Some(0),
        proposed_end_day: Some(1),
        calendar: Some(GanttScheduleCalendarInput {
            working_weekdays: None,
            holidays: Some(vec![0]),
        }),
        base_revision: Some(2),
        ..GanttScheduleChangeRequest::default()
    };
    let Json(refused) = change(&service, &user, project.id, task.id, holiday)
        .await
        .expect("holiday preview response");
    assert_eq!(refused.code.as_deref(), Some("non_working_start"));
    assert!(refused.calendar.holidays.contains(&0));
    assert_unchanged(&service, project.id, task.id, 2, "2026-09-07", "2026-09-08").await;

    let custom_closed = GanttScheduleChangeRequest {
        proposed_start_day: Some(0),
        proposed_end_day: Some(1),
        working_weekdays: Some([false, true, true, true, true, false, false]),
        base_revision: Some(2),
        ..GanttScheduleChangeRequest::default()
    };
    let Json(refused) = change(&service, &user, project.id, task.id, custom_closed)
        .await
        .expect("custom workweek preview response");
    assert_eq!(refused.code.as_deref(), Some("non_working_start"));
    assert_unchanged(&service, project.id, task.id, 2, "2026-09-07", "2026-09-08").await;

    let reversed = GanttScheduleChangeRequest {
        proposed_start_day: Some(3),
        proposed_end_day: Some(2),
        base_revision: Some(2),
        ..GanttScheduleChangeRequest::default()
    };
    let Json(refused) = change(&service, &user, project.id, task.id, reversed)
        .await
        .expect("reversed preview response");
    assert_eq!(refused.code.as_deref(), Some("invalid_range"));
    assert_eq!(refused.refusal.as_ref().map(|item| item.code.as_str()), Some("invalid_range"));
    assert_unchanged(&service, project.id, task.id, 2, "2026-09-07", "2026-09-08").await;

    let mut unsupported = service.get_task(task.id).await.expect("task");
    unsupported.meta.constraint_type = Some(TaskConstraintType::FinishNoLaterThan);
    unsupported.meta.constraint_date = Some(date("2026-09-10"));
    service
        .update_task_durable(unsupported, Some(2))
        .await
        .expect("constraint update")
        .expect("updated");
    let constrained = GanttScheduleChangeRequest {
        proposed_start_day: Some(1),
        proposed_end_day: Some(2),
        base_revision: Some(3),
        ..GanttScheduleChangeRequest::default()
    };
    let Json(refused) = change(&service, &user, project.id, task.id, constrained)
        .await
        .expect("unsupported constraint preview response");
    assert_eq!(refused.code.as_deref(), Some("unsupported_constraint"));
    assert_eq!(refused.refusal.as_ref().map(|item| item.code.as_str()), Some("unsupported_constraint"));
    assert_unchanged(&service, project.id, task.id, 3, "2026-09-07", "2026-09-08").await;

    let mut missing_date = service.get_task(task.id).await.expect("task");
    missing_date.meta.constraint_type = Some(TaskConstraintType::MustStartOn);
    missing_date.meta.constraint_date = None;
    service
        .update_task_durable(missing_date, Some(3))
        .await
        .expect("constraint update")
        .expect("updated");
    let constrained = GanttScheduleChangeRequest {
        proposed_start_day: Some(1),
        proposed_end_day: Some(2),
        base_revision: Some(4),
        ..GanttScheduleChangeRequest::default()
    };
    let Json(refused) = change(&service, &user, project.id, task.id, constrained)
        .await
        .expect("missing constraint date preview response");
    assert_eq!(refused.code.as_deref(), Some("unsupported_constraint"));
    assert_unchanged(&service, project.id, task.id, 4, "2026-09-07", "2026-09-08").await;
}

#[tokio::test]
async fn confirm_rejects_auth_stale_and_unsafe_with_zero_mutation() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let user = caller(org);
    let (project, task) = stored_fixture(&service, org, user.user_id, ProjectSettings::default()).await;

    let intruder = caller(Uuid::new_v4());
    let request = GanttScheduleChangeRequest {
        proposed_start_day: Some(1),
        proposed_end_day: Some(2),
        confirm: Some(true),
        base_revision: Some(2),
        ..GanttScheduleChangeRequest::default()
    };
    let (status, body) = error_body(
        change(&service, &intruder, project.id, task.id, request)
            .await
            .expect_err("cross tenant refused"),
    );
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"], serde_json::json!("Forbidden"));

    let anonymous = AuthenticatedUser::new(Uuid::nil(), "anonymous".into());
    let request = GanttScheduleChangeRequest {
        proposed_start_day: Some(1),
        proposed_end_day: Some(2),
        confirm: Some(true),
        base_revision: Some(2),
        ..GanttScheduleChangeRequest::default()
    };
    let (status, body) = error_body(
        change(&service, &anonymous, project.id, task.id, request)
            .await
            .expect_err("anonymous refused"),
    );
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"], serde_json::json!("Forbidden"));

    let missing_base = GanttScheduleChangeRequest {
        proposed_start_day: Some(1),
        proposed_end_day: Some(2),
        confirm: Some(true),
        ..GanttScheduleChangeRequest::default()
    };
    let (status, body) = error_body(
        change(&service, &user, project.id, task.id, missing_base)
            .await
            .expect_err("missing base revision refused"),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], serde_json::json!("base_revision_required"));

    let stale = GanttScheduleChangeRequest {
        proposed_start_day: Some(1),
        proposed_end_day: Some(2),
        confirm: Some(true),
        base_revision: Some(1),
        ..GanttScheduleChangeRequest::default()
    };
    let (status, body) = error_body(
        change(&service, &user, project.id, task.id, stale)
            .await
            .expect_err("stale revision refused"),
    );
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], serde_json::json!("revision_conflict"));
    assert_eq!(body["expected_revision"], serde_json::json!(1));
    assert_eq!(body["current_revision"], serde_json::json!(2));
    assert_eq!(body["durable"], serde_json::json!(false));

    let wrong_uid = GanttScheduleChangeRequest {
        task_uid: Some(99),
        proposed_start_day: Some(1),
        proposed_end_day: Some(2),
        confirm: Some(true),
        base_revision: Some(2),
        ..GanttScheduleChangeRequest::default()
    };
    let (status, body) = error_body(
        change(&service, &user, project.id, task.id, wrong_uid)
            .await
            .expect_err("task uid mismatch refused"),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], serde_json::json!("task_uid_mismatch"));

    let weekend = GanttScheduleChangeRequest {
        proposed_start_day: Some(5),
        proposed_end_day: Some(6),
        confirm: Some(true),
        base_revision: Some(2),
        ..GanttScheduleChangeRequest::default()
    };
    let (status, body) = error_body(
        change(&service, &user, project.id, task.id, weekend)
            .await
            .expect_err("unsafe confirm refused"),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], serde_json::json!("non_working_start"));
    assert_eq!(body["refused"], serde_json::json!(true));
    assert_eq!(body["applied"], serde_json::json!(false));
    assert_eq!(body["durable"], serde_json::json!(false));
    assert_unchanged(&service, project.id, task.id, 2, "2026-09-07", "2026-09-08").await;

    let reversed = GanttScheduleChangeRequest {
        proposed_start_day: Some(3),
        proposed_end_day: Some(2),
        confirm: Some(true),
        base_revision: Some(2),
        ..GanttScheduleChangeRequest::default()
    };
    let (status, body) = error_body(
        change(&service, &user, project.id, task.id, reversed)
            .await
            .expect_err("reversed confirm refused"),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], serde_json::json!("invalid_range"));
    assert_unchanged(&service, project.id, task.id, 2, "2026-09-07", "2026-09-08").await;

    let conflicting_flags = GanttScheduleChangeRequest {
        proposed_start_day: Some(1),
        proposed_end_day: Some(2),
        confirm: Some(true),
        dry_run: Some(true),
        base_revision: Some(2),
        ..GanttScheduleChangeRequest::default()
    };
    let (status, body) = error_body(
        change(&service, &user, project.id, task.id, conflicting_flags)
            .await
            .expect_err("conflicting flags refused"),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], serde_json::json!("invalid_request"));
    assert_unchanged(&service, project.id, task.id, 2, "2026-09-07", "2026-09-08").await;
}
