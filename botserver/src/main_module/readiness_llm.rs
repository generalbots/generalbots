//! The `llm` dependency probe (#3165, split out of `readiness.rs`).
//!
//! Two very different things are called "the model endpoint":
//!
//! - A **remote provider**: the only question a readiness route can answer
//!   cheaply is "is the endpoint reachable", so a bounded TCP connect is the
//!   probe.
//! - A **local `llama-server`**: a bound port means nothing. The process binds
//!   before the weights are mapped and queues completions until they are, so
//!   the probe asks the engine's own contract instead
//!   ([`botllm::local::readiness`]): `/health` (is a model loaded?) and
//!   `/props` (which model, how much context per slot, how many slots).
//!
//! The verdict is attached to the probe as `detail`, so `/api/ready` answers
//! both "can this replica serve chat" and "why not".

use std::sync::Arc;
use std::time::Instant;

use botcore::shared::state::AppState;

use super::readiness::{DependencyProbe, DEPENDENCY_TIMEOUT};

/// Extracts host and port from an LLM endpoint URL without depending on the
/// feature-gated `monitoring` module.
fn host_port(url: &str, default_port: u16) -> Option<(String, u16)> {
    let rest = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
        .unwrap_or(url);
    let authority = rest.split(['/', '?', '#']).next()?;
    let authority = authority.rsplit('@').next()?;
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => (host, port.parse::<u16>().ok()?),
        None => (authority, default_port),
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    if host.is_empty() {
        return None;
    }
    Some((host.to_string(), port))
}

/// The engine on this machine, never another host that happens to answer.
pub fn is_loopback(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

/// Probe the LLM dependency.
pub async fn check_llm(state: &Arc<AppState>) -> DependencyProbe {
    let started = Instant::now();
    if state.llm_provider.is_none() {
        return DependencyProbe::not_configured();
    }
    // #3243 — the endpoint comes from Settings → Model (`gbo/llm`), never from
    // `LLM_URL`/`OLLAMA_HOST`. With no endpoint configured there is nothing to
    // probe, so the dependency is reported as configured.
    let url = botcore::config::llm_url();
    if url.trim().is_empty() {
        return DependencyProbe::ok(started);
    }
    let Some((host, port)) = host_port(&url, 8081) else {
        return DependencyProbe::ok(started);
    };
    if is_loopback(&host) {
        return probe_local_engine(&url, started).await;
    }
    if reachable(host, port).await {
        DependencyProbe::ok(started)
    } else {
        DependencyProbe::failed_with_reason(started, "llm: endpoint not reachable".to_string())
    }
}

/// A remote provider: is the endpoint reachable at all?
async fn reachable(host: String, port: u16) -> bool {
    let outcome = tokio::time::timeout(
        DEPENDENCY_TIMEOUT,
        tokio::task::spawn_blocking(move || {
            use std::net::{TcpStream, ToSocketAddrs};
            let Ok(addresses) = (host.as_str(), port).to_socket_addrs() else {
                return false;
            };
            for address in addresses {
                if TcpStream::connect_timeout(&address, DEPENDENCY_TIMEOUT).is_ok() {
                    return true;
                }
            }
            false
        }),
    )
    .await;
    match outcome {
        Ok(Ok(value)) => value,
        Ok(Err(e)) => {
            log::error!("[ready] llm probe task failed: {e}");
            false
        }
        Err(_) => {
            log::error!(
                "[ready] llm probe timed out after {}ms",
                DEPENDENCY_TIMEOUT.as_millis()
            );
            false
        }
    }
}

/// The engine on this machine: ask its readiness contract, not its port.
async fn probe_local_engine(url: &str, started: Instant) -> DependencyProbe {
    use botllm::local::readiness::{readiness, Expectation, MIN_PER_SLOT_CTX};

    // The engine's `--parallel` is what the admission gate admits; a mismatch
    // means some of the admitted capacity cannot run.
    let gate_slots = botllm::admission::local_gate().policy().slots();
    let configured_model = botcore::config::llm_model();
    let expectation = Expectation {
        model: (!configured_model.trim().is_empty()
            && configured_model.to_ascii_lowercase().ends_with(".gguf"))
        .then(|| configured_model.trim().to_string()),
        min_per_slot_ctx: MIN_PER_SLOT_CTX,
        slots: u32::try_from(gate_slots).ok(),
    };
    let verdict = readiness(url, &expectation).await;
    let detail = match serde_json::to_value(&verdict) {
        Ok(detail) => detail,
        Err(e) => {
            log::warn!("[ready] engine verdict could not be serialised: {e}");
            serde_json::Value::Null
        }
    };
    if verdict.is_ready() {
        return DependencyProbe::ok(started).with_detail(detail);
    }
    let reason = verdict
        .reason
        .clone()
        .unwrap_or_else(|| format!("llm: engine {}", verdict.state.as_str()));
    log::error!("[ready] {reason}");
    DependencyProbe::failed_with_reason(started, reason).with_detail(detail)
}

#[cfg(test)]
#[path = "readiness_llm_tests.rs"]
mod readiness_llm_tests;
