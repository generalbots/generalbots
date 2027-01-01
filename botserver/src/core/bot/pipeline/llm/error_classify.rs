//! Classifies LLM provider errors into stable codes for the client (#2562).
//!
//! The codes are intentionally coarse: they tell the *person* what went wrong
//! without leaking internal details (endpoints, keys, raw upstream bodies).

use serde::{Deserialize, Serialize};

/// Stable error codes the client can switch on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LlmErrorCode {
    /// The model endpoint could not be reached (DNS, connection refused, TLS).
    ModelUnreachable,
    /// The model endpoint rejected the credentials (HTTP 401 / 403).
    ModelAuth,
    /// The model endpoint returned a rate-limit response (HTTP 429).
    ModelRateLimited,
    /// The model endpoint returned a server error (HTTP 5xx or malformed body).
    ModelError,
    /// The turn timed out before the model answered.
    Timeout,
    /// The conversation is longer than the model can read in one request.
    ContextExceeded,
    /// The local engine's bounded admission queue refused this attempt (queue
    /// full or wait deadline reached). Never retried automatically: a retry
    /// would only multiply queued work.
    LocalBusy,
    /// The local engine has no usable model right now: it is still loading, a
    /// different model is loaded, its context is too small, or it opened fewer
    /// slots than configured (#3165). Refused instead of queueing behind an
    /// engine that cannot answer.
    LocalNotReady,
}

impl LlmErrorCode {
    /// A short, safe, human-readable message for this code (English).
    /// The client translates it; this is the fallback.
    pub fn safe_message(&self) -> &'static str {
        match self {
            Self::ModelUnreachable => "Could not reach the language model.",
            Self::ModelAuth => "The language model rejected the credentials.",
            Self::ModelRateLimited => "The language model is rate-limiting requests.",
            Self::ModelError => "The language model returned an error.",
            Self::Timeout => "The request timed out.",
            Self::ContextExceeded => "The conversation is longer than the model can read at once.",
            Self::LocalBusy => {
                "The local model is busy with other requests. Wait a moment and try again."
            }
            Self::LocalNotReady => "The local model is not ready. Wait a moment and try again.",
        }
    }

    pub fn is_retryable(&self) -> bool {
        matches!(
            self,
            Self::ModelUnreachable | Self::ModelRateLimited | Self::ModelError | Self::Timeout
        )
    }

    /// Whether the *client* may offer a retry. An admission refusal is not
    /// retried by the pipeline (that would multiply queued work) but the person
    /// can ask again once the queue drains; a loading engine is retried by the
    /// person at the hint the refusal carries.
    pub fn client_may_retry(&self) -> bool {
        self.is_retryable() || matches!(self, Self::LocalBusy | Self::LocalNotReady)
    }

    /// Catalogue key for the localized, user-facing sentence for this code.
    ///
    /// Both the pipeline sink and the legacy streaming frame path use this
    /// mapping so a provider 401 renders the same localized model-auth copy.
    pub fn i18n_key(self) -> &'static str {
        match self {
            Self::ModelUnreachable => "error-model-unreachable",
            Self::ModelAuth => "error-model-auth",
            Self::ModelRateLimited => "error-model-rate-limited",
            Self::ModelError => "error-model-error",
            Self::Timeout => "error-model-timeout",
            Self::ContextExceeded => "error-model-context",
            Self::LocalBusy => "error-model-busy",
            Self::LocalNotReady => "error-model-not-ready",
        }
    }
}

