//! The local engine's readiness contract (#3165, parent #3123).
//!
//! A `llama-server` process accepts a TCP connection the moment it binds, long
//! before it can answer a token: it answers `/health` with `503` while the GGUF
//! is being mapped, and it *queues* a completion request until the model is
//! loaded instead of refusing it. A turn that only checks that the port is open
//! therefore hangs (or times out with a generic 500) exactly when the engine is
//! cold, which is the moment a person is most likely to be waiting.
//!
//! This module turns the engine's own answers into a verdict:
//!
//! - `/health` — is a model loaded at all, or is the process still loading?
//! - `/props` — which model did it open, how many tokens does one slot see, and
//!   how many slots are there?
//!
//! [`evaluate`] is a pure function over those facts, so the contract is
//! testable without an engine. [`ensure_ready`] is the guard callers use: it
//! probes at most every [`CACHE_TTL`] and returns a typed [`EngineRefusal`]
//! instead of sending a request that cannot be served.
//!
//! The rules are the same ones the startup guard applies before launch
//! (`botsettings::on_device_ai::engine_guard`): a model has to be loaded, every
//! slot needs a usable context, and the engine must not open fewer slots than
//! the admission gate in front of it admits.

use serde::Deserialize;

/// Tokens one slot must see, whatever the profile. Matches the launcher guard
/// (`botsettings::on_device_ai::engine_guard::MIN_PER_SLOT_CTX`): a window
/// below this cannot hold a system prompt plus one exchange.
pub const MIN_PER_SLOT_CTX: u32 = 2_048;

/// What the engine says about itself right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineState {
    /// A model is loaded, the context is usable and the slots fit.
    Ready,
    /// The process bound the port but the weights are not loaded yet.
    Loading,
    /// Nothing answered on the endpoint.
    Unreachable,
    /// The engine serves a different model file than the one configured.
    ModelMismatch,
    /// One slot sees fewer tokens than [`MIN_PER_SLOT_CTX`].
    ContextTooSmall,
    /// The engine opened fewer slots than the admission gate admits.
    SlotsShort,
    /// No local endpoint is configured at all.
    NotConfigured,
}

impl EngineState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Loading => "loading",
            Self::Unreachable => "unreachable",
            Self::ModelMismatch => "model_mismatch",
            Self::ContextTooSmall => "context_too_small",
            Self::SlotsShort => "slots_short",
            Self::NotConfigured => "not_configured",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Some(match code {
            "ready" => Self::Ready,
            "loading" => Self::Loading,
            "unreachable" => Self::Unreachable,
            "model_mismatch" => Self::ModelMismatch,
            "context_too_small" => Self::ContextTooSmall,
            "slots_short" => Self::SlotsShort,
            "not_configured" => Self::NotConfigured,
            _ => return None,
        })
    }

    pub fn is_ready(self) -> bool {
        self == Self::Ready
    }

    /// How long a caller should wait before asking again. `0` means asking
    /// again cannot help: the configuration has to change.
    pub fn retry_after_ms(self) -> u64 {
        match self {
            Self::Ready => 0,
            Self::Loading => 5_000,
            Self::Unreachable => 3_000,
            Self::ModelMismatch
            | Self::ContextTooSmall
            | Self::SlotsShort
            | Self::NotConfigured => 0,
        }
    }
}

/// What `/health` said.
///
/// `Unknown` is deliberate: the guard in front of a turn must never refuse a
/// turn because an endpoint on loopback happens not to implement llama.cpp's
/// contract (another local server, a build without `/health`). Evidence of a
/// problem refuses; absence of evidence leaves the existing behaviour alone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HealthAnswer {
    #[default]
    Unknown,
    /// The engine bound the port and says the model is still loading.
    Loading,
    /// A model is loaded.
    Ready,
    /// The engine answered with a failure.
    Failed,
}

/// The facts `/health` and `/props` report. Every field is optional because an
/// older engine may not publish it; a missing answer is never a mismatch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EngineFacts {
    /// What `/health` answered.
    pub health: HealthAnswer,
    /// `model_path` (or `model_alias`) from `/props`.
    pub model: Option<String>,
    /// `default_generation_settings.n_ctx` — tokens one slot really sees.
    pub per_slot_ctx: Option<u32>,
    /// `total_slots` — generations the engine runs at once.
    pub slots: Option<u32>,
}

/// What this deployment asked the engine for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Expectation {
    /// Model file or alias the engine must have loaded. `None` skips the check.
    pub model: Option<String>,
    /// Minimum tokens per slot.
    pub min_per_slot_ctx: u32,
    /// Slots the admission gate admits. `None` skips the check.
    pub slots: Option<u32>,
}

