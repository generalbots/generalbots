//! Probing the local engine and holding the answer for a moment (#3165).
//!
//! Split from `readiness.rs` for the size budget: the contract (what the engine
//! must report) is pure and lives there; this module talks to the engine, keeps
//! one probe per `CACHE_TTL` and turns the verdict into the typed refusal the
//! turn path returns.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::readiness::{
    evaluate, health_answer, props_facts, EngineFacts, EngineReadiness, Expectation, HealthAnswer,
};
use super::readiness_refusal::EngineRefusal;

/// Budget for one probe. The engine is on loopback: an answer that takes longer
/// than this is a hung engine, not a slow one.
pub const PROBE_TIMEOUT: Duration = Duration::from_millis(1_500);

/// A healthy verdict is reused for this long, so a turn does not pay two HTTP
/// round trips in front of every generation. Only facts are cached; the verdict
/// is recomputed per call because the expectation can differ.
pub const CACHE_TTL: Duration = Duration::from_secs(3);

/// `http://host:port/…` → `http://host:port`, so `/health` and `/props` reach
/// the engine's origin rather than the chat-completions path.
pub fn origin(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/');
    match trimmed.find("://") {
        Some(scheme_end) => {
            let after_scheme = scheme_end + 3;
            match trimmed[after_scheme..].find('/') {
                Some(path_at) => trimmed[..after_scheme + path_at].to_string(),
                None => trimmed.to_string(),
            }
        }
        None => trimmed.to_string(),
    }
}

/// Probe the engine once: `/health` first, then `/props` only when a model is
/// loaded (a loading engine has no props to read).
pub async fn probe(base_url: &str, timeout: Duration) -> EngineFacts {
    let base = origin(base_url);
    if base.is_empty() {
        return EngineFacts::default();
    }
    let client = match reqwest::Client::builder()
        .connect_timeout(timeout)
        .timeout(timeout)
        .build()
    {
        Ok(client) => client,
        Err(error) => {
            log::warn!("[llm_engine] cannot build the probe client: {error}");
            return EngineFacts::default();
        }
    };
    let health = match client.get(format!("{base}/health")).send().await {
        Ok(response) => {
            let status = response.status().as_u16();
            let body = response.text().await.unwrap_or_default();
            health_answer(status, &body)
        }
        Err(error) => {
            // No answer at all: the completion request will fail with the
            // connection error the pipeline already classifies, so the guard
            // stays out of the way.
            log::debug!("[llm_engine] /health did not answer at {base}: {error}");
            HealthAnswer::Unknown
        }
    };
    let mut facts = EngineFacts {
        health,
        ..EngineFacts::default()
    };
    if facts.health != HealthAnswer::Ready {
        return facts;
    }
    if let Ok(response) = client.get(format!("{base}/props")).send().await {
        if response.status().is_success() {
            if let Ok(body) = response.text().await {
                if let Some((model, per_slot_ctx, slots)) = props_facts(&body) {
                    facts.model = model;
                    facts.per_slot_ctx = per_slot_ctx;
                    facts.slots = slots;
                }
            }
        }
    }
    facts
}

/// Facts probed recently, so a turn costs at most one probe per [`CACHE_TTL`].
static CACHED: Mutex<Option<(Instant, EngineFacts)>> = Mutex::new(None);

/// The last verdict this process reached, for the readiness route and the
/// replica metrics. `None` before the first probe.
pub fn last() -> Option<EngineReadiness> {
    let cached = CACHED.lock().ok()?;
    cached
        .as_ref()
        .map(|(_, facts)| evaluate(facts, &Expectation::any_model()))
}

fn cached_facts() -> Option<EngineFacts> {
    let cached = CACHED.lock().ok()?;
    match cached.as_ref() {
        Some((at, facts)) if at.elapsed() < CACHE_TTL => Some(facts.clone()),
        _ => None,
    }
}

pub(crate) fn store_facts(facts: &EngineFacts) {
    if let Ok(mut cached) = CACHED.lock() {
        *cached = Some((Instant::now(), facts.clone()));
    }
}

/// The guard every local generation runs: probe (cached), then refuse with a
/// typed error rather than queue behind a model that cannot answer.
pub async fn ensure_ready(
    base_url: &str,
    expect: &Expectation,
) -> Result<EngineReadiness, EngineRefusal> {
    let verdict = readiness(base_url, expect).await;
    match verdict.refusal() {
        Some(refusal) => {
            log::warn!(
                target: "gb.llm_engine",
                "event=llm_engine_not_ready state={} model={} ctx_per_slot={} slots={} — the turn \
                 is refused instead of queueing behind an engine that cannot answer",
                verdict.state.as_str(),
                verdict.model.as_deref().unwrap_or("unknown"),
                verdict.per_slot_ctx.map_or_else(|| "unknown".to_string(), |ctx| ctx.to_string()),
                verdict.slots.map_or_else(|| "unknown".to_string(), |slots| slots.to_string()),
            );
            Err(refusal)
        }
        None => Ok(verdict),
    }
}

/// The verdict without the refusal: used by the readiness route, which reports
/// the engine's state instead of failing a turn.
pub async fn readiness(base_url: &str, expect: &Expectation) -> EngineReadiness {
    let facts = match cached_facts() {
        Some(facts) => facts,
        None => {
            let facts = probe(base_url, PROBE_TIMEOUT).await;
            store_facts(&facts);
            facts
        }
    };
    evaluate(&facts, expect)
}

/// Forget the cached facts (a test, or a runtime restart that changes the
/// model). The next guard call probes again.
pub fn invalidate() {
    if let Ok(mut cached) = CACHED.lock() {
        *cached = None;
    }
}
