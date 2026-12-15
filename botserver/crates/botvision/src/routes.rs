use crate::handlers;
use crate::layout_handlers;
use axum::routing::{get, post};
use axum::Router;
use botsecurity_core::upload_policy::{body_limit, UploadClass};

pub fn configure<S: Clone + Send + Sync + 'static>() -> Router<S> {
    // A scan is a large payload, so the layout routes carry the shared
    // knowledge-base budget (50 MB) instead of the default 2 MB body limit.
    // `analyze` receives the image base64-encoded in a JSON body, so the
    // decoded 10 MiB ceiling needs the knowledge-base body budget.
    Router::new()
        .route(
            "/api/vision/analyze",
            post(handlers::analyze_image).layer(body_limit(UploadClass::KnowledgeBase)),
        )
        .route("/api/vision/history", get(handlers::list_history))
        .route("/api/vision/history/{id}", get(handlers::get_history_item))
        .route(
            "/api/vision/layout",
            post(layout_handlers::submit_layout_job).layer(body_limit(UploadClass::KnowledgeBase)),
        )
        .route(
            "/api/vision/layout/parse",
            post(layout_handlers::parse_layout_document)
                .layer(body_limit(UploadClass::KnowledgeBase)),
        )
        .route(
            "/api/vision/layout/jobs",
            get(layout_handlers::list_layout_jobs),
        )
        .route(
            "/api/vision/layout/jobs/{job_id}",
            get(layout_handlers::get_layout_job),
        )
}
