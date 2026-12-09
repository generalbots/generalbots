//! Run lifecycle for a translation job (#3096).
//!
//! A job has two independent axes. The *workspace* status (`draft`, `approved`)
//! belongs to the reviewer: it says whether the text was signed off. The *run*
//! state says what the engine is doing, and it is the one a client polls:
//! `queued` when the request landed, `running` while the model answers, then
//! `done`, `failed` or `cancelled` — all three terminal. A failure always
//! carries a typed reason, so a client can tell a missing provider from an
//! exhausted budget without reading a provider's message.
//!
//! This module owns the contract and nothing else: the request mode, which
//! transitions are legal, the refusal a bad request earns, the fingerprint that
//! makes a repeated request idempotent and the glossary report a result carries.
//! The SQL lives in `store_job`, so the contract is testable without a database.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::detect;
use super::engine::EngineError;
use super::glossary::GlossaryTerm;
use super::strategy::Strategy;
use super::types::{run_state, Segment};

/// How much work one run may spend.
///
/// `Fast` is a single pass over the text — the cheapest way to see a draft.
/// `Faithful` rereads the result against the source and refuses to start
/// without a glossary, because terminology is what it exists to protect.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobMode {
    #[default]
    Fast,
    Faithful,
}

impl JobMode {
    /// Resolves a request's mode. A missing mode is `fast`; an unknown name is
    /// refused instead of silently becoming the default, so a client that asks
    /// for something else is told so before a run is charged.
    pub fn parse(value: Option<&str>) -> Result<Self, Refusal> {
        match value.map(str::trim) {
            None | Some("") => Ok(Self::Fast),
            Some(label) => Self::from_label(label).ok_or_else(|| {
                Refusal::bad(reason::UNKNOWN_MODE, "This translation mode does not exist")
            }),
        }
    }

    /// Accepts the names the workspace and its clients use.
    #[must_use]
    pub fn from_label(label: &str) -> Option<Self> {
        match label.trim().to_ascii_lowercase().as_str() {
            "fast" | "quick" | "one-pass" | "single-pass" => Some(Self::Fast),
            "faithful" | "glossary" | "reviewed" | "termbase" => Some(Self::Faithful),
            _ => None,
        }
    }

    /// Wire name, persisted and echoed back.
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Fast => "fast",
            Self::Faithful => "faithful",
        }
    }

    /// The strategy a run of this mode uses when the client names none.
    #[must_use]
    pub fn default_strategy(&self) -> Strategy {
        match self {
            Self::Fast => Strategy::Direct,
            Self::Faithful => Strategy::Reflective,
        }
    }

    /// True when a run of this mode cannot start without terminology.
    #[must_use]
    pub fn requires_terms(&self) -> bool {
        matches!(self, Self::Faithful)
    }
}

/// Typed reasons a run stops without a finished result. The value is persisted
/// in `translation_jobs.failure_code`, so a client can branch on it.
pub mod reason {
    pub const UNSUPPORTED_TARGET: &str = "unsupported_target";
    pub const UNKNOWN_MODE: &str = "unknown_mode";
    pub const UNKNOWN_STRATEGY: &str = "unknown_strategy";
    pub const GLOSSARY_REQUIRED: &str = "glossary_required";
    pub const GLOSSARY_NOT_FOUND: &str = "glossary_not_found";
    pub const EMPTY_SOURCE: &str = "empty_source";
    pub const SOURCE_TOO_LONG: &str = "source_too_long";
    pub const TOO_MANY_SEGMENTS: &str = "too_many_segments";
    pub const PROVIDER_UNAVAILABLE: &str = "provider_unavailable";
    pub const MODEL_FAILED: &str = "model_failed";
    pub const BUDGET_EXHAUSTED: &str = "budget_exhausted";
    pub const CANCELLED: &str = "cancelled";
}

/// The wire code a refusal or a conflict answers with.
#[must_use]
pub fn wire_code(code: &str) -> &'static str {
    match code {
        reason::UNSUPPORTED_TARGET => "translation_unsupported_target",
        reason::UNKNOWN_MODE => "translation_unknown_mode",
        reason::UNKNOWN_STRATEGY => "translation_unknown_strategy",
        reason::GLOSSARY_REQUIRED => "translation_glossary_required",
        reason::GLOSSARY_NOT_FOUND => "translation_glossary_not_found",
        reason::EMPTY_SOURCE => "translation_empty_source",
        reason::SOURCE_TOO_LONG => "translation_source_too_long",
        reason::TOO_MANY_SEGMENTS => "translation_too_many_segments",
        reason::PROVIDER_UNAVAILABLE => "translation_provider_unavailable",
        reason::MODEL_FAILED => "translation_failed",
        reason::BUDGET_EXHAUSTED => "translation_budget_exhausted",
        reason::CANCELLED => "translation_cancelled",
        _ => "translation_failed",
    }
}

/// A request the workspace refuses to start. `reason` is the typed value the
/// client branches on; `allowed` is filled only when the refusal is a list of
/// what would have been accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub reason: &'static str,
    pub code: &'static str,
    pub message: String,
    pub allowed: Vec<String>,
    /// True when the request is well-formed but the value is not supported, so
    /// the answer is 422 rather than 400.
    pub unprocessable: bool,
}

