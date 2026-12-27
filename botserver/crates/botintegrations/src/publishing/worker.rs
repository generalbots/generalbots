//! Outbox worker step for queued receipts.
//!
//! The persistent worker loop is intentionally thin: fetch due entries, ask
//! the destination adapter to publish, record the terminal receipt and let
//! failures stay per destination so a retry never resends published targets.

use std::collections::BTreeMap;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::double::PublishAdapter;
use super::outbox::PublishOutbox;
use super::types::PublishError;

/// Processes every queued entry that is due at `now` exactly once.
///
/// Returns the receipt ids attempted in this pass. Entries without a
/// registered adapter stay queued; provider errors are redacted into the
/// receipt instead of propagating raw provider payloads.
pub async fn process_due_entries(
    outbox: &mut PublishOutbox,
    adapters: &BTreeMap<String, Arc<dyn PublishAdapter>>,
    now: DateTime<Utc>,
) -> Vec<Uuid> {
    let due = outbox.due(now);
    let mut processed = Vec::new();
    for entry in due {
        let Some(adapter) = adapters.get(entry.receipt.destination.as_str()) else {
            continue;
        };
        if outbox.begin_attempt(entry.receipt.id, now).is_err() {
            continue;
        }
        match adapter.publish(&entry.request).await {
            Ok(outcome) => {
                if outbox
                    .complete(
                        entry.receipt.id,
                        outcome.remote_id,
                        outcome.permalink,
                        now,
                    )
                    .is_ok()
                {
                    processed.push(entry.receipt.id);
                }
            }
            Err(error) => {
                let message = match error {
                    PublishError::ProviderFailure(message) => message,
                    other => other.to_string(),
                };
                if outbox.fail(entry.receipt.id, message, now).is_ok() {
                    processed.push(entry.receipt.id);
                }
            }
        }
    }
    processed
}
