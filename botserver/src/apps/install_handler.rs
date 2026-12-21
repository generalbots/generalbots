use super::*;

fn dynamic_install_app(app_id: &str, bearer: Option<&str>) -> Option<serde_json::Value> {
    if app_id.starts_with("vibeapp-") {
        return published_app_launcher_apps(bearer)
            .into_iter()
            .find(|app| app.get("id").and_then(|v| v.as_str()) == Some(app_id));
    }
    if app_id.starts_with("bot-") {
        return bot_launcher_apps(bearer)
            .into_iter()
            .find(|app| app.get("id").and_then(|v| v.as_str()) == Some(app_id));
    }
    None
}

/// Records an app-store install and returns the resolved app metadata.
/// Dynamic tenant-scoped launcher rows (`vibeapp-*`, `bot-*`) are resolved
/// through the same catalog helpers that produced them so Store Enable works
/// for published Vibe apps and bots without widening tenant scope.
pub async fn install_handler(
    headers: axum::http::HeaderMap,
    Json(body): Json<InstallBody>,
) -> Json<serde_json::Value> {
    let app_id = body.app_id.unwrap_or(Default::default());
    let bearer = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::to_string);
    let dynamic = dynamic_install_app(&app_id, bearer.as_deref());
    let resolved = registry::all_apps()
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
            dynamic.map(|app| {
                json!({
                    "ok": true,
                    "app_id": app_id,
                    "title": app.get("title").cloned().unwrap_or_else(|| json!(app_id)),
                    "category": app.get("category").cloned().unwrap_or_else(|| json!("all")),
                    "url": app.get("url").cloned().unwrap_or_else(|| json!("")),
                })
            })
        });
    match resolved {
        Some(mut app) => {
            let stats = installs();
            let mut counts = match stats.counts.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            let count = counts.entry(app_id.clone()).or_insert(0);
            *count += 1;
            app["installs"] = json!(*count);
            Json(app)
        }
        None => Json(json!({ "ok": false, "error": "unknown_app", "app_id": app_id })),
    }
}
/// Returns the server-side install popularity ranking.
///
/// #2965 — this handler also serves `GET /api/apps/install` as a read-only
/// status/list probe. It must never mutate the counters: callers (including
/// anonymous-denied RBAC probes) may poll it any number of times.
pub async fn install_stats_handler() -> Json<serde_json::Value> {
    let stats = installs();
    let counts = match stats.counts.lock() {
        Ok(g) => g.clone(),
        Err(p) => p.into_inner().clone(),
    };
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
        let first = install_stats_handler().await.0;
        let second = install_stats_handler().await.0;
        assert_eq!(
            first, second,
            "GET /api/apps/install must not mutate install counters"
        );
        assert!(first.get("installs").is_some(), "missing installs map");
        assert!(first.get("total").is_some(), "missing total");
    }
}
