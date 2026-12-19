//! Docs business-write outbox projection (#4559). Best effort: the document
//! save is already durable; the event lets other replicas replay `document.saved`.

use crate::state::DbPool;
use botcontracts::events::{EventEnvelope, EVENT_SCHEMA_VERSION};
use botcontracts_storage::EventPublisher;
use botscale_pg::outbox::PgOutboxLog;

/// Contract adapter for Docs business writes: validates the envelope before
/// appending it to the shared transactional outbox.
#[derive(Clone)]
pub struct PgOutboxPublisher {
    pool: DbPool,
}

impl PgOutboxPublisher {
    #[must_use]
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }
}

impl EventPublisher for PgOutboxPublisher {
    fn publish(&self, event: &EventEnvelope) -> Result<(), String> {
        event.validate()?;
        PgOutboxLog::new(self.pool.clone())
            .append(event)
            .map(|_| ())
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

pub fn publish_document_saved(
    pool: &DbPool,
    tenant_id: &str,
    doc_id: &str,
    title: &str,
    size: u64,
    version: Option<&str>,
) {
    let now = now_ms();
    let version_part = version.filter(|value| !value.is_empty()).unwrap_or("latest");
    let event = EventEnvelope {
        event_id: format!("doc-saved-{doc_id}-{version_part}-{now}"),
        event_type: "document.saved".to_string(),
        schema_version: EVENT_SCHEMA_VERSION,
        tenant_id: tenant_id.to_string(),
        stream_id: format!("document:{doc_id}"),
        sequence: 1,
        occurred_at_ms: now,
        causation_id: None,
        correlation_id: None,
        idempotency_key: Some(format!("doc:{doc_id}:v{version_part}:{size}")),
        payload: serde_json::json!({
            "document_id": doc_id,
            "title": title,
            "size": size,
            "version": version,
            "tenant_id": tenant_id,
        }),
    };
    if let Err(error) = PgOutboxPublisher::new(pool.clone()).publish(&event) {
        log::warn!("Docs outbox publish failed for {doc_id}: {error}");
    }
}
