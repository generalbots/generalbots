pub(crate) mod acceleration;
pub mod export;
pub mod export_download_filename;
pub mod fixture;
pub mod gantt_adapter;
pub mod gantt_compare;
pub mod import;
pub mod milestone_report;
pub mod project_xml_patch;
pub mod reporting;
pub mod retained_source;
pub mod revision;
pub mod task_xml_rename;
pub mod timeclock;
mod timeclock_group;
pub mod timeclock_types;
pub mod tracking;
mod types;
mod service;
pub(crate) mod analysis;
mod handlers;
mod resource_units;
mod work_time;

pub use types::*;
pub use retained_source::*;
pub use task_xml_rename::*;
pub use resource_units::*;
pub use milestone_report::*;
pub use reporting::*;
pub use tracking::*;
pub use timeclock::*;
pub use timeclock_types::*;
pub use acceleration::*;
pub use fixture::*;
pub use service::{
    merge_published_items, register_live_service, sync_registered_services_from_db, ProjectService,
    ProjectStoreError, PublishedMergeOutcome,
};
pub use import::{ConflictResolution, ImportFormat, ImportOptions, ProjectImportService};

use botsecurity_core::upload_policy;
use axum::{
    routing::{delete, get, post, put},
    Router,
};
use std::sync::Arc;

use crate::handlers::*;

