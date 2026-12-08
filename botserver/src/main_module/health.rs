//! Health check, readiness and client error handlers.
//!
//! Readiness and its probes live in `readiness.rs` (#3162); this module keeps
//! the public liveness surface, the wired routes and the shared admission
//! snapshot.

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::Json;
use std::sync::Arc;

use botcore::shared::state::AppState;

/// #2530 Phase 3 — content-free view of the memory-admission policy. The
/// cgroup ceiling and derived request budget are read once on first use and
/// cached; no document bytes, names or tenant ids ever enter this snapshot.
static ADMISSION: std::sync::OnceLock<botcore::MemoryAdmission> = std::sync::OnceLock::new();

pub fn admission_snapshot() -> botcore::AdmissionSnapshot {
    ADMISSION
        .get_or_init(botcore::MemoryAdmission::from_system)
        .snapshot()
}

/// How long the anonymous `/health` surface reuses one Vault probe. The route
/// is unauthenticated, so a monitoring poll must not open a connection to Vault
/// on every request; two seconds is shorter than any useful poll interval and
/// long enough to absorb a burst.
const VAULT_PUBLIC_CACHE_TTL: std::time::Duration = std::time::Duration::from_millis(2000);

static VAULT_PUBLIC_CACHE: std::sync::Mutex<
    Option<(std::time::Instant, botcoresecrets::VaultHealth)>,
> = std::sync::Mutex::new(None);

/// Vault state for the anonymous health surface, reused for
/// [`VAULT_PUBLIC_CACHE_TTL`]. A poisoned lock falls back to a fresh probe
/// instead of failing the endpoint.
async fn cached_vault_health() -> botcoresecrets::VaultHealth {
    let cached = VAULT_PUBLIC_CACHE
        .lock()
        .ok()
        .and_then(|guard| *guard)
        .filter(|(at, _)| at.elapsed() < VAULT_PUBLIC_CACHE_TTL);
    if let Some((_, health)) = cached {
        return health;
    }
    let health = botcoresecrets::vault_status::probe(super::readiness::DEPENDENCY_TIMEOUT).await;
    if let Ok(mut guard) = VAULT_PUBLIC_CACHE.lock() {
        *guard = Some((std::time::Instant::now(), health));
    }
    health
}

/// GET /ready — dependency-aware readiness for load balancers and the sidecar.
pub async fn health_ready(
    State(state): State<Arc<AppState>>,
) -> (StatusCode, Json<serde_json::Value>) {
    super::readiness::readiness_response(&state).await
}

/// GET /api/health — the public liveness surface with one database checkout
/// and one bounded Vault probe. It names the cause when the process cannot
/// serve, so a sealed Vault reads `vault: sealed` instead of a generic database
/// error (#3162); no build metadata or admission telemetry is added.
pub async fn health_check(
    State(state): State<Arc<AppState>>,
) -> (StatusCode, Json<serde_json::Value>) {
    let pool = state.conn.clone();
    let db_ok = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        tokio::task::spawn_blocking(move || pool.get().is_ok()),
    )
    .await
    .unwrap_or(Ok(false))
    .unwrap_or(false);

    // Keep the public health surfaces on the same bounded Vault probe cache.
    // `/api/health` is polled by every HA replica and must not create a fresh
    // Vault request per monitor tick (or behave differently from `/health`).
    let vault = cached_vault_health().await;
    let verdict = super::readiness::verdict(!db_ok, false, vault.state);
    let code = if verdict.unavailable {
        StatusCode::SERVICE_UNAVAILABLE
    } else {
        StatusCode::OK
    };

    // #2756, #2757 — `/api/health` is public; return only liveness, never
    // build metadata or admission telemetry. The reason is a coarse dependency
    // state (`vault: sealed`), never a path, token or value.
    let body = liveness_payload_with_reason(
        verdict.status,
        Some(db_ok),
        verdict.reasons.first().map(String::as_str),
    );
    (code, Json(body))
}

