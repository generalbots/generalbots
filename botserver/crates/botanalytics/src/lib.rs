pub mod analytics_types;
pub mod handlers;
pub mod handlers_activity;
pub mod handlers_charts;
pub mod handlers_dashboard;
pub mod handlers_drilldown;
pub mod handlers_ops;
pub mod handlers_ops_cost;
pub mod handlers_ops_endpoints;
pub mod handlers_ops_queue;
pub mod handlers_ops_traffic;
pub mod insights;
pub mod insights_types;
pub mod ops_metrics;
pub mod ops_slo;
pub mod ops_slo_windows;
mod personal_kpi_samples;
mod personal_kpis;
pub mod reports;
pub mod routes;
pub mod schema;
pub mod series_payload;

#[cfg(feature = "goals")]
pub mod business_plan;

#[cfg(feature = "goals")]
pub mod goals;

#[cfg(feature = "goals")]
pub mod goals_ui;

#[cfg(feature = "goals")]
pub mod goals_ui_form;

#[cfg(feature = "goals")]
pub mod goals_types;

use std::sync::Arc;
use uuid::Uuid;

pub use botlib::db_pool::DbPool;

pub type GetDefaultBotFn = Arc<dyn Fn(&mut diesel::PgConnection) -> Uuid + Send + Sync>;

pub type GetBotContextFn = Arc<dyn Fn() -> (Uuid, Uuid) + Send + Sync>;

/// Reuse the platform extractor: the auth middleware verifies the bearer
/// token (opaque suite session or signed JWT) and inserts this value into the
/// request extensions. The previous local extractor base64-decoded any JWT
/// payload without checking its signature, so a forged token was accepted.
pub use botsecurity_auth::auth_api::auth_types_authenticated_user::AuthenticatedUser;
