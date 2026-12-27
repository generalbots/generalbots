use axum::routing::{get, post};
use axum::Router;

use crate::allocation_handlers;
use crate::workday_handlers;
use crate::{handlers, reports};

pub fn configure<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/api/timeclock/clock", post(handlers::clock_in_out))
        .route("/api/timeclock/events", get(handlers::list_events))
        .route("/api/timeclock/records", get(handlers::list_records))
        .route(
            "/api/timeclock/allocations",
            get(allocation_handlers::list_allocations)
                .post(allocation_handlers::upsert_allocation),
        )
        .route(
            "/api/timeclock/workday",
            get(workday_handlers::get_workday),
        )
        .route(
            "/api/timeclock/workday/task",
            post(workday_handlers::set_task_allocation),
        )
        .route(
            "/api/timeclock/workday/tasks",
            get(workday_handlers::list_workday_tasks),
        )
        .route(
            "/api/timeclock/workday/reconcile",
            post(workday_handlers::reconcile_workday),
        )
        .route("/api/timeclock/overtime", get(handlers::list_overtime))
        .route(
            "/api/timeclock/overtime/:id/approve",
            post(handlers::approve_overtime),
        )
        .route(
            "/api/timeclock/forms/overtime",
            post(handlers::create_overtime),
        )
        .route(
            "/api/timeclock/reports",
            get(handlers::get_reports).post(reports::generate_report),
        )
}
