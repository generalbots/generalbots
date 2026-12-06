//! Why a chat-runtime start failed (#2561), including a configuration the
//! startup guard refused (#3284).
//!
//! A start failure has three very different causes and the settings page, the
//! recovery loop and the readiness probe must tell them apart: the engine is
//! older than the model, the model does not fit the memory that is free, the
//! configuration was rejected before anything was spawned, or the process
//! simply died.  The code travels as the prefix of the failure message.

use std::sync::Mutex;

/// The engine does not know this model family (it is older than the model).
pub const CODE_ENGINE_TOO_OLD: &str = "engine_too_old";
/// The model does not fit the memory that is free.
pub const CODE_NOT_ENOUGH_MEMORY: &str = "not_enough_memory";
/// Any other start failure.
pub const CODE_START_FAILED: &str = "runtime_start_failed";
/// The engine files changed since the install (checked before each start).
pub use super::engine_integrity::CODE_ENGINE_INTEGRITY;

/// The refusal code at the start of a message, when it is a configuration
/// refusal from the startup guard rather than a failed start.
pub fn config_code(reason: &str) -> Option<&'static str> {
    super::engine_guard::CONFIG_CODES
        .iter()
        .find(|code| reason.starts_with(**code))
        .copied()
}

/// Whether the engine was refused before it was spawned, because its
/// configuration — not the machine — was the problem.
pub fn is_config_refusal(reason: &str) -> bool {
    config_code(reason).is_some()
}

fn integrity_code(reason: &str) -> Option<&'static str> {
    reason
        .starts_with(CODE_ENGINE_INTEGRITY)
        .then_some(CODE_ENGINE_INTEGRITY)
}

/// Why the engine stopped, from what it wrote to its log during the start.
pub fn classify_failure(log_text: &str) -> &'static str {
    let lower = log_text.to_ascii_lowercase();
    if lower.contains("unknown model architecture") || lower.contains("unknown pre-tokenizer") {
        CODE_ENGINE_TOO_OLD
    } else if lower.contains("out of memory")
        || lower.contains("failed to allocate")
        || lower.contains("unable to allocate")
    {
        CODE_NOT_ENOUGH_MEMORY
    } else {
        CODE_START_FAILED
    }
}

/// Classify a start failure from the engine log, record it and return the
/// formatted message. Used by both `ensure_inner` and the restart endpoint.
pub fn handle_start_failure(model_file: &str, log_mark: u64, reason: &str) -> String {
    let code = config_code(reason)
        .or_else(|| integrity_code(reason))
        .unwrap_or_else(|| classify_failure(&super::runtime_ctl::llm_log_since(log_mark)));
    record_failure(Some((model_file.to_string(), code)));
    format!("{code}: {reason}")
}

/// The code at the start of an `EnsureOutcome::Failed` message.
pub fn failure_code(reason: &str) -> &'static str {
    config_code(reason)
        .or_else(|| {
            [
                CODE_ENGINE_TOO_OLD,
                CODE_NOT_ENOUGH_MEMORY,
                CODE_ENGINE_INTEGRITY,
            ]
            .into_iter()
            .find(|code| reason.starts_with(code))
        })
        .unwrap_or(CODE_START_FAILED)
}

static LAST_FAILURE: Mutex<Option<(String, &'static str)>> = Mutex::new(None);

/// Remember (or forget) the last start failure.
pub fn record_failure(failure: Option<(String, &'static str)>) {
    if let Ok(mut slot) = LAST_FAILURE.lock() {
        *slot = failure;
    }
}

/// Forget the last start failure (the engine was replaced since).
pub fn clear_last_failure() {
    record_failure(None);
}

/// The model that last failed to start and why; `None` after a good start.
pub fn last_failure() -> Option<(String, &'static str)> {
    LAST_FAILURE.lock().ok().and_then(|slot| slot.clone())
}
