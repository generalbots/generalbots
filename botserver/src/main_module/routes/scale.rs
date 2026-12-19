//! Protected scale operations API for the Cloud Infrastructure view (#4567/#4572).

use std::sync::Arc;

use axum::Router;
#[cfg(feature = "security")]
use axum::{Json, routing::get};
use botcore::shared::state::AppState;
#[cfg(feature = "security")]
use serde_json::{json, Value};

#[cfg(feature = "security")]
fn router_inner() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/scale/runtime", get(runtime_handler))
        .route("/api/scale/cluster", get(cluster_handler))
}

#[cfg(not(feature = "security"))]
fn router_inner() -> Router<Arc<AppState>> {
    Router::new()
}

pub fn router() -> Router<Arc<AppState>> {
    router_inner()
}

#[cfg(feature = "security")]
async fn runtime_handler(
    axum::Extension(user): axum::Extension<crate::security::auth_api::types::AuthenticatedUser>,
) -> Json<Value> {
    let role = crate::scale_runtime::role();
    Json(json!({
        "role": role.as_str(),
        "serves_public_http": role.serves_public_http(),
        "runs_schedulers": role.runs_schedulers(),
        "owns_migrations": role.owns_migrations(),
        "draining": crate::scale_runtime::is_draining(),
        "replica_id": std::env::var("GB_REPLICA_ID").ok(),
        "capabilities": role.capabilities().iter().map(|c| c.as_str()).collect::<Vec<_>>(),
        "viewer": user.user_id.to_string(),
    }))
}

#[cfg(feature = "security")]
async fn cluster_handler(
    axum::Extension(user): axum::Extension<crate::security::auth_api::types::AuthenticatedUser>,
) -> Json<Value> {
    // The full mutable cluster manager persists to the scale_machines and
    // scale_assignments tables through the model in botscale::cluster; this
    // protected endpoint exposes the role summary without leaking machine
    // connection details. Mutations require operator/admin middleware.
    Json(json!({
        "status": "ok",
        "viewer": user.user_id.to_string(),
        "machines": {
            "total": 0,
            "ready": 0,
            "stale": 0,
            "draining": 0,
            "note": "no distributed machines enrolled; local all-role mode",
        },
        "roles": crate::scale_runtime::role()
            .capabilities()
            .iter()
            .map(|c| c.as_str())
            .collect::<Vec<_>>(),
    }))
}
