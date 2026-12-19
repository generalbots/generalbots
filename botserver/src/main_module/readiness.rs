//! Dependency-aware readiness: the probes behind `/ready` and the reason
//! string `/health` reports when the process cannot serve.
//!
//! Split out of `health.rs` (#3162) for two reasons: the file no longer grew
//! past its size budget, and the verdict became testable without a server —
//! `verdict()` is a pure function over the probe outcomes.

use axum::http::{header, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use std::sync::Arc;
use std::time::{Duration, Instant};

use botcore::shared::state::AppState;

/// Every dependency probe is bounded so `/ready` can never hang its caller.
/// Budget for one dependency probe. 500 ms reported a healthy Vault as
/// `unreachable` in production (2026-12-07): the cause was not the budget but
/// the probe sharing the process runtime, whose workers were seconds behind
/// (#3297). The Vault probe now runs on its own thread, so three seconds are
/// a real ceiling rather than a race against the scheduler.
pub const DEPENDENCY_TIMEOUT: Duration = Duration::from_millis(3000);

/// Stable, low-cardinality identity for HA readiness observations.
///
/// Operators may set `GB_REPLICA_ID` to the deployment's instance id.  The
/// hostname is a useful local fallback, but arbitrary host punctuation is
/// normalized so dashboards cannot be split into unbounded label values.  The
/// value is intentionally emitted only by authenticated `/ready`, never by
/// anonymous `/health`.
pub fn replica_id_from_values(configured: Option<&str>, hostname: Option<&str>) -> String {
    let raw = configured
        .or(hostname)
        .unwrap_or("unknown")
        .trim();
    let mut result = String::with_capacity(raw.len().min(64));
    for ch in raw.chars().take(64) {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
            result.push(ch);
        } else {
            result.push('_');
        }
    }
    if result.is_empty() {
        "unknown".to_string()
    } else {
        result
    }
}

fn replica_id() -> String {
    replica_id_from_values(
        std::env::var("GB_REPLICA_ID").ok().as_deref(),
        std::env::var("HOSTNAME").ok().as_deref(),
    )
}

/// One dependency's readiness result. Errors are logged, never returned to
/// clients: only the coarse status, the measured latency and — when the cause
/// is known — a secret-free reason leave this process.
#[derive(serde::Serialize)]
pub struct DependencyProbe {
    status: &'static str,
    latency_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
    /// Component facts a dashboard needs and a client must not have to guess
    /// (#3165): the local engine's state, model, window and slots. Never any
    /// prompt, tenant or credential content.
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<serde_json::Value>,
}

impl DependencyProbe {
    pub fn ok(started: Instant) -> Self {
        Self {
            status: "ok",
            latency_ms: elapsed_ms(started),
            reason: None,
            detail: None,
        }
    }

    pub fn fail(started: Instant) -> Self {
        Self {
            status: "fail",
            latency_ms: elapsed_ms(started),
            reason: None,
            detail: None,
        }
    }

    pub fn not_configured() -> Self {
        Self {
            status: "not_configured",
            latency_ms: 0,
            reason: None,
            detail: None,
        }
    }

    /// A failed probe whose cause is known and safe to publish, e.g.
    /// `vault: sealed`.
    pub fn failed_with_reason(started: Instant, reason: String) -> Self {
        Self {
            status: "fail",
            latency_ms: elapsed_ms(started),
            reason: Some(reason),
            detail: None,
        }
    }

    /// Attach the component facts that explain this status.
    pub fn with_detail(mut self, detail: serde_json::Value) -> Self {
        self.detail = Some(detail);
        self
    }

    pub fn is_failed(&self) -> bool {
        self.status == "fail"
    }
}

fn elapsed_ms(started: Instant) -> u64 {
    started.elapsed().as_millis().min(u64::MAX as u128) as u64
}

fn from_outcome(ok: bool, started: Instant) -> DependencyProbe {
    if ok {
        DependencyProbe::ok(started)
    } else {
        DependencyProbe::fail(started)
    }
}

