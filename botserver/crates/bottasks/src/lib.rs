pub mod deadline;
pub mod deadline_delivery;
pub mod deadline_handlers;
pub mod deadline_store;
#[cfg(test)]
mod deadline_delivery_tests;
#[cfg(test)]
mod deadline_reply_actions;
#[cfg(test)]
mod deadline_reply_dispatch;
#[cfg(test)]
mod deadline_reply_timeline_fixture;
#[cfg(test)]
mod deadline_reply_timeline_tests;
#[cfg(test)]
mod deadline_test_dispatch;
#[cfg(test)]
mod deadline_test_support;
pub mod redistribution_handlers;
pub mod scheduler;
pub mod scheduler_exec;
pub mod schema;
pub mod state;
pub mod task_api;
pub mod types;

pub use state::TasksState;
pub use task_api::TaskEngine;
pub use types::{AutoTask, NewAutoTask, TaskManifest};

use axum::{
    routing::{get, post, put},
    Router,
};
use std::sync::Arc;

use deadline_handlers::{
    handle_approve_eta, handle_task_deadline_detail, handle_task_policy, handle_task_response,
};
use redistribution_handlers::{
    handle_deadline_due_soon, handle_deadline_overdue, handle_deadline_overview,
};
use task_api::dependencies::handle_replace_dependencies;
use task_api::handlers::*;
use task_api::redistribution_handlers::{
    handle_redistribution_execute, handle_redistribution_preview,
};
use task_api::stats::handle_tasks_stats;
use task_api::ui_fragments::*;

pub const TASKS_LIST: &str = "/api/tasks";
pub const TASKS_CREATE: &str = "/api/tasks";
pub const TASKS_STATS: &str = "/api/tasks/stats";
pub const TASKS_ASSIGNEES: &str = "/api/tasks/assignees";
pub const TASKS_BY_ID: &str = "/api/tasks/:id";
pub const TASKS_DEPENDENCIES: &str = "/api/tasks/:id/blocked-by";
pub const TASKS_EXECUTE: &str = "/api/tasks/:id/execute";
pub const TASKS_CANCEL: &str = "/api/tasks/:id/cancel";
pub const TASKS_COMPLETE: &str = "/api/tasks/:id/complete";
pub const TASKS_REOPEN: &str = "/api/tasks/:id/reopen";
pub const TASKS_MANIFEST: &str = "/api/tasks/:id/manifest";
pub const TASKS_CARDS: &str = "/api/tasks/:id/cards";
pub const TASKS_TERMINAL: &str = "/api/tasks/:id/terminal";
pub const TASKS_LOG: &str = "/api/tasks/:id/log";
pub const TASKS_REDISTRIBUTION_PREVIEW: &str = "/api/tasks/:id/redistribution-preview";
pub const TASKS_REDISTRIBUTION_EXECUTE: &str = "/api/tasks/:id/redistribution-execute";

pub use botlib::db_pool::DbPool;

pub fn configure_tasks_routes() -> Router<Arc<TasksState>> {
    Router::new()
        .route(TASKS_LIST, get(handle_list_tasks))
        .route(TASKS_CREATE, post(handle_create_task))
        // Static route before the `:id` family so `/api/tasks/stats` is never
        // parsed as a task id.
        .route(TASKS_STATS, get(handle_tasks_stats))
        .route(TASKS_ASSIGNEES, get(handle_list_task_assignees))
        .route("/api/tasks/deadlines/overdue", get(handle_deadline_overdue))
        .route("/api/tasks/deadlines/due-soon", get(handle_deadline_due_soon))
        .route("/api/tasks/deadlines/overview", get(handle_deadline_overview))
        .route("/api/tasks/:id/deadline", get(handle_task_deadline_detail))
        .route("/api/tasks/:id/deadline/policy", post(handle_task_policy))
        .route("/api/tasks/:id/deadline/respond", post(handle_task_response))
        .route("/api/tasks/:id/deadline/eta/approve", post(handle_approve_eta))
        .route(
            TASKS_BY_ID,
            get(handle_get_task)
                .patch(handle_update_task)
                .delete(handle_delete_task),
        )
        .route(TASKS_DEPENDENCIES, put(handle_replace_dependencies))
        .route(TASKS_EXECUTE, post(handle_execute_task))
        .route(TASKS_CANCEL, post(handle_cancel_task))
        .route(TASKS_COMPLETE, post(handle_complete_task))
        .route(TASKS_REOPEN, post(handle_reopen_task))
        .route(TASKS_MANIFEST, get(handle_get_manifest))
        .route(TASKS_CARDS, get(handle_get_cards))
        .route(TASKS_TERMINAL, get(handle_get_terminal))
        .route(TASKS_LOG, get(handle_get_log))
        .route(
            TASKS_REDISTRIBUTION_PREVIEW,
            post(handle_redistribution_preview),
        )
        .route(
            TASKS_REDISTRIBUTION_EXECUTE,
            post(handle_redistribution_execute),
        )
        // HTMX fragment routes for the Tasks app UI
        .route("/api/ui/tasks", get(handle_ui_tasks_list))
        .route("/api/ui/tasks/stats", get(handle_ui_tasks_stats))
}

#[cfg(test)]
mod tests {
    /// Building the router proves the static `/api/tasks/stats` route can sit
    /// beside the `/api/tasks/:id` family without a matchit conflict.
    #[test]
    fn the_stats_route_is_registered_alongside_the_id_family() {
        assert!(super::configure_tasks_routes().has_routes());
    }
}
