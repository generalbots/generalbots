//! Durable confirm/reopen and static route guard regressions for #4828.
use super::gantt_schedule_test_support::*;
use super::*;

use crate::service::test_store::TestSnapshotStore;
use crate::types::ProjectSettings;

#[tokio::test]
async fn confirm_applies_durably_and_reopens_from_snapshot() {
    let store = Arc::new(TestSnapshotStore::new());
    let service = Arc::new(ProjectService::with_test_store(store.clone()));
    let org = Uuid::new_v4();
    let user = caller(org);
    let (project, task) =
        stored_fixture(&service, org, user.user_id, ProjectSettings::default()).await;

    let request = GanttScheduleChangeRequest {
        task_uid: Some(7),
        proposed_start_date: Some(date("2026-09-09")),
        proposed_end_date: Some(date("2026-09-10")),
        confirm: Some(true),
        base_revision: Some(2),
        ..GanttScheduleChangeRequest::default()
    };
    let Json(applied) = change(&service, &user, project.id, task.id, request)
        .await
        .expect("confirm applies");
    assert!(applied.accepted);
    assert!(!applied.refused);
    assert!(applied.applied);
    assert!(applied.durable);
    assert!(!applied.preview_only);
    assert!(!applied.requires_explicit_commit);
    assert_eq!(applied.mode, "confirm");
    assert_eq!(applied.base_revision, 2);
    assert_eq!(applied.resulting_revision, Some(3));
    assert_eq!(applied.old.start_date, date("2026-09-07"));
    assert_eq!(applied.old.end_date, date("2026-09-08"));
    assert_eq!(applied.new.start_date, date("2026-09-09"));
    assert_eq!(applied.new.end_date, date("2026-09-10"));
    assert_eq!(applied.new.duration_days, 2);
    assert_eq!(applied.task.as_ref().map(|saved| saved.start_date), Some(date("2026-09-09")));
    assert_eq!(store.snapshot_revision(org), Some(3));

    let reopened = Arc::new(ProjectService::with_test_store(store.clone()));
    reopened.load_from_db().await;
    let reopened_project = reopened.get_project(project.id).await.expect("project reopened");
    let reopened_task = reopened.get_task(task.id).await.expect("task reopened");
    assert_eq!(reopened_project.revision, 3);
    assert_eq!(reopened_task.start_date, date("2026-09-09"));
    assert_eq!(reopened_task.end_date, date("2026-09-10"));
    assert_eq!(reopened_task.duration_days, 2);

    let stale = GanttScheduleChangeRequest {
        proposed_start_date: Some(date("2026-09-14")),
        proposed_end_date: Some(date("2026-09-15")),
        confirm: Some(true),
        base_revision: Some(2),
        ..GanttScheduleChangeRequest::default()
    };
    let (status, body) = error_body(
        change(&reopened, &user, project.id, task.id, stale)
            .await
            .expect_err("stale confirm after reopen refused"),
    );
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], serde_json::json!("revision_conflict"));
    assert_eq!(body["current_revision"], serde_json::json!(3));
    assert_eq!(
        reopened.get_task(task.id).await.expect("task").start_date,
        date("2026-09-09")
    );
    assert_eq!(reopened.get_project(project.id).await.expect("project").revision, 3);

    let delta_preview = GanttScheduleChangeRequest {
        day_delta: Some(1),
        base_revision: Some(3),
        ..GanttScheduleChangeRequest::default()
    };
    let Json(preview) = change(&reopened, &user, project.id, task.id, delta_preview)
        .await
        .expect("delta preview");
    assert!(preview.accepted);
    assert!(!preview.applied);
    assert_eq!(preview.new.start_date, date("2026-09-10"));
    assert_eq!(preview.new.end_date, date("2026-09-11"));
    assert_eq!(
        reopened.get_task(task.id).await.expect("task").start_date,
        date("2026-09-09")
    );
}

#[test]
fn schedule_change_routes_are_registered_on_api_and_canonical_paths() {
    let lib = include_str!("../lib.rs");
    assert!(lib.contains("\"/projects/:project_id/tasks/:task_id/schedule-change\""));
    assert!(lib.contains("\"/api/projects/:project_id/tasks/:task_id/schedule-change\""));
    assert!(lib.matches("post(schedule_task_change)").count() >= 2);
}
