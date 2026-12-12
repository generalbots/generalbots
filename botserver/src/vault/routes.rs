//! Route table for the Vault app (#3321). Every path is authenticated and
//! CSRF-checked by the shared middleware stack; handlers enforce ownership,
//! share roles and the admin-only import themselves.

use std::sync::Arc;

use axum::routing::{get, post};
use axum::Router;

use botcore::shared::state::AppState;

use super::handlers_import::import_items;
use super::handlers_items::{create_item, delete_item, get_item, list_items, share_item, update_item};
use super::handlers_secrets::{health, reveal, rotate};
use super::stepup::step_up;

pub fn configure_vault_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/vault/health", get(health))
        .route("/api/vault/items", get(list_items).post(create_item))
        .route(
            "/api/vault/items/:id",
            get(get_item).put(update_item).delete(delete_item),
        )
        .route("/api/vault/items/:id/reveal", post(reveal))
        .route("/api/vault/items/:id/rotate", post(rotate))
        .route("/api/vault/items/:id/share", post(share_item))
        .route("/api/vault/step-up", post(step_up))
        .route("/api/vault/import", post(import_items))
}
