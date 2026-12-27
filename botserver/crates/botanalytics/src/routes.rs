use std::sync::Arc;

use axum::Router;

use crate::handlers::*;
use crate::handlers_activity::*;
use crate::executive::handle_executive_dashboard;
use crate::handlers_charts::*;
use crate::handlers_dashboard::*;
use crate::handlers_drilldown::handle_metric_drilldown;
use crate::handlers_ops::handle_ops_slo;
use crate::handlers_ops_cost::handle_ops_cost;
use crate::handlers_ops_endpoints::handle_ops_endpoints;
use crate::handlers_ops_queue::handle_ops_queue;
use crate::handlers_ops_traffic::handle_ops_traffic;
use crate::{DbPool, GetBotContextFn, GetDefaultBotFn};

pub fn create_analytics_router(pool: Arc<DbPool>) -> Router {
    Router::new()
        .route("/api/analytics/messages/count", axum::routing::get(handle_message_count))
        .route("/api/analytics/sessions/active", axum::routing::get(handle_active_sessions))
        .route("/api/analytics/response/avg", axum::routing::get(handle_avg_response_time))
        .route("/api/analytics/llm/tokens", axum::routing::get(handle_llm_tokens))
        .route("/api/analytics/storage/usage", axum::routing::get(handle_storage_usage))
        .route("/api/analytics/errors/count", axum::routing::get(handle_errors_count))
        .route("/api/analytics/timeseries/messages", axum::routing::get(handle_timeseries_messages))
        .route("/api/analytics/timeseries/response", axum::routing::get(handle_timeseries_response))
        .route("/api/analytics/channels/distribution", axum::routing::get(handle_channels_distribution))
        .route("/api/analytics/bots/performance", axum::routing::get(handle_bots_performance))
        .route("/api/analytics/activity/recent", axum::routing::get(handle_recent_activity))
        .route("/api/analytics/queries/top", axum::routing::get(handle_top_queries))
        .route("/api/analytics/chat", axum::routing::post(handle_analytics_chat))
        .route("/api/ui/analytics/messages/count", axum::routing::get(handle_message_count))
        .route("/api/ui/analytics/sessions/active", axum::routing::get(handle_active_sessions))
        .route("/api/ui/analytics/response/avg", axum::routing::get(handle_avg_response_time))
        .route("/api/ui/analytics/llm/tokens", axum::routing::get(handle_llm_tokens))
        .route("/api/ui/analytics/storage/usage", axum::routing::get(handle_storage_usage))
        .route("/api/ui/analytics/errors/count", axum::routing::get(handle_errors_count))
        .route("/api/ui/analytics/timeseries/messages", axum::routing::get(handle_timeseries_messages))
        .route("/api/ui/analytics/timeseries/response_time", axum::routing::get(handle_timeseries_response))
        .route("/api/ui/analytics/channels/distribution", axum::routing::get(handle_channels_distribution))
        .route("/api/ui/analytics/bots/performance", axum::routing::get(handle_bots_performance))
        .route("/api/ui/analytics/activity/recent", axum::routing::get(handle_recent_activity))
        .route("/api/ui/analytics/queries/top", axum::routing::get(handle_top_queries))
        .route("/api/ui/analytics/chat", axum::routing::post(handle_analytics_chat))
        .route("/api/ui/analytics/dashboard", axum::routing::get(handle_dashboard_cards))
        // #4722 — executive dashboard + widget values, branch-scoped.
        .route("/api/ui/analytics/executive", axum::routing::get(handle_executive_dashboard))
        .route("/api/analytics/executive", axum::routing::get(handle_executive_dashboard))
        .route("/api/ui/analytics/metric", axum::routing::get(handle_metric_chart))
        // #3477 — records behind a brushed interval. Same handler under both
        // prefixes, like the rest of this router.
        .route("/api/ui/analytics/drilldown", axum::routing::get(handle_metric_drilldown))
        .route("/api/analytics/drilldown", axum::routing::get(handle_metric_drilldown))
        .route("/api/ui/analytics/metrics/list", axum::routing::get(handle_metrics_list))
        // Operational view (#2116): SLO burn, traffic, endpoint classes,
        // queues and LLM cost. Same handlers under both prefixes, matching the
        // rest of this router.
        .route("/api/ui/analytics/ops/slo", axum::routing::get(handle_ops_slo))
        .route("/api/ui/analytics/ops/traffic", axum::routing::get(handle_ops_traffic))
        .route("/api/ui/analytics/ops/endpoints", axum::routing::get(handle_ops_endpoints))
        .route("/api/ui/analytics/ops/queue", axum::routing::get(handle_ops_queue))
        .route("/api/ui/analytics/ops/cost", axum::routing::get(handle_ops_cost))
        .route("/api/analytics/ops/slo", axum::routing::get(handle_ops_slo))
        .route("/api/analytics/ops/traffic", axum::routing::get(handle_ops_traffic))
        .route("/api/analytics/ops/endpoints", axum::routing::get(handle_ops_endpoints))
        .route("/api/analytics/ops/queue", axum::routing::get(handle_ops_queue))
        .route("/api/analytics/ops/cost", axum::routing::get(handle_ops_cost))
        .with_state(pool)
}

pub fn create_goals_api_router(state: (Arc<DbPool>, GetBotContextFn)) -> Router {
    #[cfg(feature = "goals")]
    {
        use crate::goals::{configure_goals_routes, spawn_alert_pass};
        spawn_alert_pass(state.0.clone());
        configure_goals_routes().with_state(state)
    }
    #[cfg(not(feature = "goals"))]
    {
        let _ = state;
        Router::new()
    }
}

pub fn create_goals_ui_router(state: (Arc<DbPool>, GetDefaultBotFn)) -> Router {
    #[cfg(feature = "goals")]
    {
        use crate::goals_ui::configure_goals_ui_routes;
        configure_goals_ui_routes().with_state(state)
    }
    #[cfg(not(feature = "goals"))]
    {
        let _ = state;
        Router::new()
    }
}

pub fn create_insights_router(pool: Arc<DbPool>) -> Router {
    use crate::insights::configure_insights_routes;
    configure_insights_routes().with_state(pool)
}
