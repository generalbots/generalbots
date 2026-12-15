use axum::routing::{get, post, put};
use axum::Router;
use crate::candidates;
use crate::handlers;

pub fn configure<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/api/hr/dashboard", get(crate::dashboard::load))
        .route("/api/hr/employees", get(handlers::list_employees).post(handlers::create_employee))
        .route("/api/hr/employees/:id", put(handlers::update_employee))
        .route("/api/hr/candidates", get(candidates::list_candidate_reviews))
        .route("/api/hr/candidates/:contact_id", post(candidates::review_candidate))
        .route("/api/hr/recruitment", get(handlers::list_recruitment).post(handlers::create_recruitment))
        .route("/api/hr/attendance", get(handlers::list_attendance))
        .route("/api/hr/performance", get(handlers::list_performance))
        .route("/api/hr/reviews", get(crate::review_progress::list_review_roster))
        .route(
            "/api/hr/reviews/:employee_id",
            get(crate::review_progress_detail::get_review)
                .post(crate::review_progress_save::save_review),
        )
        .route(
            "/api/hr/reviews/:employee_id/actions",
            post(crate::review_progress_actions::review_action),
        )
        .route("/api/hr/payroll", get(handlers::list_payroll))
        .route("/api/hr/payroll/run", post(handlers::run_payroll))
        .route("/api/hr/benefits", get(handlers::list_benefits))
        .route("/api/hr/training", get(handlers::list_training).post(handlers::add_course))
        .route("/api/hr/review-cycles", post(handlers::start_review_cycle))
        .route("/api/hr/reports", get(handlers::list_reports))
}
