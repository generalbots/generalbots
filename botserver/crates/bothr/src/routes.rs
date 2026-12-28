use axum::routing::{get, post, put};
use axum::Router;
use crate::candidates;
use crate::{employees, handlers};
use crate::{recruitment_apply, recruitment_public, recruitment_publish};

pub fn configure<S: Clone + Send + Sync + 'static>() -> Router<S> {
    let api = Router::<S>::new()
        .route("/api/hr/dashboard", get(crate::dashboard::load))
        .route("/api/hr/employees", get(employees::list_employees).post(employees::create_employee))
        .route("/api/hr/employees/:id", get(employees::employee_details).put(employees::update_employee))
        .route("/api/hr/candidates", get(candidates::list_candidate_reviews))
        .route("/api/hr/candidates/:contact_id", post(candidates::review_candidate))
        .route("/api/hr/recruitment", get(recruitment_publish::list_recruitment).post(handlers::create_recruitment))
        .route("/api/hr/recruitment/:id/publish", post(recruitment_publish::publish_vacancy))
        .route("/api/hr/recruitment/:id/withdraw", post(recruitment_publish::withdraw_vacancy))
        .route(
            "/api/hr/recruitment/:id/applications",
            get(recruitment_publish::list_vacancy_applications),
        )
        .route(
            "/api/hr/recruitment/:id/applications/:application_id/stage",
            post(crate::recruitment_stage::update_application_stage),
        )
        .route("/api/hr/attendance", get(handlers::list_attendance))
        .route("/api/hr/performance", get(handlers::list_performance))
        .route("/api/hr/goals", get(crate::goals::list_goals).post(crate::goals::create_goal))
        .route("/api/hr/goals/:id", put(crate::goals::update_goal))
        .route(
            "/api/hr/time-off",
            get(crate::workforce::list_time_off).post(crate::workforce::create_time_off),
        )
        .route("/api/hr/time-off/:id", put(crate::workforce::update_time_off))
        .route(
            "/api/hr/onboarding",
            get(crate::workforce::list_onboarding).post(crate::workforce::create_onboarding),
        )
        .route("/api/hr/onboarding/:id", put(crate::workforce::update_onboarding))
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
        .route("/api/hr/review-cycles", get(handlers::list_review_cycles).post(handlers::start_review_cycle))
        .route("/api/hr/reports", get(handlers::list_reports))
        .route_layer(axum::middleware::from_fn(crate::access::require_hr_access));

    Router::new()
        .merge(api)
        // Career pages and applications are intentionally public; only the
        // internal HR API above needs the HR authorization middleware.
        .route("/careers/sitemap.xml", get(recruitment_public::sitemap_all))
        .route("/careers/:organization", get(recruitment_public::list_public_vacancies))
        .route(
            "/careers/:organization/sitemap.xml",
            get(recruitment_public::sitemap_org),
        )
        .route(
            "/careers/:organization/:vacancy",
            get(recruitment_public::show_public_vacancy),
        )
        .route(
            "/careers/:organization/:vacancy/apply",
            post(recruitment_apply::apply_public_vacancy),
        )
}
