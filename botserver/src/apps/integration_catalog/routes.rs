use axum::{
    extract::{Extension, Path, Query},
    http::StatusCode,
    routing::{delete, get, post},
    Json, Router,
};
use botsecurity::auth::AuthenticatedUser;
use botsecurity_core::error_sanitizer::log_and_sanitize_json;
use serde::Deserialize;
use serde_json::{json, Value};

use super::{
    access_keys, connectors_routes, etl_routes, fixture, provider_by_id, provider_store, search,
    webhooks, ProviderItem,
};

#[derive(Debug, Default, Deserialize)]
struct CatalogQuery {
    q: Option<String>,
    category: Option<String>,
    status: Option<String>,
}

pub(super) fn register<S: Clone + Send + Sync + 'static>(router: Router<S>) -> Router<S> {
    router
        .route("/api/apps/integrations/catalog", get(catalog))
        .route("/api/apps/integrations/catalog/:provider", get(provider))
        // #2346 — admin-only provider CRUD. The editor is enabled only when
        // GET succeeds, so a build without this route stays read-only.
        .route("/api/apps/integrations/providers", get(list_providers).post(create_provider))
        .route(
            "/api/apps/integrations/providers/:id",
            axum::routing::put(update_provider).delete(delete_provider),
        )
        // #4746 — app JSON surface for API keys, webhooks, connectors, ETL and
        // the deterministic sample fixture. The `/api/user/` prefix keeps the
        // existing authenticated self-service RBAC rule in force.
        .route(
            "/api/user/integrations/api-keys",
            get(access_keys::list).post(access_keys::create),
        )
        .route(
            "/api/user/integrations/api-keys/:key_id",
            delete(access_keys::revoke),
        )
        .route(
            "/api/user/integrations/api-keys/:key_id/rotate",
            post(access_keys::rotate),
        )
        .route(
            "/api/user/integrations/webhooks",
            get(webhooks::list).post(webhooks::create),
        )
        .route(
            "/api/user/integrations/webhooks/:webhook_id",
            delete(webhooks::delete),
        )
        .route(
            "/api/user/integrations/webhooks/:webhook_id/deliveries",
            get(webhooks::deliveries),
        )
        .route(
            "/api/user/integrations/connectors",
            get(connectors_routes::list_connectors).post(connectors_routes::create_connector),
        )
        .route(
            "/api/user/integrations/connectors/:connector_id/test",
            post(connectors_routes::test_connector),
        )
        .route(
            "/api/user/integrations/connectors/:connector_id/sync",
            post(connectors_routes::sync_connector),
        )
        .route(
            "/api/user/integrations/etl",
            get(etl_routes::list_jobs).post(etl_routes::create_job),
        )
        .route(
            "/api/user/integrations/etl/:job_id/run",
            post(etl_routes::run_job),
        )
        .route(
            "/api/user/integrations/etl/:job_id",
            delete(etl_routes::delete_job),
        )
        .route("/api/user/integrations/fixture", post(fixture::seed))
}

async fn catalog(Query(filters): Query<CatalogQuery>) -> Json<Value> {
    let base = search(
        filters.q.as_deref(),
        filters.category.as_deref(),
        filters.status.as_deref(),
    );
    let mut value = serde_json::to_value(base).unwrap_or_else(|_| json!({}));
    // #2346/#4385 — operator providers are part of the catalog immediately
    // after an editor save; no restart or recompile is required. Merge by
    // stable id so an override can never collide with the seeded card.
    if let Ok(extra) = provider_store::list() {
        let merged_count = match value.get_mut("providers") {
            Some(Value::Array(providers)) => {
                let mut seen: std::collections::HashSet<String> = providers
                    .iter()
                    .filter_map(|provider| provider.get("id").and_then(Value::as_str))
                    .map(str::to_ascii_lowercase)
                    .collect();
                for provider in extra {
                    let id = provider
                        .get("id")
                        .or_else(|| provider.get("provider_id"))
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    if id.is_empty() || !seen.insert(id) {
                        continue;
                    }
                    providers.push(provider);
                }
                Some(providers.len())
            }
            _ => None,
        };
        if let Some(count) = merged_count {
            if let Some(object) = value.as_object_mut() {
                object.insert("provider_count".to_string(), json!(count));
                if let Some(Value::Object(totals)) = object.get_mut("totals") {
                    totals.insert("providers".to_string(), json!(count));
                }
            }
        }
    }
    Json(value)
}

/// #2346 — the 404 body uses the same sanitized envelope as the other catalog
/// routes (`error`/`code` machine token, `message` human copy). The requested
/// id is deliberately not echoed back: path input does not belong in an error
/// body. A hint plus the canonical id list makes a stale deep link fixable
/// without guessing and without a code change.
pub(super) fn not_found_diagnostic() -> Value {
    json!({
        "error": "provider_not_found",
        "code": "provider_not_found",
        "message": "Integration provider not found.",
        "hint": "List valid provider ids with GET /api/apps/integrations/catalog.",
        "valid_provider_ids": super::provider_ids(),
    })
}

async fn provider(
    Path(provider_id): Path<String>,
) -> Result<Json<ProviderItem>, (StatusCode, Json<Value>)> {
    provider_by_id(&provider_id)
        .map(Json)
        .ok_or_else(|| (StatusCode::NOT_FOUND, Json(not_found_diagnostic())))
}

fn admin_guard(user: &AuthenticatedUser) -> Result<(), (StatusCode, Json<Value>)> {
    if user.is_admin() || user.is_super_admin() {
        Ok(())
    } else {
        Err((
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "admin_required", "message": "Administrator access required" })),
        ))
    }
}

fn db_error(context: &str, message: &str) -> (StatusCode, Json<Value>) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(log_and_sanitize_json(&message.to_string(), context, None)),
    )
}

async fn list_providers(
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    admin_guard(&user)?;
    provider_store::list()
        .map(|rows| Json(json!({ "providers": rows })))
        .map_err(|e| db_error("provider_list", &e))
}

async fn create_provider(
    Extension(user): Extension<AuthenticatedUser>,
    Json(payload): Json<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    admin_guard(&user)?;
    provider_store::upsert(&payload, None)
        .map(Json)
        .map_err(|e| db_error("provider_create", &e))
}

async fn update_provider(
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<String>,
    Json(payload): Json<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    admin_guard(&user)?;
    provider_store::upsert(&payload, Some(&id))
        .map(Json)
        .map_err(|e| db_error("provider_update", &e))
}

async fn delete_provider(
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    admin_guard(&user)?;
    match provider_store::delete(&id) {
        Ok(true) => Ok(Json(json!({ "deleted": id }))),
        Ok(false) => Err((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "provider_not_found", "message": "Provider not found" })),
        )),
        Err(e) => Err(db_error("provider_delete", &e)),
    }
}
