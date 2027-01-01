use axum::routing::{get, post};
use axum::Router;

use crate::handlers;

pub fn configure<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/api/pos/products", get(handlers::list_products))
        .route("/api/pos/products", post(handlers::create_product))
        .route("/api/pos/orders", get(handlers::list_orders))
        .route("/api/pos/orders", post(handlers::create_order))
        .route("/api/pos/orders/:id", get(handlers::get_order))
        .route("/api/pos/orders/:id/handoff", post(crate::handoff::retry_handoff))
        .route("/api/pos/orders/:id/lifecycle", get(crate::lifecycle::lifecycle_trace))
        .route("/api/pos/orders/:id/returns", post(crate::lifecycle::create_return))
        .route("/api/pos/orders/:id/reversals", post(crate::lifecycle::create_reversal))
        .route("/api/pos/shifts/close", post(crate::lifecycle::close_shift))
}
