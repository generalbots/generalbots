//! Docs business-write outbox projection (#4559). Best effort: the document
//! save is already durable; the event lets other replicas replay `document.saved`.

use crate::state::DbPool;
use botcontracts::events::{EventEnvelope, EVENT_SCHEMA_VERSION};
use botcontracts_storage::EventPublisher;
use botcontracts::cell::{partition_for_key, DEFAULT_CELL_ID, MAX_EVENT_PARTITIONS};
use botscale_pg::outbox::PgOutboxLog;
use botscale_pg::partitioned_outbox::PgPartitionedOutbox;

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

fn configured_cell() -> Option<(String, u32)> {
    let cell_id = std::env::var("GB_CELL_ID")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty() && value != DEFAULT_CELL_ID)?;
    let partitions = std::env::var("GB_CELL_EVENT_PARTITIONS")
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
        .filter(|value| {
            *value > 0
                && *value <= MAX_EVENT_PARTITIONS
                && (*value & (*value - 1)) == 0
        })
        .unwrap_or(32);
    Some((cell_id, partitions))
}

impl EventPublisher for PgOutboxPublisher {
    fn publish(&self, event: &EventEnvelope) -> Result<(), String> {
        event.validate()?;
        if let Some((cell_id, partitions)) = configured_cell() {
            let key = format!("{}:{}", event.tenant_id, event.stream_id);
            let partition_id = partition_for_key(&cell_id, partitions, &key);
            return PgPartitionedOutbox::new(self.pool.clone())
                .append(&cell_id, partition_id, event)
                .map(|_| ());
        }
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
