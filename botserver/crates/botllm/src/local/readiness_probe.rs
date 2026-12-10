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

/// Default budget for one probe. The engine is on loopback, but the host may be
/// CPU-shared: the probing task can be descheduled between sending the request
/// and reading the answer, so a 1.5 s total budget refused engines that answer
/// in under a millisecond. Ten seconds still bounds a hung engine without
/// turning a busy host into `unreachable`.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(10);

/// Environment variable with the probe budget in milliseconds. Operators on a
/// slower host can raise it; [`parse_probe_timeout`] validates the value so a
/// typo falls back to [`PROBE_TIMEOUT`] instead of disabling the guard.
pub const PROBE_TIMEOUT_ENV: &str = "GB_LLM_PROBE_TIMEOUT_MS";

/// A healthy verdict is reused for this long, so a turn does not pay two HTTP
/// round trips in front of every generation. Only facts are cached; the verdict
/// is recomputed per call because the expectation can differ.
pub const CACHE_TTL: Duration = Duration::from_secs(3);

/// The probe budget this deployment uses: [`PROBE_TIMEOUT`] unless the operator
/// overrides it through [`PROBE_TIMEOUT_ENV`].
pub fn probe_timeout() -> Duration {
    parse_probe_timeout(std::env::var(PROBE_TIMEOUT_ENV).ok().as_deref())
}

pub(crate) fn parse_probe_timeout(raw: Option<&str>) -> Duration {
    let Some(raw) = raw else {
        return PROBE_TIMEOUT;
    };
    match raw.trim().parse::<u64>() {
        Ok(ms) if ms > 0 => Duration::from_millis(ms),
        Ok(_) => {
            log::warn!(
                "[llm_engine] {PROBE_TIMEOUT_ENV}=0 is not usable; keeping {PROBE_TIMEOUT:?}"
            );
            PROBE_TIMEOUT
        }
        Err(error) => {
            log::warn!(
                "[llm_engine] {PROBE_TIMEOUT_ENV}={raw} is not a number ({error}); keeping \
                 {PROBE_TIMEOUT:?}"
            );
            PROBE_TIMEOUT
        }
    }
}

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
/// loaded (a loading engine has no props to read). `timeout` is the total
/// budget for the whole probe, so a health answer that barely fits cannot leave
/// the evaluation without props.
///
/// The probe runs on a blocking thread with its own current-thread runtime. The
/// turn pipeline shares the main tokio runtime with every streaming response:
/// on a CPU-shared host those workers can stay busy longer than the probe
/// budget, and a probe future on that runtime then misses its own deadline
/// without ever touching the engine. A blocking thread sits outside that worker
/// pool, so the budget measures the engine's answer instead of our scheduler.
pub async fn probe(base_url: &str, timeout: Duration) -> EngineFacts {
    let target = origin(base_url);
    let base = base_url.to_string();
    match tokio::task::spawn_blocking(move || probe_blocking(&base, timeout)).await {
        Ok(facts) => facts,
        Err(error) => {
            log::warn!("[llm_engine] probe task for {target} failed: {error}");
            EngineFacts::default()
        }
    }
}

fn probe_blocking(base_url: &str, timeout: Duration) -> EngineFacts {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            log::warn!("[llm_engine] cannot build the probe runtime: {error}");
            return EngineFacts::default();
        }
    };
    runtime.block_on(async {
        match tokio::time::timeout(timeout, probe_within(base_url, timeout)).await {
            Ok(facts) => facts,
            Err(_) => {
                log::debug!(
                    "[llm_engine] probe of {} did not finish within {timeout:?}",
                    origin(base_url)
                );
                EngineFacts::default()
            }
        }
    })
}

async fn probe_within(base_url: &str, timeout: Duration) -> EngineFacts {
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
            // No answer at all (refused, reset or timed out): keep the facts
            // `Unknown` so `evaluate` fails closed and the turn carries the
            // typed `local_engine_not_ready` refusal instead of surfacing a
            // generic provider error mid-stream.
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
            let facts = probe(base_url, probe_timeout()).await;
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
