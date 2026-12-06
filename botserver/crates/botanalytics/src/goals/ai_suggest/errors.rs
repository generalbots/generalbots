//! Typed refusals of the AI suggestion endpoint (#3252).
//!
//! The endpoint used to answer with one hard-coded template and never failed,
//! which hid a missing provider configuration. It now refuses with a machine
//! code and the fields that explain it, the same way every other Goals surface
//! does (#3249, #3250, #3253):
//!
//! | code | status | meaning |
//! |------|--------|---------|
//! | `ai_invalid_request` | 400 | the body is not a readable `AISuggestRequest` |
//! | `ai_not_configured` | 503 | no provider URL/model, or a key is required and missing |
//! | `ai_rate_limited` | 429 | the caller spent the per-user allowance |
//! | `ai_timeout` | 504 | the provider did not answer inside the shared 60 s budget |
//! | `ai_invalid_output` | 502 | the model returned unusable JSON twice |
//! | `ai_provider_error` | 502 | the provider answered with an error status |
//! | `ai_internal_error` | 500 | a sanitized local failure (no driver text) |
//!
//! Nothing here carries a prompt, a model key or provider prose: the client
//! localizes the code, and the log line holds only the code and its reason.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

/// No provider is configured for this deployment/tenant.
pub(crate) const CODE_NOT_CONFIGURED: &str = "ai_not_configured";
/// The caller exceeded the per-user suggestion allowance.
pub(crate) const CODE_RATE_LIMITED: &str = "ai_rate_limited";
/// The provider did not answer inside the request budget.
pub(crate) const CODE_TIMEOUT: &str = "ai_timeout";
/// The model answered twice and neither answer satisfied the contract.
pub(crate) const CODE_INVALID_OUTPUT: &str = "ai_invalid_output";
/// The provider answered with a non-success status.
pub(crate) const CODE_PROVIDER_ERROR: &str = "ai_provider_error";
/// The request body could not be read.
pub(crate) const CODE_INVALID_REQUEST: &str = "ai_invalid_request";
/// A local failure whose detail never leaves the process.
pub(crate) const CODE_INTERNAL: &str = "ai_internal_error";

/// A refusal the suggestion endpoint publishes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiSuggestError {
    /// `reason` is one of `url_missing`, `model_missing`, `key_missing`.
    NotConfigured { reason: &'static str },
    /// `retry_after_seconds` is the remaining window of the limiter.
    RateLimited { retry_after_seconds: u64 },
    /// The provider call exceeded the request budget.
    Timeout { seconds: u64 },
    /// Two model answers in a row missed the JSON contract. `attempts` is
    /// always 2 on this path; it is carried so the client can say "retried".
    InvalidOutput { reason: &'static str, attempts: u8 },
    /// A non-success provider status. Only the status code travels.
    ProviderError { status: Option<u16> },
    /// The body was not a readable `AISuggestRequest`.
    InvalidRequest { reason: &'static str },
    /// A sanitized local failure (join error, pool unavailable, ...).
    Internal { reason: &'static str },
}

impl AiSuggestError {
    /// Machine code of the refusal.
    pub(crate) fn code(&self) -> &'static str {
        match self {
            Self::NotConfigured { .. } => CODE_NOT_CONFIGURED,
            Self::RateLimited { .. } => CODE_RATE_LIMITED,
            Self::Timeout { .. } => CODE_TIMEOUT,
            Self::InvalidOutput { .. } => CODE_INVALID_OUTPUT,
            Self::ProviderError { .. } => CODE_PROVIDER_ERROR,
            Self::InvalidRequest { .. } => CODE_INVALID_REQUEST,
            Self::Internal { .. } => CODE_INTERNAL,
        }
    }

    /// HTTP status of the refusal.
    pub(crate) fn status(&self) -> StatusCode {
        match self {
            Self::NotConfigured { .. } => StatusCode::SERVICE_UNAVAILABLE,
            Self::Internal { .. } => StatusCode::INTERNAL_SERVER_ERROR,
            Self::RateLimited { .. } => StatusCode::TOO_MANY_REQUESTS,
            Self::Timeout { .. } => StatusCode::GATEWAY_TIMEOUT,
            Self::InvalidOutput { .. } | Self::ProviderError { .. } => StatusCode::BAD_GATEWAY,
            Self::InvalidRequest { .. } => StatusCode::BAD_REQUEST,
        }
    }

    /// Whether the same request may succeed later without a config change.
    pub(crate) fn retryable(&self) -> bool {
        matches!(
            self,
            Self::RateLimited { .. } | Self::Timeout { .. } | Self::ProviderError { .. }
        )
    }

    /// A log-safe summary: code, reason and status only. Prompts, model keys
    /// and provider bodies never reach this string.
    pub(crate) fn log_line(&self) -> String {
        match self {
            Self::NotConfigured { reason } => format!("code={CODE_NOT_CONFIGURED} reason={reason}"),
            Self::RateLimited {
                retry_after_seconds,
            } => format!("code={CODE_RATE_LIMITED} retry_after={retry_after_seconds}s"),
            Self::Timeout { seconds } => format!("code={CODE_TIMEOUT} budget={seconds}s"),
            Self::InvalidOutput { reason, attempts } => {
                format!("code={CODE_INVALID_OUTPUT} reason={reason} attempts={attempts}")
            }
            Self::ProviderError { status } => match status {
                Some(status) => format!("code={CODE_PROVIDER_ERROR} status={status}"),
                None => format!("code={CODE_PROVIDER_ERROR} status=transport"),
            },
            Self::InvalidRequest { reason } => {
                format!("code={CODE_INVALID_REQUEST} reason={reason}")
            }
            Self::Internal { reason } => format!("code={CODE_INTERNAL} reason={reason}"),
        }
    }

    /// The extra fields the client needs to explain the refusal.
    fn details(&self) -> serde_json::Value {
        match self {
            Self::NotConfigured { reason } => serde_json::json!({ "reason": reason }),
            Self::RateLimited {
                retry_after_seconds,
            } => serde_json::json!({ "retry_after_seconds": retry_after_seconds }),
            Self::Timeout { seconds } => serde_json::json!({ "budget_seconds": seconds }),
            Self::InvalidOutput { reason, attempts } => {
                serde_json::json!({ "reason": reason, "attempts": attempts })
            }
            Self::ProviderError { status } => serde_json::json!({ "status": status }),
            Self::InvalidRequest { reason } => serde_json::json!({ "reason": reason }),
            Self::Internal { reason } => serde_json::json!({ "reason": reason }),
        }
    }

    /// The JSON body the client receives. Kept public inside the crate so the
    /// timeout budget is asserted without an HTTP round-trip.
    pub(crate) fn body(&self) -> serde_json::Value {
        let mut body = serde_json::json!({
            "error": self.code(),
            "code": self.code(),
            "retryable": self.retryable(),
        });
        if let (Some(target), Some(source)) = (body.as_object_mut(), self.details().as_object()) {
            for (key, value) in source {
                target.insert(key.clone(), value.clone());
            }
        }
        body
    }
}

impl std::fmt::Display for AiSuggestError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.log_line())
    }
}

impl std::error::Error for AiSuggestError {}

impl IntoResponse for AiSuggestError {
    fn into_response(self) -> Response {
        (self.status(), axum::Json(self.body())).into_response()
    }
}
