use axum::routing::{delete, get, post, put};
use axum::Router;
use std::sync::Arc;

use botcore::shared::state::AppState;

use crate::handlers;

pub fn configure() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/database/schema", get(handlers::get_schema))
        .route("/api/database/table/:name/data", get(handlers::get_table_data))
        .route("/api/database/query", post(handlers::execute_query))
        .route(
            "/api/database/saved-queries",
            get(handlers::list_saved_queries).post(handlers::create_saved_query),
        )
        .route(
            "/api/database/saved-queries/:id",
            put(handlers::update_saved_query).delete(handlers::delete_saved_query),
        )
        .route("/api/database/query-history", get(handlers::list_query_history))
        .route("/api/database/fixture", post(handlers::seed_fixture))
        .route("/api/database/table/:name/row", post(handlers::insert_row).put(handlers::update_row))
        .route("/api/database/table/:name/row/:id", delete(handlers::delete_row).put(handlers::update_row_by_pk))
        .route("/api/database/table/:name/export", get(handlers::export_table_csv))
        .route("/api/database/table/:name/rows/batch-delete", post(handlers::batch_delete))
        .route("/api/database/table", post(handlers::create_table))
        .route("/api/database/table/:name", put(handlers::alter_table).delete(handlers::drop_table))
        .route("/api/database/table/:name/column", post(handlers::add_column))
        .route("/api/database/table/:name/foreign-keys", get(handlers::get_foreign_keys))
        .route(
            "/api/database/pool-budget",
            get(handlers::pool_budget_snapshot),
        )
}
