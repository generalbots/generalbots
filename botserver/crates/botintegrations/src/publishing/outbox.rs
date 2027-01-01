//! Provider-neutral durable outbox state machine.
//!
//! Every destination gets its own receipt. Enqueueing the same idempotency key
//! for the same source + destination replays the stored entry; retries only
//! touch failed destinations and never resend published ones.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::types::{
    PublishAttempt, PublishError, PublishReceipt, PublishRequest, PublishStatus,
};

/// Stored outbox entry: the immutable request plus the latest receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishOutboxEntry {
    pub request: PublishRequest,
    pub receipt: PublishReceipt,
    #[serde(default)]
    pub attempt_history: Vec<PublishAttempt>,
}

impl PublishOutboxEntry {
    pub fn id(&self) -> Uuid {
        self.receipt.id
    }

    /// Stored snapshots omit binary data. Check the original fingerprint for
    /// those bytes and compare the remaining fields as typed values.
    pub(crate) fn matches_replay(&self, request: &PublishRequest) -> bool {
        if self.receipt.content_fingerprint != request.content_fingerprint() {
            return false;
        }
        let mut snapshot = self.request.clone();
        snapshot.asset_bytes.clone_from(&request.asset_bytes);
        snapshot == *request
    }

    pub fn is_due(&self, now: DateTime<Utc>) -> bool {
        if self.receipt.status != PublishStatus::Queued {
            return false;
        }
        match self.request.schedule_at {
            Some(schedule) => schedule <= now,
            None => true,
        }
    }
}

/// In-memory outbox implementing the same state transitions as the durable
/// event store. Used by contract tests and deterministic provider doubles.
#[derive(Debug, Default, Clone)]
pub struct PublishOutbox {
    entries: BTreeMap<Uuid, PublishOutboxEntry>,
}

impl PublishOutbox {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn entries(&self) -> Vec<PublishOutboxEntry> {
        self.entries.values().cloned().collect()
    }

    pub fn get(&self, id: Uuid) -> Option<&PublishOutboxEntry> {
        self.entries.get(&id)
    }

    pub fn list_for_source(&self, source_id: Uuid) -> Vec<PublishOutboxEntry> {
        self.entries
            .values()
            .filter(|entry| entry.receipt.source_id == source_id)
            .cloned()
            .collect()
    }

    pub fn find_by_idempotency(
        &self,
        source_id: Uuid,
        idempotency_key: &str,
        destination: &str,
    ) -> Option<&PublishOutboxEntry> {
        self.entries.values().find(|entry| {
            entry.receipt.source_id == source_id
                && entry.receipt.idempotency_key.as_str() == idempotency_key
                && entry.receipt.destination.as_str() == destination
        })
    }

    /// Adds one destination to the outbox. A replay with the same idempotency
    /// key and content returns the existing receipt; different content under
    /// the same key is rejected.
    pub fn enqueue(
        &mut self,
        request: PublishRequest,
        now: DateTime<Utc>,
    ) -> Result<PublishOutboxEntry, PublishError> {
        if let Some(existing) = self
            .find_by_idempotency(
                request.source_id,
                &request.idempotency_key,
                request.destination.as_str(),
            )
            .cloned()
        {
            if existing.matches_replay(&request) {
                return Ok(existing);
            }
            return Err(PublishError::IdempotencyConflict);
        }
        let receipt = PublishReceipt::from_request(
            Uuid::new_v4(),
            &request,
            None,
            PublishStatus::Queued,
            now,
        );
        let entry = PublishOutboxEntry {
            request,
            receipt,
            attempt_history: Vec::new(),
        };
        self.entries.insert(entry.receipt.id, entry.clone());
        Ok(entry)
    }

    pub fn set_connection(
        &mut self,
        id: Uuid,
        connection_id: Option<Uuid>,
    ) -> Result<(), PublishError> {
        let entry = self.entries.get_mut(&id).ok_or_else(|| {
            PublishError::InvalidRequest("outbox entry does not exist".to_string())
        })?;
        entry.receipt.connection_id = connection_id;
        Ok(())
    }

    pub fn due(&self, now: DateTime<Utc>) -> Vec<PublishOutboxEntry> {
        let mut due: Vec<PublishOutboxEntry> = self
            .entries
            .values()
            .filter(|entry| entry.is_due(now))
            .cloned()
            .collect();
        due.sort_by_key(|entry| (entry.receipt.created_at, entry.receipt.id));
        due
    }