impl Expectation {
    /// The window every deployment needs: some model, a usable context, any
    /// slot count.
    pub fn any_model() -> Self {
        Self {
            model: None,
            min_per_slot_ctx: MIN_PER_SLOT_CTX,
            slots: None,
        }
    }

    /// The model the request names, ignoring the placeholders the local
    /// provider path uses (`local`, a URL).
    ///
    /// Only a GGUF file name is compared: the engine reports a path or an alias
    /// of the file it opened, while the configured model may be a display name
    /// ("Qwen 2.5 7B"). Comparing those would refuse every turn of a healthy
    /// engine, so the check applies only when the request names the file.
    pub fn for_request(model: &str, gate_slots: Option<usize>) -> Self {
        let named = model.trim();
        let looks_like_a_file = named.to_ascii_lowercase().ends_with(".gguf");
        Self {
            model: looks_like_a_file.then(|| named.to_string()),
            min_per_slot_ctx: MIN_PER_SLOT_CTX,
            slots: gate_slots.and_then(|slots| u32::try_from(slots).ok()),
        }
    }
}

/// The verdict: one state plus the facts that produced it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct EngineReadiness {
    pub state: EngineState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub per_slot_ctx: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slots: Option<u32>,
    /// Minimum context required per slot by the effective readiness check.
    pub required_per_slot_ctx: u32,
    /// Slot capacity the admission gate expects from the engine.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_slots: Option<u32>,
    /// Capacity that callers may safely use.  It is only published when the
    /// complete readiness contract passed; observed values on a failing
    /// engine are diagnostic, not an admission grant.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effective_per_slot_ctx: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effective_slots: Option<u32>,
    /// English sentence naming the objection; `None` when ready.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub retry_after_ms: u64,
}

impl EngineReadiness {
    fn verdict(
        state: EngineState,
        facts: &EngineFacts,
        expect: &Expectation,
        reason: Option<String>,
    ) -> Self {
        let effective = state.is_ready();
        Self {
            state,
            model: facts.model.clone(),
            per_slot_ctx: facts.per_slot_ctx,
            slots: facts.slots,
            required_per_slot_ctx: expect.min_per_slot_ctx,
            expected_slots: expect.slots,
            effective_per_slot_ctx: effective.then_some(facts.per_slot_ctx).flatten(),
            effective_slots: effective.then_some(facts.slots).flatten(),
            reason,
            retry_after_ms: state.retry_after_ms(),
        }
    }

    pub fn is_ready(&self) -> bool {
        self.state.is_ready()
    }

    /// The typed refusal for this verdict; `None` when the engine can serve.
    pub fn refusal(&self) -> Option<EngineRefusal> {
        (!self.is_ready()).then(|| EngineRefusal {
            state: self.state,
            retry_after_ms: self.retry_after_ms,
            reason: self.reason.clone(),
        })
    }
}

/// Decide whether a local engine described by `facts` is usable.
///
/// Order matters: an engine that is still loading says nothing about the model,
/// so it is reported as loading before any comparison runs.
pub fn evaluate(facts: &EngineFacts, expect: &Expectation) -> EngineReadiness {
    use EngineState as State;

    match facts.health {
        HealthAnswer::Loading => {
            return EngineReadiness::verdict(
                State::Loading,
                facts,
                expect,
                Some(
                    "The local model is still loading; the engine will answer shortly.".to_string(),
                ),
            )
        }
        HealthAnswer::Failed => {
            return EngineReadiness::verdict(
                State::Unreachable,
                facts,
                expect,
                Some("The local model engine cannot answer on its endpoint.".to_string()),
            )
        }
        // A loopback endpoint is selected as the local engine.  An unknown
        // health response is therefore not evidence that it can serve a
        // generation; fail closed instead of queueing behind a proxy, stale
        // process, or malformed health handler.
        HealthAnswer::Unknown => {
            return EngineReadiness::verdict(
                State::Unreachable,
                facts,
                expect,
                Some("The local model engine returned an unknown health response.".to_string()),
            )
        }
        HealthAnswer::Ready => {}
    }

    if let Some(expected) = expect.model.as_deref() {
        if let Some(loaded) = facts.model.as_deref() {
            if !model_matches(expected, loaded) {
                return EngineReadiness::verdict(
                    State::ModelMismatch,
                    facts,
                    expect,
                    Some(format!(
                        "The local engine loaded {loaded} but {expected} was configured."
                    )),
                );
            }
        }
    }

    if let Some(ctx) = facts.per_slot_ctx {
        if ctx < expect.min_per_slot_ctx {
            return EngineReadiness::verdict(
                State::ContextTooSmall,
                facts,
                expect,
                Some(format!(
                    "The local engine gives every slot {ctx} tokens; at least {} are required.",
                    expect.min_per_slot_ctx
                )),
            );
        }
    }

    if let (Some(expected), Some(opened)) = (expect.slots, facts.slots) {
        if opened < expected {
            return EngineReadiness::verdict(
                State::SlotsShort,
                facts,
                expect,
                Some(format!(
                    "The local engine opened {opened} slot(s) but the gate admits {expected}."
                )),
            );
        }
    }

    EngineReadiness::verdict(State::Ready, facts, expect, None)
}