async fn check_postgres(state: &Arc<AppState>) -> DependencyProbe {
    let pool = state.conn.clone();
    let started = Instant::now();
    let outcome = tokio::time::timeout(
        DEPENDENCY_TIMEOUT,
        tokio::task::spawn_blocking(move || {
            use diesel::prelude::*;
            let mut conn = pool.get().map_err(|e| format!("pool: {e}"))?;
            diesel::sql_query("SELECT 1")
                .execute(&mut conn)
                .map_err(|e| format!("query: {e}"))?;
            Ok::<(), String>(())
        }),
    )
    .await;
    let ok = match outcome {
        Ok(Ok(Ok(()))) => true,
        Ok(Ok(Err(e))) => {
            log::error!("[ready] postgres check failed: {e}");
            false
        }
        Ok(Err(e)) => {
            log::error!("[ready] postgres probe task failed: {e}");
            false
        }
        Err(_) => {
            log::error!(
                "[ready] postgres probe timed out after {}ms",
                DEPENDENCY_TIMEOUT.as_millis()
            );
            false
        }
    };
    from_outcome(ok, started)
}

#[cfg(feature = "cache")]
async fn check_cache(client: &redis::Client) -> DependencyProbe {
    let client = client.clone();
    let started = Instant::now();
    let outcome = tokio::time::timeout(
        DEPENDENCY_TIMEOUT,
        tokio::task::spawn_blocking(move || {
            let mut conn = client
                .get_connection_with_timeout(DEPENDENCY_TIMEOUT)
                .map_err(|e| format!("connect: {e}"))?;
            let reply = redis::cmd("PING")
                .query::<String>(&mut conn)
                .map_err(|e| format!("ping: {e}"))?;
            Ok::<bool, String>(reply.eq_ignore_ascii_case("PONG"))
        }),
    )
    .await;
    let ok = match outcome {
        Ok(Ok(Ok(value))) => value,
        Ok(Ok(Err(e))) => {
            log::error!("[ready] cache check failed: {e}");
            false
        }
        Ok(Err(e)) => {
            log::error!("[ready] cache probe task failed: {e}");
            false
        }
        Err(_) => {
            log::error!(
                "[ready] cache probe timed out after {}ms",
                DEPENDENCY_TIMEOUT.as_millis()
            );
            false
        }
    };
    from_outcome(ok, started)
}

async fn check_drive(
    drive: &Arc<dyn botlib::traits::DriveRepository>,
    bucket: &str,
) -> DependencyProbe {
    let drive = drive.clone();
    let bucket = bucket.to_string();
    let started = Instant::now();
    let outcome = tokio::time::timeout(DEPENDENCY_TIMEOUT, drive.head_bucket(&bucket)).await;
    let ok = match outcome {
        Ok(Ok(value)) => value,
        Ok(Err(e)) => {
            log::error!("[ready] drive check failed: {e}");
            false
        }
        Err(_) => {
            log::error!(
                "[ready] drive probe timed out after {}ms",
                DEPENDENCY_TIMEOUT.as_millis()
            );
            false
        }
    };
    from_outcome(ok, started)
}

/// Probes Vault through the unauthenticated health endpoint (#2385, #3162).
/// The previous implementation reported a hardcoded `not_configured`, so a
/// sealed Vault made the process answer `502` everywhere while `/ready` still
/// claimed every dependency was fine.
pub async fn check_vault() -> (DependencyProbe, botcoresecrets::VaultState) {
    let started = Instant::now();
    let health = botcoresecrets::vault_status::probe(DEPENDENCY_TIMEOUT).await;
    let probe = match health.state {
        botcoresecrets::VaultState::NotConfigured => DependencyProbe::not_configured(),
        state if state.serves_reads() => DependencyProbe::ok(started),
        _ => {
            log::error!("[ready] {}", health.reason());
            DependencyProbe::failed_with_reason(started, health.reason())
        }
    };
    (probe, health.state)
}

/// The readiness verdict. PostgreSQL is the only dependency whose failure makes
/// every request fail; a sealed or uninitialized Vault is the second, because
/// no secret — including `gbo/tables` — can be read. An unreachable Vault only
/// degrades: the process may still serve from a cached credential.
pub struct Verdict {
    pub status: &'static str,
    pub unavailable: bool,
    pub reasons: Vec<String>,
}

