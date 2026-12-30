use super::*;
use crate::security::auth_api::types::AuthenticatedUser;
use axum::extract::Extension;
use uuid::Uuid;

#[path = "store_state.rs"]
mod store_state;
pub use store_state::*;

pub(super) type Principal = Option<Extension<AuthenticatedUser>>;

pub(super) fn principal_scope(
    user: &Principal,
    headers: &axum::http::HeaderMap,
) -> (StoreScope, Uuid) {
    let Some(Extension(user)) = user else {
        return (StoreScope::default(), Uuid::nil());
    };
    let scope = StoreScope::from_user(Some(user));
    // Some providers omit branch metadata. Resolve only from a verified
    // request for the same organization, never a client-selected branch.
    if !scope.branch_id.is_nil() || !user.is_authenticated() || user.is_bot() || user.is_service() {
        return (scope, user.user_id);
    }
    let Some(org) = botsecurity_core::tenant::org_from_request(headers).filter(|id| !id.is_nil()) else {
        return (scope, user.user_id);
    };
    if !scope.tenant_id.is_nil() && scope.tenant_id != org {
        return (scope, user.user_id);
    }
    let branch = botsecurity_core::tenant::branch_from_claims(headers).or_else(|| {
        let pool = botcore::shared::utils::create_conn().ok()?;
        botsecurity_core::scope::branch_from_jwt_pool(headers, &pool)
    });
    (StoreScope::new(org, branch.unwrap_or_default()), user.user_id)
}

/// Keep the legacy process-wide aggregate updated for compatibility while the
/// tenant/branch-scoped state remains the source of truth for every response.
fn sync_legacy_aggregate(app_id: &str, delta: i64) {
    let stats = installs();
    let mut counts = match stats.counts.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if delta > 0 {
        let count = counts.entry(app_id.to_string()).or_insert(0);
        *count = count.saturating_add(delta as u64);
    } else if let Some(count) = counts.get_mut(app_id) {
        *count = count.saturating_sub(delta.unsigned_abs());
    }
}

fn dynamic_install_app(app_id: &str, scope: StoreScope) -> Option<serde_json::Value> {
    if app_id.starts_with("vibeapp-") {
        return published_app_launcher_apps(scope)
            .into_iter()
            .find(|app| app.get("id").and_then(|v| v.as_str()) == Some(app_id));
    }
    if app_id.starts_with("bot-") {
        return bot_launcher_apps(scope)
            .into_iter()
            .find(|app| app.get("id").and_then(|v| v.as_str()) == Some(app_id));
    }
    None
}

/// Check visibility again for every mutation. A client-supplied dynamic id
/// alone never authorizes a change to a user's launcher.
fn resolve_store_app(app_id: &str, scope: StoreScope) -> Option<serde_json::Value> {
    registry::all_apps()
        .into_iter()
        .find(|a| a.id == app_id)
        .map(|a| {
            json!({
                "ok": true,
                "app_id": a.id,
                "title": a.title,
                "category": a.category,
                "url": a.url,
            })
        })
        .or_else(|| {
            dynamic_install_app(app_id, scope).map(|app| {
                json!({
                    "ok": true,
                    "app_id": app_id,
                    "title": app.get("title").cloned().unwrap_or_else(|| json!(app_id)),
                    "category": app.get("category").cloned().unwrap_or_else(|| json!("all")),
                    "url": app.get("url").cloned().unwrap_or_else(|| json!("")),
                })
            })
        })
}

/// Records an app-store install for the caller's tenant/branch scope and
/// returns the resolved app metadata plus the current popularity count.
/// Dynamic tenant-scoped launcher rows (`vibeapp-*`, `bot-*`) are resolved
/// through the same catalog helpers that produced them so Store Enable works
/// for published Vibe apps and bots without widening tenant scope.
pub async fn install_handler(
    user: Principal,
    headers: axum::http::HeaderMap,
    Json(body): Json<InstallBody>,
) -> Json<serde_json::Value> {
    let app_id = body.app_id.unwrap_or_default();
    let (scope, user_id) = principal_scope(&user, &headers);
    let resolved = resolve_store_app(&app_id, scope);
    match resolved {
        Some(mut app) => {
            let change = store_state().install(scope, user_id, &app_id);
            if change.changed {
                sync_legacy_aggregate(&app_id, 1);
            }
            app["installs"] = json!(change.installs);
            app["installed"] = json!(true);
            app["pinned"] = json!(change.pinned);
            Json(app)
        }
        None => Json(json!({ "ok": false, "error": "unknown_app", "app_id": app_id })),
    }
}