pub fn configure(service: Arc<ProjectService>) -> Router<Arc<ProjectService>> {
    register_live_service(&service);
    Router::new()
        .route("/projects", get(list_projects).post(create_project))
        .route(
            "/projects/:project_id",
            get(get_project).put(update_project),
        )
        .route("/projects/:project_id/status", post(update_project_status))
        .route("/projects/:project_id", delete(delete_project))
        .route("/projects/:project_id/tasks", post(create_task))
        .route("/projects/:project_id/tasks", get(get_tasks))
        .route("/project-tasks/:task_id", get(get_project_task))
        .route("/projects/:project_id/gantt", get(get_gantt_chart))
        .route("/projects/:project_id/timeline", get(get_timeline))
        .route("/projects/:project_id/critical-path", get(get_critical_path))
        .route("/tasks/:task_id/progress", put(update_task_progress))
        .route("/tasks/:task_id/dependencies", post(add_dependency))
        .route(
            "/tasks/:task_id/dependencies/remove",
            post(remove_dependency),
        )
        .route("/tasks/:task_id/assign", post(assign_resource))
        .route("/tasks/:task_id/assignments", get(list_assignments))
        .route(
            "/tasks/:task_id/assignments/remove",
            post(remove_assignment),
        )
        .route(
            "/projects/:project_id/assignments",
            get(list_project_assignments),
        )
        .route("/tasks/:task_id", delete(delete_task))
        .route("/tasks/:task_id", put(update_task))
        .route("/tasks/:task_id/tracking", put(update_task_tracking))
        .route(
            "/projects/:project_id/tasks/:task_id",
            put(update_project_task).delete(delete_project_task),
        )
        .route(
            "/projects/:project_id/tasks/:task_id/rename-xml",
            put(rename_project_task_preserving_xml),
        )
        .route(
            "/projects/:project_id/tasks/:task_id/schedule-change",
            post(schedule_task_change),
        )
        .route(
            "/projects/:project_id/baselines",
            get(list_baselines).post(create_baseline),
        )
        .route("/projects/:project_id/status-date", put(update_status_date))
        .route(
            "/projects/:project_id/reschedule-remaining",
            post(reschedule_remaining),
        )
        .route(
            "/projects/:project_id/timeclock-actuals",
            get(get_timeclock_actuals).post(apply_timeclock_actuals),
        )
        .route("/projects/:project_id/timeclock", get(get_timeclock_actuals))
        .route(
            "/projects/:project_id/timeclock-actuals/apply",
            post(apply_timeclock_actuals),
        )
        .route(
            "/projects/:project_id/timeclock-links",
            post(confirm_timeclock_link),
        )
        .route("/projects/:project_id/variance", get(get_variance))
        .route("/projects/:project_id/earned-value", get(get_earned_value))
        .route(
            "/projects/:project_id/earned-value/snapshot",
            get(get_earned_value_snapshot),
        )
        .route(
            "/projects/:project_id/earned-value/publish",
            post(publish_earned_value_measures),
        )
        .route(
            "/projects/:project_id/earned-value/publications",
            get(list_reporting_publications),
        )
        .route("/projects/:project_id/handover-report", get(get_handover_report))
        .route(
            "/projects/:project_id/accelerate",
            get(simulate_acceleration_handler).post(post_simulate_acceleration),
        )
        .route(
            "/projects/:project_id/accelerate/approve",
            post(approve_acceleration),
        )
        .route("/projects/:project_id/resources", post(create_resource))
        .route("/projects/:project_id/resources", get(list_resources))
        .route(
            "/resources/:resource_id",
            put(update_resource).delete(delete_resource),
        )
        // `/api`-prefixed aliases so the frontend (proxied through botui
        // which routes `/api/*` to this server) can reach the same handlers.
        .route("/api/projects", get(list_projects).post(create_project))
        .route(
            "/api/projects/:project_id",
            get(get_project).put(update_project),
        )
        .route("/api/projects/:project_id/status", post(update_project_status))
        .route("/api/projects/:project_id", delete(delete_project))
        .route("/api/projects/:project_id/tasks", post(create_task))
        .route("/api/projects/:project_id/tasks", get(get_tasks))
        .route("/api/project-tasks/:task_id", get(get_project_task))
        .route("/api/projects/:project_id/gantt", get(get_gantt_chart))
        .route("/api/projects/:project_id/timeline", get(get_timeline))
        .route("/api/projects/:project_id/critical-path", get(get_critical_path))
        .route("/api/tasks/:task_id/progress", put(update_task_progress))
        .route("/api/tasks/:task_id/dependencies", post(add_dependency))
        .route(
            "/api/tasks/:task_id/dependencies/remove",
            post(remove_dependency),
        )
        .route("/api/tasks/:task_id/assign", post(assign_resource))
        .route("/api/tasks/:task_id/assignments", get(list_assignments))
        .route(
            "/api/tasks/:task_id/assignments/remove",
            post(remove_assignment),
        )
        .route(
            "/api/projects/:project_id/assignments",
            get(list_project_assignments),
        )
        .route("/api/tasks/:task_id/tracking", put(update_task_tracking))
        .route(
            "/api/projects/:project_id/tasks/:task_id",
            put(update_project_task).delete(delete_project_task),
        )
        .route(
            "/api/projects/:project_id/tasks/:task_id/rename-xml",
            put(rename_project_task_preserving_xml),
        )
        .route(
            "/api/projects/:project_id/tasks/:task_id/schedule-change",
            post(schedule_task_change),
        )
        .route(
            "/api/projects/:project_id/baselines",
            get(list_baselines).post(create_baseline),
        )
        .route("/api/projects/:project_id/status-date", put(update_status_date))
        .route(
            "/api/projects/:project_id/reschedule-remaining",
            post(reschedule_remaining),
        )
        .route(
            "/api/projects/:project_id/timeclock-actuals",
            get(get_timeclock_actuals).post(apply_timeclock_actuals),
        )
        .route("/api/projects/:project_id/timeclock", get(get_timeclock_actuals))
        .route(
            "/api/projects/:project_id/timeclock-actuals/apply",
            post(apply_timeclock_actuals),
        )
        .route(
            "/api/projects/:project_id/timeclock-links",
            post(confirm_timeclock_link),
        )
        .route("/api/projects/:project_id/variance", get(get_variance))
        .route("/api/projects/:project_id/earned-value", get(get_earned_value))
        .route(
            "/api/projects/:project_id/earned-value/snapshot",
            get(get_earned_value_snapshot),
        )
        .route(
            "/api/projects/:project_id/earned-value/publish",
            post(publish_earned_value_measures),
        )
        .route(
            "/api/projects/:project_id/earned-value/publications",
            get(list_reporting_publications),
        )
        .route("/api/projects/:project_id/handover-report", get(get_handover_report))
        .route(
            "/api/projects/:project_id/accelerate",
            get(simulate_acceleration_handler).post(post_simulate_acceleration),
        )
        .route(
            "/api/projects/:project_id/accelerate/approve",
            post(approve_acceleration),
        )
        // #3035 — these legacy project-task routes collided with the
        // canonical bottasks /api/tasks/{id} router (DELETE + PATCH) and
        // swallowed PATCH with a 405, so task assignees could never be set.
        // Project tasks are managed through /api/projects/:project_id/tasks.
        .route("/api/projects/:project_id/resources", post(create_resource))
        .route("/api/projects/:project_id/resources", get(list_resources))
        .route(
            "/api/resources/:resource_id",
            put(update_resource).delete(delete_resource),
        )
        .route(
            "/api/projects/import",
            post(import_project)
                .layer(upload_policy::body_limit(upload_policy::UploadClass::ProjectImport)),
        )
        .route(
            "/api/projects/import/preview",
            post(preview_project_import)
                .layer(upload_policy::body_limit(upload_policy::UploadClass::ProjectImport)),
        )
        .route(
            "/api/projects/import/compare",
            post(compare_project_import)
                .layer(upload_policy::body_limit(upload_policy::UploadClass::ProjectImport)),
        )
        .route(
            "/api/projects/:project_id/revisions/:rollback_id/restore",
            post(restore_project_revision),
        )
        .route("/api/projects/:project_id/export", get(export_project))
        .route("/projects/import", post(import_project))
        .route(
            "/projects/import/preview",
            post(preview_project_import)
                .layer(upload_policy::body_limit(upload_policy::UploadClass::ProjectImport)),
        )
        .route(
            "/projects/import/compare",
            post(compare_project_import)
                .layer(upload_policy::body_limit(upload_policy::UploadClass::ProjectImport)),
        )
        .route(
            "/projects/:project_id/revisions/:rollback_id/restore",
            post(restore_project_revision),
        )
        .route("/projects/:project_id/export", get(export_project))
        .with_state(service)
}