impl Refusal {
    /// A malformed or incomplete request: 400.
    #[must_use]
    pub fn bad(reason: &'static str, message: &str) -> Self {
        Self {
            reason,
            code: wire_code(reason),
            message: message.to_string(),
            allowed: Vec::new(),
            unprocessable: false,
        }
    }

    /// A well-formed request asking for a value the workspace does not support:
    /// 422, with the accepted values listed.
    #[must_use]
    pub fn unsupported(reason: &'static str, message: &str, allowed: Vec<String>) -> Self {
        Self {
            reason,
            code: wire_code(reason),
            message: message.to_string(),
            allowed,
            unprocessable: true,
        }
    }
}

/// The conflict code for the state a run is already in, so a client that
/// retries a finished run is told which terminal state it reached.
#[must_use]
pub fn conflict_code(state: &str) -> &'static str {
    match state {
        run_state::CANCELLED => "translation_cancelled",
        run_state::FAILED => "translation_failed",
        run_state::DONE => "translation_already_finished",
        _ => "translation_busy",
    }
}

/// True when a run may move from `from` to `to`.
///
/// `running -> running` is legal on purpose: a request that died mid-run leaves
/// a row behind, and the next request for the same job must be able to continue
/// it instead of being locked out forever.
#[must_use]
pub fn can_transition(from: &str, to: &str) -> bool {
    match from {
        run_state::QUEUED => matches!(
            to,
            run_state::RUNNING | run_state::FAILED | run_state::CANCELLED
        ),
        run_state::RUNNING => matches!(
            to,
            run_state::RUNNING | run_state::DONE | run_state::FAILED | run_state::CANCELLED
        ),
        _ => false,
    }
}

/// True when the state is final: nothing can start, finish or cancel it again.
#[must_use]
pub fn is_terminal(state: &str) -> bool {
    matches!(
        state,
        run_state::DONE | run_state::FAILED | run_state::CANCELLED
    )
}

/// The typed reason an engine failure is persisted with.
#[must_use]
pub fn reason_from_engine(error: &EngineError) -> &'static str {
    match error {
        EngineError::NoProvider => reason::PROVIDER_UNAVAILABLE,
        EngineError::Model => reason::MODEL_FAILED,
        EngineError::Budget { .. } => reason::BUDGET_EXHAUSTED,
    }
}

/// The workspace's own sentence for a stopped run. The provider's message is
/// written to the log by the engine and never reaches the caller.
#[must_use]
pub fn failure_message(code: &str) -> &'static str {
    match code {
        reason::PROVIDER_UNAVAILABLE => "No translation provider is configured",
        reason::BUDGET_EXHAUSTED => "The translation budget for this run is exhausted",
        reason::CANCELLED => "The translation was cancelled before it finished",
        _ => "The translation service could not complete this run",
    }
}

/// Every glossary term the given segments honoured, once each and in reading
/// order, so the result shows the proof instead of repeating a term per slice.
#[must_use]
pub fn glossary_applied(segments: &[Segment]) -> Vec<String> {
    let mut applied: Vec<String> = Vec::new();
    for segment in segments {
        for term in &segment.glossary_hits {
            if !applied.contains(term) {
                applied.push(term.clone());
            }
        }
    }
    applied
}

/// Fingerprint of a start request.
///
/// Two requests that would produce the same job — same owner, same text, same
/// target, same mode, same strategy and the same terminal set — answer with the same job id
/// instead of translating (and charging) twice. Ordering of glossaries and
/// terminology does not matter: the sets are sorted first, so a client that
/// re-sends its selection in another order is still recognised.
#[must_use]
pub fn fingerprint(
    owner_id: &str,
    text: &str,
    target_language: &str,
    mode: JobMode,
    strategy: Strategy,
    glossary_ids: &[String],
    overrides: &[GlossaryTerm],
) -> String {
    let mut ids: Vec<String> = glossary_ids
        .iter()
        .map(|id| id.trim().to_ascii_lowercase())
        .filter(|id| !id.is_empty())
        .collect();
    ids.sort();
    ids.dedup();
    let mut terms: Vec<String> = overrides
        .iter()
        .map(|term| {
            format!(
                "{}={}|{}",
                term.source.trim(),
                term.target.trim(),
                term.case_sensitive
            )
        })
        .collect();
    terms.sort();
    let body = text.replace("\r\n", "\n");
    let canonical = format!(
        "translation-run/2\n{owner_id}\n{target_language}\n{}\n{}\n{}\n{}\n{}",
        mode.as_str(),
        strategy.as_str(),
        ids.join(","),
        terms.join("\u{1f}"),
        body.trim()
    );
    let mut hasher = Sha256::new();
    hasher.update(canonical.as_bytes());
    hex::encode(hasher.finalize())
}

/// Resolves a requested target locale, or refuses it with the typed code and
/// the list of accepted locales.
pub fn validate_target(value: &str) -> Result<String, Refusal> {
    match detect::resolve_target(value) {
        Some(tag) => Ok(tag),
        None => Err(Refusal::unsupported(
            reason::UNSUPPORTED_TARGET,
            "This target language is not supported",
            detect::targets(),
        )),
    }
}

#[cfg(test)]
#[path = "job_tests.rs"]
mod job_tests;
