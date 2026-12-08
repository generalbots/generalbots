//! The typed refusal an unusable local engine returns (#3165).
//!
//! The sibling of `admission::AdmissionRefusal`: a wire string the pipeline
//! decodes into `error_code` + `error_params`, so the person sees a sentence
//! about the model instead of a hang or a generic 500.

use super::readiness::EngineState;

/// Wire code carried by every engine refusal. The pipeline decodes it into
/// `error_code` + `error_params` (`core/bot/pipeline/llm/error_classify.rs`).
pub const ENGINE_NOT_READY: &str = "local_engine_not_ready";

/// The typed refusal: an engine that is not usable, in the shape the pipeline
/// already understands (`local_llm_busy` is the sibling from the admission
/// gate).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineRefusal {
    pub state: EngineState,
    pub retry_after_ms: u64,
    pub reason: Option<String>,
}

impl EngineRefusal {
    /// English sentence used where no translated string is available.
    pub fn english_message(&self) -> &'static str {
        match self.state {
            EngineState::Loading => {
                "The local model is still loading. Please try again in a moment."
            }
            EngineState::Unreachable => {
                "The local model engine is not running. Start it and try again."
            }
            EngineState::ModelMismatch => {
                "The local engine is running a different model than the one configured."
            }
            EngineState::ContextTooSmall => {
                "The local engine's context is too small to answer. Raise the context size."
            }
            EngineState::SlotsShort => {
                "The local engine opened fewer slots than configured. Restart it or lower the slot count."
            }
            EngineState::NotConfigured => "No local model is configured.",
            EngineState::Ready => "",
        }
    }

    /// The wire form: `local_engine_not_ready:{json}`. [`std::fmt::Display`]
    /// emits the same string, so it survives every `error.to_string()` path.
    pub fn to_wire(&self) -> String {
        let body = serde_json::json!({
            "code": ENGINE_NOT_READY,
            "state": self.state.as_str(),
            "retry_after_ms": self.retry_after_ms,
        });
        format!("{ENGINE_NOT_READY}:{body}")
    }

    /// Decode a refusal from an error string; `None` for any other error.
    pub fn parse(error: &str) -> Option<Self> {
        let at = error.find(ENGINE_NOT_READY)?;
        let rest = &error[at + ENGINE_NOT_READY.len()..];
        let start = rest.find('{')?;
        let end = rest.rfind('}')?;
        if end <= start {
            return None;
        }
        let value: serde_json::Value = serde_json::from_str(&rest[start..=end]).ok()?;
        let state = value
            .get("state")
            .and_then(serde_json::Value::as_str)
            .and_then(EngineState::from_code)
            .filter(|state| !state.is_ready())?;
        let retry_after_ms = value
            .get("retry_after_ms")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        Some(Self {
            state,
            retry_after_ms,
            reason: None,
        })
    }

    /// The structured fields a client frame carries (`error_params`).
    pub fn client_params(&self) -> serde_json::Value {
        serde_json::json!({
            "state": self.state.as_str(),
            "retry_after_ms": self.retry_after_ms,
        })
    }
}

impl std::fmt::Display for EngineRefusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.to_wire())
    }
}

impl std::error::Error for EngineRefusal {}