/// Classifies an error string from the LLM provider into a stable code.
///
/// The heuristics match against the `Display` output of `reqwest`, `hyper`,
/// `std::io` and the provider wrappers in `botlib/botllm`. They are
/// intentionally broad: a misclassified error is harmless (the person sees
/// "model error" instead of "model unreachable"), but a *missing* error is
/// invisible.
pub fn classify(error: &str) -> LlmErrorCode {
    let lower = error.to_lowercase();

    // The local engine's readiness contract (#3165): it is up but cannot serve
    // a generation (loading, wrong model, context too small, too few slots).
    if lower.contains(botllm::local::readiness::ENGINE_NOT_READY) {
        return LlmErrorCode::LocalNotReady;
    }

    // A local admission refusal (#3279): the engine is bounded on purpose, so
    // this is "the engine is busy", not a rate limit from a remote provider.
    if lower.contains(botllm::admission::BUSY_CODE) {
        return LlmErrorCode::LocalBusy;
    }

    // A spent subscription plan (`agent_limit`): a path that cannot show its
    // card still reports it as a rate limit, never as a model error.
    if lower.contains("agent_limit_reached:") {
        return LlmErrorCode::ModelRateLimited;
    }

    // The request itself is too long: sending it again cannot succeed.
    if lower.contains("exceeds the available context size")
        || lower.contains("context_length_exceeded")
        || lower.contains("maximum context length")
    {
        return LlmErrorCode::ContextExceeded;
    }

    // HTTP status codes take precedence over generic transport wording:
    // providers may wrap a 401/429 as "failed after retries: HTTP 401 ...",
    // and that must stay a classified auth/rate-limit error (localized in the
    // user's language) instead of becoming an unreachable-model message.
    if lower.contains("401")
        || lower.contains("403")
        || lower.contains("unauthorized")
        || lower.contains("forbidden")
        || lower.contains("invalid api key")
        || lower.contains("invalid_api_key")
        || lower.contains("authentication")
    {
        return LlmErrorCode::ModelAuth;
    }

    if lower.contains("429")
        || lower.contains("rate limit")
        || lower.contains("rate_limit")
        || lower.contains("too many requests")
        || lower.contains("quota")
    {
        return LlmErrorCode::ModelRateLimited;
    }

    // Connection-level failures
    if lower.contains("connection refused")
        || lower.contains("connect error")
        || lower.contains("dns error")
        || lower.contains("name or service not known")
        || lower.contains("no such host")
        || lower.contains("couldn't resolve")
        || lower.contains("network is unreachable")
        || lower.contains("connection reset")
        || lower.contains("broken pipe")
        || lower.contains("tls")
        || lower.contains("ssl")
        || lower.contains("certificate")
        // reqwest on Windows reports a refused connection only as "error
        // sending request for url (...)", and the provider gives up with
        // "failed after retries" (it retries connection failures only): a
        // stopped local engine must read as unreachable, not as a model error.
        || lower.contains("error sending request")
        || lower.contains("failed after retries")
    {
        return LlmErrorCode::ModelUnreachable;
    }

    if lower.contains("timeout") || lower.contains("timed out") || lower.contains("deadline") {
        return LlmErrorCode::Timeout;
    }

    // 5xx or anything else from the model
    LlmErrorCode::ModelError
}

/// The sentinel prefix sent through the stream channel when the provider fails.
/// The attempt loop detects this prefix and extracts the error message.
pub const ERROR_SENTINEL: &str = "__llm_error__:";

/// The `error_params` a client frame carries for a local admission refusal
/// (#3279): reason, class, queue depth and retry hint. `None` for every other
/// error.
pub fn structured_params(error: &str) -> Option<serde_json::Value> {
    if let Some(refusal) = botllm::local::readiness::EngineRefusal::parse(error) {
        return Some(refusal.client_params());
    }
    botllm::admission::AdmissionRefusal::parse(error).map(|refusal| refusal.client_params())
}

/// Wraps an error message in the sentinel format for the stream channel.
pub fn sentinel_message(error: &str) -> String {
    format!("{ERROR_SENTINEL}{error}")
}