/// Whether the loaded model is the one that was configured.
///
/// `llama-server` reports a path (`/…/Qwen2.5-7B-Instruct-Q4_K_M.gguf`) and, on
/// builds that support it, an alias. The configured value is a file name or the
/// alias, so a suffix match is the honest comparison; a value that names no
/// extension still has to appear in the loaded name.
pub fn model_matches(expected: &str, loaded: &str) -> bool {
    let expected = expected.trim();
    if expected.is_empty() {
        return true;
    }
    let expected_lower = expected.to_ascii_lowercase();
    let loaded_lower = loaded.to_ascii_lowercase();
    let expected_file = expected_lower
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(&expected_lower)
        .to_string();
    loaded_lower.ends_with(&expected_file) || loaded_lower.contains(&expected_lower)
}

/// The `/health` answer, as `llama-server` reports it.
#[derive(Debug, Deserialize)]
struct HealthBody {
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    error: Option<HealthError>,
}

#[derive(Debug, Deserialize)]
struct HealthError {
    #[serde(default)]
    message: Option<String>,
}

/// Turn a `/health` response into a [`HealthAnswer`].
///
/// `llama-server` answers `200 {"status":"ok"}` once the model is loaded,
/// `503 {"error":{"message":"Loading model"}}` (or `{"status":"loading"}` on
/// newer builds) while it maps the weights, and a `5xx` when it cannot serve.
/// Anything else — a `404` from a server without this route, a body that is not
/// JSON, or a successful response without a recognised status — is `Unknown`.
/// The readiness evaluator fails closed for that state because the loopback
/// endpoint was explicitly selected as the local engine.
pub fn health_answer(status: u16, body: &str) -> HealthAnswer {
    let parsed: Option<HealthBody> = serde_json::from_str(body).ok();
    let failed_message = parsed
        .as_ref()
        .and_then(|parsed| parsed.error.as_ref())
        .and_then(|error| error.message.as_deref())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let reported = parsed
        .as_ref()
        .and_then(|parsed| parsed.status.as_deref())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if status == 200 && (reported == "ok" || reported == "ready") {
        return HealthAnswer::Ready;
    }
    if status == 503 || reported.contains("loading") || failed_message.contains("loading") {
        return HealthAnswer::Loading;
    }
    if (500..=599).contains(&status) || reported == "error" {
        return HealthAnswer::Failed;
    }
    HealthAnswer::Unknown
}

/// The parts of `/props` this contract reads.
#[derive(Debug, Deserialize)]
struct PropsBody {
    #[serde(default)]
    total_slots: Option<u32>,
    #[serde(default)]
    model_path: Option<String>,
    #[serde(default)]
    model_alias: Option<String>,
    #[serde(default)]
    default_generation_settings: Option<GenerationSettings>,
}

#[derive(Debug, Deserialize)]
struct GenerationSettings {
    #[serde(default)]
    n_ctx: Option<u32>,
}

/// Parse `/props`; `None` when the body is not the object this contract knows.
pub fn props_facts(body: &str) -> Option<(Option<String>, Option<u32>, Option<u32>)> {
    let parsed: PropsBody = serde_json::from_str(body).ok()?;
    let model = parsed
        .model_alias
        .filter(|alias| !alias.trim().is_empty())
        .or(parsed.model_path);
    let per_slot_ctx = parsed
        .default_generation_settings
        .and_then(|settings| settings.n_ctx);
    Some((model, per_slot_ctx, parsed.total_slots))
}

// The probe, the cache and the refusal live in their own modules (size budget);
// they are re-exported here so callers keep one path:
// `botllm::local::readiness::ensure_ready`.
#[cfg(test)]
pub(crate) use super::readiness_probe::parse_probe_timeout;
#[cfg(test)]
pub(crate) use super::readiness_probe::store_facts;
pub use super::readiness_probe::{ensure_ready, invalidate, last, origin, probe, readiness};
pub use super::readiness_probe::{probe_timeout, CACHE_TTL, PROBE_TIMEOUT, PROBE_TIMEOUT_ENV};
pub use super::readiness_refusal::{EngineRefusal, ENGINE_NOT_READY};

#[cfg(test)]
#[path = "readiness_tests.rs"]
mod readiness_tests;