#[derive(serde::Deserialize)]
pub(crate) struct HealthQuery {
    deep: Option<u8>,
}

/// Detect `?deep=1`, which asks for diagnostics served only by the
/// authenticated `/ready` route. On `/health` it is downgraded, never honoured
/// (#2756). Pure so the rule is testable without a running server.
fn deep_probe_requested(deep: Option<u8>) -> bool {
    deep == Some(1)
}

/// Public liveness payload. Never include build metadata, commit hashes or
/// admission/cgroup telemetry here (or on `/api/health`): both endpoints are
/// anonymous, and that data fingerprints an unconfigured install (#2756, #2757).
/// Deep dependency probes stay on the authenticated `/ready` route only.
fn liveness_payload(status: &str, database: Option<bool>) -> serde_json::Value {
    let mut body = serde_json::json!({
        "status": status,
        "service": "botserver",
        "version": botcore::product::build_info::version(),
        "tls": super::tls_state::snapshot(),
    });
    if let Some(ok) = database {
        body["database"] = serde_json::json!(ok);
    }
    body
}

/// Same payload plus the one reason the process cannot serve, e.g.
/// `vault: sealed`. The reason is a fixed vocabulary produced by the
/// dependency probe, never a formatted error (which could carry a path).
fn liveness_payload_with_reason(
    status: &str,
    database: Option<bool>,
    reason: Option<&str>,
) -> serde_json::Value {
    let mut body = liveness_payload(status, database);
    if let Some(reason) = reason {
        body["reason"] = serde_json::json!(reason);
    }
    body
}

/// Anonymous `/health`. Fast and liveness-first: it never builds a database
/// pool, never serialises admission telemetry and never returns build metadata
/// beyond the version already published here (#2756, #2757). What it does add
/// is the one fact an operator needs while the site is down: a sealed or
/// uninitialized Vault answers `503` with `vault: sealed` (#3162), instead of a
/// constant `200` that hides the cause. The probe is cached for two seconds so
/// a monitoring poll cannot amplify into Vault traffic. `?deep=1` is still
/// downgraded to this same body — the dependency map stays on `/ready`.
pub async fn health_check_simple(
    Query(query): Query<HealthQuery>,
) -> (StatusCode, Json<serde_json::Value>) {
    if deep_probe_requested(query.deep) {
        log::debug!("deep probe requested on public /health; downgraded to liveness (#2756)");
    }
    let health = cached_vault_health().await;
    let verdict = super::readiness::verdict(false, false, health.state);
    let code = if verdict.unavailable {
        StatusCode::SERVICE_UNAVAILABLE
    } else {
        StatusCode::OK
    };
    // `not_configured` and `unreachable` keep the payload identical to the old
    // stub: no reason, no dependency object, so an unconfigured install
    // fingerprints exactly as before.
    let reason = if verdict.unavailable {
        verdict.reasons.first().map(String::as_str)
    } else {
        None
    };
    (code, Json(liveness_payload_with_reason(verdict.status, None, reason)))
}

#[derive(serde::Deserialize)]
pub struct ClientErrorsRequest {
    errors: Vec<ClientErrorData>,
}

#[derive(serde::Deserialize)]
pub struct ClientErrorData {
    #[serde(default)]
    r#type: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    stack: Option<String>,
    #[serde(default)]
    url: String,
    #[serde(default)]
    timestamp: String,
}

pub async fn receive_client_errors(
    Json(payload): Json<ClientErrorsRequest>,
) -> (StatusCode, Json<serde_json::Value>) {
    for error in &payload.errors {
        log::error!(
            "[CLIENT ERROR] {} | {} | {} | URL: {} | Stack: {}",
            error.timestamp,
            error.r#type,
            error.message,
            error.url,
            error.stack.as_deref().unwrap_or("<no stack>")
        );
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "status": "received",
            "count": payload.errors.len()
        })),
    )
}

#[cfg(test)]
#[path = "health_public_tests.rs"]
mod public_health_tests;