/// Removes an app from the caller's installed set and decrements popularity
/// only when this user actually installed it. Unknown apps are rejected with
/// the same `unknown_app` shape as install.
pub async fn uninstall_handler(
    user: Principal,
    headers: axum::http::HeaderMap,
    Json(body): Json<InstallBody>,
) -> Json<serde_json::Value> {
    let app_id = body.app_id.unwrap_or_default();
    let (scope, user_id) = principal_scope(&user, &headers);
    let found = resolve_store_app(&app_id, scope);
    match found {
        Some(app) => {
            let change = store_state().uninstall(scope, user_id, &app_id);
            if change.changed {
                sync_legacy_aggregate(&app_id, -1);
            }
            Json(json!({
                "ok": true,
                "app_id": app_id,
                "title": app["title"],
                "installs": change.installs,
                "installed": false,
                "pinned": false,
            }))
        }
        None => Json(json!({ "ok": false, "error": "unknown_app", "app_id": app_id })),
    }
}

#[derive(serde::Deserialize)]
pub struct PinBody {
    pub app_id: Option<String>,
    pub pinned: Option<bool>,
}

/// Pins or unpins an app for the caller. Omitting `pinned` toggles the state;
/// sending an explicit boolean makes retries idempotent.
pub async fn pin_handler(
    user: Principal,
    headers: axum::http::HeaderMap,
    Json(body): Json<PinBody>,
) -> Json<serde_json::Value> {
    let app_id = body.app_id.unwrap_or_default();
    let (scope, user_id) = principal_scope(&user, &headers);
    let found = resolve_store_app(&app_id, scope);
    match found {
        Some(_) => {
            let change = store_state().set_pinned(scope, user_id, &app_id, body.pinned);
            Json(json!({
                "ok": true,
                "app_id": app_id,
                "pinned": change.pinned,
                "changed": change.changed,
                "installs": change.installs,
            }))
        }
        None => Json(json!({ "ok": false, "error": "unknown_app", "app_id": app_id })),
    }
}

/// Returns the caller's installed and pinned app ids for the current
/// tenant/branch scope.
pub async fn pin_state_handler(user: Principal, headers: axum::http::HeaderMap) -> Json<serde_json::Value> {
    let (scope, user_id) = principal_scope(&user, &headers);
    let snapshot = store_state().snapshot(scope, user_id);
    Json(json!({
        "ok": true,
        "installed": snapshot.installed,
        "pinned": snapshot.pinned,
    }))
}

/// Returns the server-side install popularity ranking for the caller's
/// tenant/branch scope, seeded deterministically for a fresh scope.
///
/// #2965 — this handler also serves `GET /api/apps/install` as a read-only
/// status/list probe. It must never mutate the counters: callers (including
/// anonymous-denied RBAC probes) may poll it any number of times.
pub async fn install_stats_handler(user: Principal, headers: axum::http::HeaderMap) -> Json<serde_json::Value> {
    let (scope, _) = principal_scope(&user, &headers);
    let counts = store_state().stats(scope);
    let total: u64 = counts.values().sum();
    Json(json!({ "installs": counts, "total": total }))
}

#[cfg(test)]
mod install_status_tests {
    use super::install_stats_handler;

    /// #2965 — the GET status endpoint is a pure read. Two consecutive calls
    /// must return byte-for-byte identical payloads and a well-formed shape;
    /// a probe can never inflate popularity counts.
    #[tokio::test]
    async fn status_probe_is_read_only_and_well_formed() {
        let first = install_stats_handler(None).await.0;
        let second = install_stats_handler(None).await.0;
        assert_eq!(
            first, second,
            "GET /api/apps/install must not mutate install counters"
        );
        assert!(first.get("installs").is_some(), "missing installs map");
        assert!(first.get("total").is_some(), "missing total");
    }
}
