//! Deterministic sample fixture for the Events app MVP (#4742).
//!
//! A fresh sample tenant would otherwise open the admin console with an empty event
//! timeline and dead-letter list. The runtime seeds one fixture copy per
//! verified sample org/branch scope, using fixed IDs and a reserved `.test` webhook
//! host so the inspect -> replay -> publish walkthrough is reproducible without
//! external services or real data.

use std::collections::HashMap;
use std::sync::Mutex;

use serde_json::json;

use super::delivery::{DeliveryOutcome, DeliveryTransport};
use super::event::DomainEvent;
use super::taxonomy::OfficeEventType;

/// Fixed fixture event id shown in the stream and dead-letter ledger.
pub const SAMPLE_EVENT_ID: &str = "evt-demo-001";
pub const SAMPLE_WORKSPACE_ID: &str = "ws_123";
pub const SAMPLE_DOC_ID: &str = "sheet_456";
pub const SAMPLE_ACTOR_ID: &str = "usr_789";
pub const SAMPLE_SUBSCRIPTION_ID: &str = "sub-evt-demo-001";
pub const SAMPLE_WEBHOOK_URL: &str = "https://events.example.test/hook";
pub const SAMPLE_TAG: &str = "finance";
pub const SAMPLE_TITLE: &str = "Quarterly report";

/// Number of failed deliveries before the demo transport succeeds. With the
/// runtime's two-attempt retry policy the first publish dead-letters and the
/// replay (a later delivery for the same key) succeeds.
pub const SAMPLE_FAILURES_BEFORE_SUCCESS: u32 = 2;

/// The deterministic event used by the admin replay walkthrough.
#[must_use]
pub fn sample_event() -> DomainEvent {
    DomainEvent::new(
        SAMPLE_EVENT_ID,
        OfficeEventType::SheetsExported,
        SAMPLE_WORKSPACE_ID,
        SAMPLE_DOC_ID,
        SAMPLE_ACTOR_ID,
    )
    .with_tag(SAMPLE_TAG)
    .with_metadata("title", json!(SAMPLE_TITLE))
}

/// Deterministic idempotency key the seeded dead letter carries for a tenant.
#[must_use]
pub fn sample_idempotency_key() -> String {
    format!("{SAMPLE_EVENT_ID}:{SAMPLE_SUBSCRIPTION_ID}")
}

/// Deterministic transport for the admin/event surface. Failures are counted
/// per idempotency key (the `X-GB-Delivery` header), so a publish exhausts its
/// retry budget into the DLQ and a subsequent replay of the same key succeeds
/// without any external service or mutable global toggle.
pub struct DemoTransport {
    failures_before_success: u32,
    deliveries: Mutex<HashMap<String, u32>>,
}

impl DemoTransport {
    #[must_use]
    pub fn new(failures_before_success: u32) -> Self {
        Self {
            failures_before_success,
            deliveries: Mutex::new(HashMap::new()),
        }
    }
}

impl DeliveryTransport for DemoTransport {
    fn deliver(&self, _url: &str, headers: &[(String, String)], _body: &[u8]) -> DeliveryOutcome {
        let key = headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(super::signing::DELIVERY_HEADER))
            .map_or_else(|| "unknown".to_string(), |(_, value)| value.clone());
        let mut deliveries = self
            .deliveries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let count = deliveries.entry(key).or_insert(0);
        *count += 1;
        if *count <= self.failures_before_success {
            DeliveryOutcome {
                status_code: 503,
                latency_ms: 1,
                error: Some("demo endpoint returned 5xx".to_string()),
            }
        } else {
            DeliveryOutcome {
                status_code: 200,
                latency_ms: 1,
                error: None,
            }
        }
    }
}

#[cfg(test)]
#[path = "fixture_tests.rs"]
mod fixture_tests;