/// Checks whether a chunk is an error sentinel and extracts the error message.
pub fn parse_sentinel(chunk: &str) -> Option<&str> {
    chunk.strip_prefix(ERROR_SENTINEL)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_connection_refused() {
        assert_eq!(
            classify("error sending request: connection refused"),
            LlmErrorCode::ModelUnreachable
        );
    }

    #[test]
    fn classify_a_stopped_local_engine() {
        assert_eq!(
            classify("HTTP error: error sending request for url (http://localhost:8081/v1/chat/completions)"),
            LlmErrorCode::ModelUnreachable
        );
        assert_eq!(
            classify("LLM stream request failed after retries"),
            LlmErrorCode::ModelUnreachable
        );
    }

    #[test]
    fn classify_a_request_longer_than_the_context() {
        let local = "LLM request failed with status: 400 Bad Request: {\"error\":{\"code\":400,\"message\":\"request (8640 tokens) exceeds the available context size (8192 tokens), try increasing it\"}}";
        assert_eq!(classify(local), LlmErrorCode::ContextExceeded);
        assert!(!LlmErrorCode::ContextExceeded.is_retryable());
        assert_eq!(
            classify("This model's maximum context length is 32768 tokens"),
            LlmErrorCode::ContextExceeded
        );
    }

    #[test]
    fn classify_dns() {
        assert_eq!(
            classify("error sending request: dns error: Name or service not known"),
            LlmErrorCode::ModelUnreachable
        );
    }

    #[test]
    fn classify_401() {
        assert_eq!(classify("HTTP 401 Unauthorized"), LlmErrorCode::ModelAuth);
    }

    #[test]
    fn classify_wrapped_401_and_429_keep_their_classification() {
        assert_eq!(
            classify("LLM stream request failed after retries: HTTP 401 Unauthorized"),
            LlmErrorCode::ModelAuth
        );
        assert_eq!(
            classify("error sending request: provider answered 401 (invalid api key)"),
            LlmErrorCode::ModelAuth
        );
        assert_eq!(
            classify("LLM stream request failed after retries: HTTP 429 Too Many Requests"),
            LlmErrorCode::ModelRateLimited
        );
        assert_eq!(LlmErrorCode::ModelAuth.i18n_key(), "error-model-auth");
    }

    #[test]
    fn classify_invalid_key() {
        assert_eq!(
            classify("Invalid API key provided"),
            LlmErrorCode::ModelAuth
        );
    }

    #[test]
    fn classify_429() {
        assert_eq!(
            classify("HTTP 429 Too Many Requests"),
            LlmErrorCode::ModelRateLimited
        );
    }

    #[test]
    fn classify_rate_limit() {
        assert_eq!(
            classify("Rate limit exceeded. Please retry after 30 seconds."),
            LlmErrorCode::ModelRateLimited
        );
    }

    #[test]
    fn classify_timeout() {
        assert_eq!(classify("operation timed out"), LlmErrorCode::Timeout);
    }

    #[test]
    fn classify_500() {
        assert_eq!(classify("Internal server error"), LlmErrorCode::ModelError);
    }

    #[test]
    fn classify_generic() {
        assert_eq!(classify("something went wrong"), LlmErrorCode::ModelError);
    }

    #[test]
    fn classify_a_local_admission_refusal() {
        let error = "LLM error: local_llm_busy:{\"code\":\"local_llm_busy\",\"reason\":\"queue_full\",\"class\":\"interactive\",\"queue_depth\":4,\"retry_after_ms\":5000}";
        assert_eq!(classify(error), LlmErrorCode::LocalBusy);
        assert!(
            !LlmErrorCode::LocalBusy.is_retryable(),
            "the pipeline must not retry into a longer queue"
        );
        assert!(
            LlmErrorCode::LocalBusy.client_may_retry(),
            "the person may ask again once the queue drains"
        );

        let params = structured_params(error);
        assert!(params.is_some(), "a busy refusal carries structured params");
        if let Some(params) = params {
            assert_eq!(params["reason"], "queue_full");
            assert_eq!(params["queue_depth"], 4);
        }
        assert_eq!(structured_params("connection refused"), None);
    }

    #[test]
    fn classify_a_local_engine_that_is_not_ready() {
        let error = "LLM error: local_engine_not_ready:{\"code\":\"local_engine_not_ready\",\"state\":\"loading\",\"retry_after_ms\":5000}";
        assert_eq!(classify(error), LlmErrorCode::LocalNotReady);
        assert!(
            !LlmErrorCode::LocalNotReady.is_retryable(),
            "the pipeline must not retry behind a loading engine"
        );
        assert!(
            LlmErrorCode::LocalNotReady.client_may_retry(),
            "the person may ask again once the model is loaded"
        );
        let params = structured_params(error).expect("a readiness refusal carries params");
        assert_eq!(params["state"], "loading");
        assert_eq!(params["retry_after_ms"], 5_000);
    }

    #[test]
    fn sentinel_roundtrip() {
        let msg = sentinel_message("connection refused");
        assert_eq!(parse_sentinel(&msg), Some("connection refused"));
    }

    #[test]
    fn non_sentinel_returns_none() {
        assert_eq!(parse_sentinel("normal chunk text"), None);
    }
}
