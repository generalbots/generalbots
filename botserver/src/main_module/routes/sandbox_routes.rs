//! The sandbox settings surface (#3101): what a node can run, which backend a
//! conversation picked, and how to change it.
//!
//! The settings UI reads [`backends`] to describe the choice before it is made
//! — every backend this node can run, its isolation contract and whether it is
//! configured — and [`selection`] to show what a conversation would run right
//! now. [`put_session_backend`] stores the session's choice, which sits between
//! the per-run override and the agent's bot-config setting.

use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, put};
use axum::{Json, Router};
use botcore::shared::state::AppState;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use crate::core::bot::pipeline::tool_exec::{
    registry, selection_for, write_session_backend, AGENT_CONFIG_KEY,
};
use crate::core::sandbox::{SandboxBackendKind, SandboxRegistry};

/// Unauthenticated: never say which part of the request was wrong.
fn unauthorised() -> (StatusCode, Json<Value>) {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({"error": "authentication required"})),
    )
}

/// Resolves the caller to the stable user id the session keys are scoped by.
fn resolve_user(headers: &HeaderMap) -> Result<Uuid, (StatusCode, Json<Value>)> {
    let token = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .ok_or_else(unauthorised)?;
    let (claims_user, _roles) =
        super::anonymous_auth::resolve_token_user(token).ok_or_else(unauthorised)?;
    Ok(crate::security::user_role::derive_stable_user_uuid(
        &claims_user,
    ))
}

/// Every backend this node can run, with its isolation contract.
fn describe(registry: &SandboxRegistry) -> Vec<Value> {
    SandboxBackendKind::ALL
        .iter()
        .map(|kind| {
            json!({
                "backend": kind.as_str(),
                "isolation": registry.isolation(*kind),
                "configured": registry.kinds().contains(kind),
            })
        })
        .collect()
}

/// `GET /api/sandbox/backends` — `{default, backends, agent_config_key}`.
pub async fn backends(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    resolve_user(&headers)?;
    let Some(registry) = registry(&state).await else {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"error": "this node built no sandbox registry"})),
        ));
    };
    Ok(Json(json!({
        "default": registry.default_backend().as_str(),
        "backends": describe(&registry),
        "agent_config_key": AGENT_CONFIG_KEY,
    })))
}

#[derive(Debug, Deserialize)]
pub struct SelectionQuery {
    #[serde(default)]
    pub session_id: Option<String>,
}

/// `GET /api/sandbox/selection?session_id=…` — what this conversation would run
/// right now, and which layer decided it.
pub async fn selection(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<SelectionQuery>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let user_id = resolve_user(&headers)?;
    let Some(registry) = registry(&state).await else {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"error": "this node built no sandbox registry"})),
        ));
    };
    let chosen = selection_for(
        &state,
        Uuid::nil(),
        Some(user_id),
        query.session_id.as_deref(),
        None,
    )
    .await;
    let resolved = match chosen.resolve_detail(registry.default_backend()) {
        Ok((kind, scope)) => json!({"backend": kind.as_str(), "scope": scope}),
        Err(error) => json!({"error": error.message()}),
    };
    Ok(Json(json!({
        "layers": chosen,
        "resolved": resolved,
    })))
}

#[derive(Debug, Deserialize)]
pub struct SessionBackendBody {
    pub session_id: String,
    #[serde(default)]
    pub backend: Option<String>,
}

/// `PUT /api/sandbox/session` — choose this conversation's backend, or clear it
/// with `{"backend": null}` so the agent's setting applies again.
///
/// An unknown name is refused here rather than stored: `selection.rs` would
/// refuse it anyway, and a stored typo is invisible until a run fails.
pub async fn put_session_backend(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<SessionBackendBody>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let user_id = resolve_user(&headers)?;
    if body.session_id.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "a session id is required"})),
        ));
    }
    if let Some(backend) = body.backend.as_deref() {
        if SandboxBackendKind::parse(backend).is_none() {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(json!({
                    "error": "the sandbox backend must be one of local, container, ssh or serverless"
                })),
            ));
        }
    }
    let stored = write_session_backend(
        &state,
        user_id,
        body.session_id.trim(),
        body.backend.as_deref(),
    )
    .await;
    Ok(Json(json!({
        "session_id": body.session_id.trim(),
        "backend": body.backend,
        "stored": stored,
    })))
}

/// The routes of the sandbox settings surface.
pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/sandbox/backends", get(backends))
        .route("/api/sandbox/selection", get(selection))
        .route("/api/sandbox/session", put(put_session_backend))
}

#[cfg(test)]
mod tests {
    use super::{describe, SandboxRegistry};
    use crate::core::sandbox::config::SandboxConfig;
    use crate::core::sandbox::SandboxBackendKind;

    fn registry() -> SandboxRegistry {
        let config = SandboxConfig {
            default_backend: None,
            local_root: std::env::temp_dir().join("gb-sandbox-routes-test"),
            incus_bin: "incus".to_string(),
            container_instance: None,
            container_ephemeral: false,
            ssh_host: None,
            ssh_port: 22,
            ssh_user: "runner".to_string(),
            ssh_identity: None,
            serverless_url: None,
            serverless_token: None,
            serverless_health_path: None,
            probe_timeout: std::time::Duration::from_secs(30),
        };
        SandboxRegistry::new(&config, SandboxBackendKind::Local)
    }

    #[test]
    fn the_description_lists_every_backend_with_its_contract() {
        let items = describe(&registry());
        assert_eq!(items.len(), SandboxBackendKind::ALL.len());
        let local = items
            .iter()
            .find(|item| item["backend"] == "local")
            .expect("local must be described");
        assert_eq!(local["configured"], true);
        assert!(local["isolation"]
            .as_str()
            .unwrap_or_default()
            .contains("same host"));
        let ssh = items
            .iter()
            .find(|item| item["backend"] == "ssh")
            .expect("ssh must be described");
        // A backend this node cannot run is listed as unconfigured, so the
        // surface can say why a choice would fail instead of offering it.
        assert_eq!(ssh["configured"], false);
    }
}
