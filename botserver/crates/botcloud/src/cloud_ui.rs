use axum::{
    http::header,
    response::{IntoResponse, Response},
    routing::{get, post},
    Router,
};
use std::sync::Arc;

use crate::SaasService;

#[path = "home_first_bot.rs"]
pub mod home_first_bot;

pub fn configure_cloud_ui_routes() -> Router<Arc<SaasService>> {
    Router::new()
        .route("/cloud/partials/sidebar.html", get(sidebar_partial))
        // #4241 — the dashboard's Your Bots region loads this shell; it has no
        // personalized data, so the fragment proxy can serve it before the
        // authenticated bot list is fetched by the browser module.
        .route("/cloud/partials/home/bots", get(home_bots_partial))
        // #4232 — Create bot sheet, HTMX adapter and status tile fragments.
        .route(
            "/cloud/partials/bots/new",
            get(crate::bot_create::fragment::bots_new_partial),
        )
        .route(
            "/cloud/partials/bots/create",
            post(crate::bot_create::fragment::bots_create_partial),
        )
        .route(
            "/cloud/partials/bots/status/:creation_id",
            get(crate::bot_create::fragment::bot_status_partial),
        )
        // #4225 — redacted ownership summary / reconciliation report fragment.
        .route(
            "/cloud/partials/admin/ownership-summary",
            get(crate::ownership_summary::ownership_summary_partial),
        )
}

async fn sidebar_partial() -> Response {
    let html = include_str!("../../../../botui/ui/cloud/partials/sidebar.html");
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], html).into_response()
}

async fn home_bots_partial() -> Response {
    home_first_bot::partial_response()
}