    /// Use persisted attempts for both immediate and scheduled offline receipts.
    pub(crate) fn run_due_double(
        &mut self,
        id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<bool, PublishError> {
        let entry = self.get(id).ok_or_else(|| {
            PublishError::InvalidRequest("outbox entry does not exist".to_string())
        })?;
        if !entry.is_due(now) {
            return Ok(false);
        }
        let flaky = match entry.receipt.destination.as_str() {
            "deterministic" => false,
            "deterministic-flaky" => true,
            _ => return Ok(false),
        };
        let attempt = self.begin_attempt(id, now)?;
        if flaky && attempt.receipt.attempts == 1 {
            self.fail(id, "simulated provider failure".to_string(), now)?;
        } else {
            self.complete(
                id,
                format!("double:{id}"),
                Some(format!("https://double.invalid/{id}")),
                now,
            )?;
        }
        Ok(true)
    }

    /// Moves a queued entry to in-progress and increments its attempt count.
    pub fn begin_attempt(
        &mut self,
        id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<PublishOutboxEntry, PublishError> {
        let entry = self.entries.get_mut(&id).ok_or_else(|| {
            PublishError::InvalidRequest("outbox entry does not exist".to_string())
        })?;
        if entry.receipt.status != PublishStatus::Queued {
            return Err(PublishError::InvalidRequest(
                "only queued receipts can start an attempt".to_string(),
            ));
        }
        entry.receipt.status = PublishStatus::InProgress;
        entry.receipt.attempts = entry.receipt.attempts.saturating_add(1);
        entry.receipt.updated_at = now;
        Ok(entry.clone())
    }

    pub fn complete(
        &mut self,
        id: Uuid,
        remote_id: String,
        permalink: Option<String>,
        now: DateTime<Utc>,
    ) -> Result<PublishOutboxEntry, PublishError> {
        let entry = self.entries.get_mut(&id).ok_or_else(|| {
            PublishError::InvalidRequest("outbox entry does not exist".to_string())
        })?;
        entry.receipt.status = PublishStatus::Published;
        entry.receipt.remote_id = Some(remote_id.clone());
        entry.receipt.permalink = permalink.clone();
        entry.receipt.error = None;
        entry.receipt.updated_at = now;
        entry.attempt_history.push(PublishAttempt {
            attempt: entry.receipt.attempts,
            status: PublishStatus::Published,
            remote_id: Some(remote_id),
            permalink,
            error: None,
            at: now,
        });
        Ok(entry.clone())
    }

    pub fn fail(
        &mut self,
        id: Uuid,
        error: String,
        now: DateTime<Utc>,
    ) -> Result<PublishOutboxEntry, PublishError> {
        let entry = self.entries.get_mut(&id).ok_or_else(|| {
            PublishError::InvalidRequest("outbox entry does not exist".to_string())
        })?;
        entry.receipt.status = PublishStatus::Failed;
        entry.receipt.remote_id = None;
        entry.receipt.permalink = None;
        entry.receipt.error = Some(error.clone());
        entry.receipt.updated_at = now;
        entry.attempt_history.push(PublishAttempt {
            attempt: entry.receipt.attempts,
            status: PublishStatus::Failed,
            remote_id: None,
            permalink: None,
            error: Some(error),
            at: now,
        });
        Ok(entry.clone())
    }

    pub fn skip(
        &mut self,
        id: Uuid,
        reason: String,
        now: DateTime<Utc>,
    ) -> Result<PublishOutboxEntry, PublishError> {
        let entry = self.entries.get_mut(&id).ok_or_else(|| {
            PublishError::InvalidRequest("outbox entry does not exist".to_string())
        })?;
        entry.receipt.status = PublishStatus::Skipped;
        entry.receipt.error = Some(reason);
        entry.receipt.updated_at = now;
        Ok(entry.clone())
    }

    /// Requeues only failed receipts for a source (optionally one destination).
    pub fn retry_failed(
        &mut self,
        source_id: Uuid,
        destination: Option<&str>,
        now: DateTime<Utc>,
    ) -> Vec<PublishOutboxEntry> {
        let ids: Vec<Uuid> = self
            .entries
            .values()
            .filter(|entry| {
                entry.receipt.source_id == source_id
                    && entry.receipt.status == PublishStatus::Failed
                    && destination
                        .map(|value| entry.receipt.destination.as_str() == value)
                        .unwrap_or(true)
            })
            .map(|entry| entry.receipt.id)
            .collect();
        let mut retried = Vec::with_capacity(ids.len());
        for id in ids {
            if let Ok(entry) = self.retry_entry(id, now) {
                retried.push(entry);
            }
        }
        retried
    }

    /// Requeues one failed receipt; published or queued siblings stay as-is.
    pub fn retry_entry(
        &mut self,
        id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<PublishOutboxEntry, PublishError> {
        let entry = self.entries.get_mut(&id).ok_or_else(|| {
            PublishError::InvalidRequest("outbox entry does not exist".to_string())
        })?;
        if entry.receipt.status != PublishStatus::Failed {
            return Err(PublishError::InvalidRequest(
                "only failed receipts can be retried".to_string(),
            ));
        }
        entry.receipt.status = PublishStatus::Queued;
        entry.receipt.error = None;
        entry.receipt.updated_at = now;
        Ok(entry.clone())
    }

    /// Replaces an entry from a durable store snapshot.
    pub fn hydrate(&mut self, entry: PublishOutboxEntry) {
        self.entries.insert(entry.receipt.id, entry);
    }
}
