//! The typed refusal a saturated local engine returns to its caller (#3279).
//!
//! A refusal is never a panic and never an open-ended wait: it carries the
//! class, the reason, how deep the queue was and how long the client should
//! wait before asking again. It travels out of the provider as an ordinary
//! error string, so every layer that already reports provider failures keeps
//! working, and the pipeline can decode it back into structured fields for the
//! client frame.

use super::policy::WorkClass;

/// Machine-readable code carried by every refusal.
pub const BUSY_CODE: &str = "local_llm_busy";

/// Why a request was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefusalReason {
    /// The bounded queue for this class is full: waiting would grow without
    /// limit.
    QueueFull,
    /// The request waited its whole deadline and no slot was released.
    WaitTimeout,
}

impl RefusalReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::QueueFull => "queue_full",
            Self::WaitTimeout => "wait_timeout",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "queue_full" => Some(Self::QueueFull),
            "wait_timeout" => Some(Self::WaitTimeout),
            _ => None,
        }
    }

    /// HTTP status a request handler must answer with: `429` when the queue is
    /// full (back off), `503` when the engine stayed saturated for the whole
    /// deadline.
    pub fn http_status(self) -> u16 {
        match self {
            Self::QueueFull => 429,
            Self::WaitTimeout => 503,
        }
    }
}

/// A refusal produced by the local admission gate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmissionRefusal {
    pub class: WorkClass,
    pub reason: RefusalReason,
    pub queue_depth: usize,
    pub retry_after_ms: u64,
}

impl AdmissionRefusal {
    pub fn new(
        class: WorkClass,
        reason: RefusalReason,
        queue_depth: usize,
        retry_after_ms: u64,
    ) -> Self {
        Self {
            class,
            reason,
            queue_depth,
            retry_after_ms,
        }
    }

    pub fn http_status(&self) -> u16 {
        self.reason.http_status()
    }

    /// English sentence used where no translated string is available.
    pub fn english_message(&self) -> &'static str {
        match self.reason {
            RefusalReason::QueueFull => {
                "The local model is busy with other requests. Wait a moment and try again."
            }
            RefusalReason::WaitTimeout => {
                "The local model is still busy. Please try again in a moment."
            }
        }
    }

    /// The wire form: `local_llm_busy:{json}`. This is what
    /// [`std::fmt::Display`] emits, so it survives every existing
    /// `error.to_string()` path unchanged.
    pub fn to_wire(&self) -> String {
        let body = serde_json::json!({
            "code": BUSY_CODE,
            "reason": self.reason.as_str(),
            "class": self.class.as_str(),
            "queue_depth": self.queue_depth,
            "retry_after_ms": self.retry_after_ms,
        });
        format!("{BUSY_CODE}:{body}")
    }

    /// Decode a refusal from an error string; `None` for any other error.
    pub fn parse(error: &str) -> Option<Self> {
        let at = error.find(BUSY_CODE)?;
        let rest = &error[at + BUSY_CODE.len()..];
        let start = rest.find('{')?;
        let end = rest.rfind('}')?;
        if end <= start {
            return None;
        }
        let value: serde_json::Value = serde_json::from_str(&rest[start..=end]).ok()?;
        let reason = value
            .get("reason")
            .and_then(serde_json::Value::as_str)
            .and_then(RefusalReason::from_code)?;
        let class = value
            .get("class")
            .and_then(serde_json::Value::as_str)
            .and_then(WorkClass::from_code)
            .unwrap_or(WorkClass::Agent);
        let queue_depth = value
            .get("queue_depth")
            .and_then(serde_json::Value::as_u64)
            .and_then(|depth| usize::try_from(depth).ok())
            .unwrap_or(0);
        let retry_after_ms = value
            .get("retry_after_ms")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        Some(Self {
            class,
            reason,
            queue_depth,
            retry_after_ms,
        })
    }

    /// The structured fields a client frame carries (`error_params`).
    pub fn client_params(&self) -> serde_json::Value {
        serde_json::json!({
            "reason": self.reason.as_str(),
            "class": self.class.as_str(),
            "queue_depth": self.queue_depth,
            "retry_after_ms": self.retry_after_ms,
        })
    }
}

impl std::fmt::Display for AdmissionRefusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.to_wire())
    }
}

impl std::error::Error for AdmissionRefusal {}

#[cfg(test)]
#[path = "refusal_tests.rs"]
mod refusal_tests;