#[must_use]
pub fn verdict(
    postgres_failed: bool,
    others_failing: bool,
    vault_state: botcoresecrets::VaultState,
) -> Verdict {
    let vault_blocks = vault_state.blocks_service();
    let vault_sick = vault_state != botcoresecrets::VaultState::NotConfigured
        && !vault_state.serves_reads();

    let unavailable = postgres_failed || vault_blocks;
    let status = if unavailable {
        "unavailable"
    } else if others_failing || vault_sick {
        "degraded"
    } else {
        "ok"
    };

    let mut reasons = Vec::new();
    if postgres_failed {
        reasons.push("postgres: probe failed".to_string());
    }
    if vault_sick {
        reasons.push(format!("vault: {}", vault_state.as_str()));
    }
    Verdict {
        status,
        unavailable,
        reasons,
    }
}

pub async fn readiness_response(state: &Arc<AppState>) -> axum::response::Response {
    // All probes are independent: start them together and wait once.
    let postgres_future = check_postgres(state);
    let cache_future = async {
        #[cfg(feature = "cache")]
        {
            match state.cache.as_ref() {
                Some(client) => check_cache(client).await,
                None => DependencyProbe::not_configured(),
            }
        }
        #[cfg(not(feature = "cache"))]
        {
            DependencyProbe::not_configured()
        }
    };
    let drive_future = async {
        match state.drive.as_ref() {
            Some(drive) => check_drive(drive, &state.bucket_name).await,
            None => DependencyProbe::not_configured(),
        }
    };
    let llm_future = async {
        #[cfg(feature = "llm")]
        {
            super::readiness_llm::check_llm(state).await
        }
        #[cfg(not(feature = "llm"))]
        {
            DependencyProbe::not_configured()
        }
    };
    let (postgres, cache, drive, llm, (vault, vault_state)) = tokio::join!(
        postgres_future,
        cache_future,
        drive_future,
        llm_future,
        check_vault()
    );

    let others_failing = [&cache, &drive, &llm].iter().any(|probe| probe.is_failed());
    let mut failing: Vec<&'static str> = Vec::new();
    for (name, probe) in [
        ("postgres", &postgres),
        ("cache", &cache),
        ("drive", &drive),
        ("llm", &llm),
        ("vault", &vault),
    ] {
        if probe.is_failed() {
            failing.push(name);
        }
    }

    let mut verdict = verdict(postgres.is_failed(), others_failing, vault_state);
    let draining = super::scale_runtime::is_draining();
    if draining {
        verdict.status = "draining";
        verdict.unavailable = true;
        verdict.reasons.push("draining: replica removed from edge rotation".to_string());
    }
    let code = if verdict.unavailable {
        StatusCode::SERVICE_UNAVAILABLE
    } else {
        StatusCode::OK
    };

    let build_date = botcore::product::build_info::build_date();
    let commit = botcore::product::build_info::commit();
    // #3279 — local-engine admission telemetry: active slots, queue depth per
    // class, queue wait, time to first token, decode throughput, completion
    // latency and refusals by reason. It stays on this authenticated route,
    // never on the anonymous liveness payload.
    #[cfg(feature = "llm")]
    let llm_admission = botllm::admission::snapshot();
    #[cfg(not(feature = "llm"))]
    let llm_admission = serde_json::Value::Null;
    let correlation_id = uuid::Uuid::new_v4().to_string();
    let payload = axum::Json(serde_json::json!({
            "status": verdict.status,
            "service": "botserver",
            "replica_id": replica_id(),
            "version": botcore::product::build_info::version(),
            "tls": super::tls_state::snapshot(),
            "build_date": build_date,
            "commit": commit,
            "role": super::scale_runtime::role().as_str(),
            "draining": draining,
            "failing": failing,
            "reasons": verdict.reasons,
            "admission": super::admission_snapshot(),
            "llm_admission": llm_admission,
            "dependencies": {
                "postgres": postgres,
                "cache": cache,
                "drive": drive,
                "llm": llm,
                "vault": vault
            }
        }));
    let mut response = (code, payload).into_response();
    // #4142 — a drain or rolling restart must be actionable at the edge. The
    // bounded retry hint is safe for both a load balancer and the desktop
    // shell; it is never an instruction to retry writes.
    if verdict.unavailable {
        response.headers_mut().insert(
            header::RETRY_AFTER,
            HeaderValue::from_static("3"),
        );
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        );
    }
    if let Ok(value) = HeaderValue::from_str(&correlation_id) {
        response.headers_mut().insert("x-gb-correlation-id", value);
    }
    response
}

#[cfg(test)]
#[path = "readiness_tests.rs"]
mod tests;
