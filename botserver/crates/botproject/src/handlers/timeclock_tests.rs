//! #4533 — restricted projects refuse Timeclock link writes by scope and role.

use super::*;
use crate::import::{ImportFormat, ImportOptions, ProjectImportService};
use crate::timeclock_types::ConfirmTimeclockLinkRequest;

const XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>Timeclock restricted project</Name>
  <StartDate>2026-09-01T08:00:00</StartDate>
  <MinutesPerDay>480</MinutesPerDay>
  <Tasks>
    <Task><UID>1</UID><Name>Build</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-01T08:00:00</Start><Finish>2026-09-01T17:00:00</Finish><Duration>PT8H</Duration></Task>
  </Tasks>
</Project>"#;

fn caller(org: Uuid, user_id: Uuid) -> AuthenticatedUser {
    AuthenticatedUser::new(user_id, "timeclock-reviewer".into()).with_organization(org)
}

async fn stored_project(service: &ProjectService, org: Uuid, owner: Uuid) -> Project {
    let imported = ProjectImportService::new()
        .import(
            XML.as_bytes(),
            ImportOptions {
                format: ImportFormat::MsProjectXml,
                organization_id: org,
                owner_id: owner,
                ..ImportOptions::default()
            },
        )
        .expect("fixture imports");
    service
        .import_data_durable(imported)
        .await
        .expect("fixture stored")
        .project
}

fn link_request(activity_id: Uuid, base_revision: u64) -> ConfirmTimeclockLinkRequest {
    ConfirmTimeclockLinkRequest {
        source_task_id: Uuid::from_u128(1001),
        activity_id,
        base_revision: Some(base_revision),
    }
}

#[tokio::test]
async fn link_confirmation_requires_authorized_project_scope_and_write_role() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let project = stored_project(&service, org, owner).await;
    let activity = service
        .get_tasks_for_project(project.id)
        .await
        .first()
        .map(|task| task.id)
        .expect("fixture task");

    let outsider = caller(Uuid::new_v4(), Uuid::new_v4());
    let denied = confirm_timeclock_link(
        State(service.clone()),
        Extension(outsider),
        axum::http::HeaderMap::new(),
        Path(project.id),
        Json(link_request(activity, project.revision)),
    )
    .await
    .expect_err("cross-organization link refused");
    assert_eq!(denied.0, StatusCode::FORBIDDEN);

    let viewer = caller(org, Uuid::new_v4());
    let read_only = confirm_timeclock_link(
        State(service.clone()),
        Extension(viewer.clone()),
        axum::http::HeaderMap::new(),
        Path(project.id),
        Json(link_request(activity, project.revision)),
    )
    .await
    .expect_err("project viewer cannot write a link");
    assert_eq!(read_only.0, StatusCode::FORBIDDEN);
    let untouched = service.get_project(project.id).await.expect("project");
    assert_eq!(untouched.revision, project.revision);
    assert_eq!(untouched.id, project.id);

    let owner_user = caller(org, owner);
    let unscoped = confirm_timeclock_link(
        State(service.clone()),
        Extension(owner_user.clone()),
        axum::http::HeaderMap::new(),
        Path(project.id),
        Json(link_request(activity, project.revision)),
    )
    .await
    .expect_err("missing branch cannot authorize links");
    assert_eq!(unscoped.0, StatusCode::FORBIDDEN);

    let save = |id, present| super::timeclock::save_verified_link(
        &service, &owner_user, project.id, link_request(id, project.revision), present,
    );
    let unavailable = save(activity, false).await.expect_err("unknown or foreign task");
    assert_eq!(unavailable.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(unavailable.1.0["code"], "timeclock_source_unavailable");
    let missing_activity = save(Uuid::new_v4(), true).await.expect_err("missing activity");
    assert_eq!(missing_activity.0, StatusCode::UNPROCESSABLE_ENTITY);
    let confirmed = save(activity, true).await.expect("owner confirms explicit link");
    assert_eq!(confirmed.0["link"]["active"], serde_json::json!(true));
    assert_eq!(confirmed.0["durable"], serde_json::json!(true));
    assert_eq!(confirmed.0["idempotent"], serde_json::json!(false));
    let visible = get_tasks(State(service.clone()), Extension(viewer.clone()), Path(project.id))
        .await.expect("viewer can read project activities");
    assert!(visible.0.iter().all(|item| item.meta.timeclock_links.is_empty()));
    let detail = get_project_task(State(service.clone()), Extension(viewer), Path(activity))
        .await.expect("viewer can read the activity");
    assert!(detail.0.meta.timeclock_links.is_empty());
    let editable = get_project_task(State(service.clone()), Extension(owner_user.clone()), Path(activity))
        .await.expect("owner can still review the link");
    assert_eq!(editable.0.meta.timeclock_links.len(), 1);
    let task = service.get_task(activity).await.expect("activity");
    assert!(task
        .meta
        .timeclock_links
        .iter()
        .any(|link| link.active && link.activity_id == activity));
}

#[tokio::test]
async fn project_owner_without_verified_branch_scope_cannot_preview_or_apply() {
    use crate::timeclock_types::{ApplyTimeclockActualsRequest, TimeclockPreviewQuery};
    use axum::http::HeaderMap;

    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let project = stored_project(&service, org, owner).await;

    let preview = get_timeclock_actuals(
        State(service.clone()),
        Extension(caller(org, owner)),
        HeaderMap::new(),
        Path(project.id),
        Query(TimeclockPreviewQuery { workday: None }),
    )
    .await
    .expect_err("missing scope is an authorization failure");
    assert_eq!(preview.0, StatusCode::FORBIDDEN);

    let apply = apply_timeclock_actuals(
        State(service),
        Extension(caller(org, owner)),
        HeaderMap::new(),
        Path(project.id),
        Json(ApplyTimeclockActualsRequest {
            workday: None,
            status_date: None,
            base_revision: Some(project.revision),
        }),
    )
    .await
    .expect_err("missing scope cannot authorize a write");
    assert_eq!(apply.0, StatusCode::FORBIDDEN);
}
