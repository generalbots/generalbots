//! Recoverable event envelope and stream cursor contract (#4559).
//!
//! Redis notifications are only a wake-up hint; this envelope is the durable
//! record that lets a subscriber catch up after a missed notification.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Stable schema version emitted by this build. Readers tolerate unknown
/// fields and unknown optional event types with a newer schema version.
pub const EVENT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamKey {
    pub tenant_id: String,
    pub stream_id: String,
}

impl StreamKey {
    #[must_use]
    pub fn new(tenant_id: impl Into<String>, stream_id: impl Into<String>) -> Self {
        Self {
            tenant_id: tenant_id.into(),
            stream_id: stream_id.into(),
        }
    }

    #[must_use]
    pub fn valid(&self) -> bool {
        !self.tenant_id.trim().is_empty() && !self.stream_id.trim().is_empty()
    }
}

/// Durable event delivered to consumers. `event_id` deduplicates relay
/// retries; `sequence` orders one stream; `idempotency_key` deduplicates the
/// business intent before it is assigned a sequence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventEnvelope {
    pub event_id: String,
    #[serde(rename = "type")]
    pub event_type: String,
    pub schema_version: u32,
    pub tenant_id: String,
    pub stream_id: String,
    pub sequence: u64,
    pub occurred_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub causation_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correlation_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
    #[serde(default)]
    pub payload: Value,
}

impl EventEnvelope {
    #[must_use]
    pub fn stream(&self) -> StreamKey {
        StreamKey::new(self.tenant_id.clone(), self.stream_id.clone())
    }

    /// Tolerate unknown fields/types from newer schema versions. Only events
    /// this build knows how to apply return `true`.
    #[must_use]
    pub fn is_known_type(&self) -> bool {
        matches!(
            self.event_type.as_str(),
            "chat.delta"
                | "chat.done"
                | "chat.error"
                | "approval.requested"
                | "approval.decided"
                | "task.progress"
                | "document.saved"
                | "vibe.run.state"
                | "terminal.chunk"
                | "job.completed"
                | "job.outcome_unknown"
        )
    }

    #[must_use]
    pub fn validate(&self) -> Result<(), String> {
        if self.event_id.trim().is_empty() {
            return Err("event_id is required".to_string());
        }
        if self.event_type.trim().is_empty() {
            return Err("event type is required".to_string());
        }
        if self.schema_version == 0 {
            return Err("schema_version must be at least 1".to_string());
        }
        if !self.stream().valid() {
            return Err("tenant_id and stream_id are required".to_string());
        }
        if self.sequence == 0 {
            return Err("sequence starts at 1".to_string());
        }
        Ok(())
    }
}

/// Request for replay after a client acknowledged sequence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayRequest {
    pub stream: StreamKey,
    pub after_sequence: u64,
    pub limit: usize,
}

impl ReplayRequest {
    #[must_use]
    pub fn bounded(&self, max_page: usize) -> Self {
        Self {
            stream: self.stream.clone(),
            after_sequence: self.after_sequence,
            limit: self.limit.clamp(1, max_page.max(1)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayPage {
    pub stream: StreamKey,
    pub after_sequence: u64,
    pub events: Vec<EventEnvelope>,
    pub next_sequence: u64,
    pub has_more: bool,
    #[serde(default)]
    pub snapshot_required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReplayError {
    /// Returned before any stream metadata is disclosed.
    Forbidden,
    CursorExpired { oldest_available: u64 },
    InvalidLimit,
}

impl std::fmt::Display for ReplayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Forbidden => write!(f, "replay forbidden"),
            Self::CursorExpired { oldest_available } => {
                write!(f, "cursor expired; snapshot required from {oldest_available}")
            }
            Self::InvalidLimit => write!(f, "invalid replay limit"),
        }
    }
}

/// Tracks high-water mark between replay and live consumption so a frame that
/// arrives during the switch is delivered exactly once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReplayBridge {
    pub live_watermark: u64,
    pub last_delivered: u64,
    pub buffered: Vec<EventEnvelope>,
}

impl ReplayBridge {
    #[must_use]
    pub fn new(live_watermark: u64) -> Self {
        Self {
            live_watermark,
            last_delivered: 0,
            buffered: Vec::new(),
        }
    }

    /// Buffer live frames while replay runs. Duplicates are ignored.
    pub fn push_live(&mut self, event: EventEnvelope) -> bool {
        if event.sequence <= self.live_watermark {
            return false;
        }
        if self
            .buffered
            .iter()
            .any(|existing| existing.sequence == event.sequence)
        {
            return false;
        }
        self.buffered.push(event);
        self.buffered.sort_by_key(|item| item.sequence);
        true
    }

    /// Reconcile replay results with buffered live frames. Returns only
    /// events above `after_sequence` in sequence order.
    pub fn drain_after(&mut self, after_sequence: u64) -> Vec<EventEnvelope> {
        let floor = self.last_delivered.max(after_sequence);
        let mut out = Vec::new();
        self.buffered.retain(|event| {
            if event.sequence > floor {
                out.push(event.clone());
                false
            } else {
                false
            }
        });
        out.sort_by_key(|event| event.sequence);
        out.dedup_by_key(|event| event.sequence);
        if let Some(last) = out.last() {
            self.last_delivered = last.sequence;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample(sequence: u64) -> EventEnvelope {
        EventEnvelope {
            event_id: format!("ev-{sequence}"),
            event_type: "chat.delta".to_string(),
            schema_version: EVENT_SCHEMA_VERSION,
            tenant_id: "tenant-a".to_string(),
            stream_id: "session-1".to_string(),
            sequence,
            occurred_at_ms: 1_700_000_000_000 + sequence as i64,
            causation_id: None,
            correlation_id: Some("turn-1".to_string()),
            idempotency_key: None,
            payload: json!({"text": "hello"}),
        }
    }

    #[test]
    fn validation_requires_identity_scope_and_sequence() {
        assert!(sample(1).validate().is_ok());
        let mut broken = sample(1);
        broken.event_id.clear();
        assert!(broken.validate().is_err());
        let mut broken = sample(1);
        broken.sequence = 0;
        assert!(broken.validate().is_err());
    }

    #[test]
    fn unknown_event_type_is_preserved_but_not_known() {
        let mut event = sample(7);
        event.event_type = "future.event".to_string();
        event.schema_version = 99;
        assert!(event.validate().is_ok());
        assert!(!event.is_known_type());
        let encoded = serde_json::to_string(&event).unwrap_or_default();
        let decoded: EventEnvelope = serde_json::from_str(&encoded).unwrap_or_else(|_| sample(7));
        assert_eq!(decoded.event_type, "future.event");
    }

    #[test]
    fn replay_limit_is_bounded() {
        let request = ReplayRequest {
            stream: StreamKey::new("tenant-a", "stream"),
            after_sequence: 4,
            limit: 10_000,
        };
        assert_eq!(request.bounded(200).limit, 200);
        assert_eq!(request.bounded(0).limit, 1);
    }

    #[test]
    fn replay_bridge_deduplicates_gap_and_live_frames() {
        let mut bridge = ReplayBridge::new(0);
        assert!(bridge.push_live(sample(2)));
        assert!(!bridge.push_live(sample(2)));
        let drained = bridge.drain_after(1);
        assert_eq!(
            drained.iter().map(|event| event.sequence).collect::<Vec<_>>(),
            vec![2]
        );
    }
}
