//! Deterministic provider double and adapter trait for offline contract tests.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::capability::CapabilityMatrix;
use super::types::{
    MediaKind, PublishError, PublishReceipt, PublishRequest, PublishStatus,
};
use super::validation::validate_request;

/// Result returned by a real or double destination adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterOutcome {
    pub remote_id: String,
    pub permalink: Option<String>,
    /// Set when the provider accepted an async upload/job that needs polling.
    pub async_job_id: Option<String>,
}

/// Narrow contract every destination adapter builds on. Adapters own provider
/// validation/HTTP only; capability checks, idempotency and receipts live in
/// the shared publishing module.
pub trait PublishAdapter: Send + Sync {
    fn provider(&self) -> &str;

    fn publish<'a>(
        &'a self,
        request: &'a PublishRequest,
    ) -> Pin<Box<dyn Future<Output = Result<AdapterOutcome, PublishError>> + Send + 'a>>;
}

/// Deterministic provider double for contract tests and offline browser UAT.
/// It never performs network I/O and never calls public provider APIs.
#[derive(Debug, Default)]
pub struct DeterministicPublishDouble {
    matrix: CapabilityMatrix,
    receipts: BTreeMap<String, PublishReceipt>,
    calls: usize,
    fail_destinations: Vec<String>,
    fail_once_destinations: Vec<String>,
}

impl DeterministicPublishDouble {
    pub fn new(matrix: CapabilityMatrix) -> Self {
        Self {
            matrix,
            receipts: BTreeMap::new(),
            calls: 0,
            fail_destinations: Vec::new(),
            fail_once_destinations: Vec::new(),
        }
    }

    pub fn fail_destination(&mut self, destination: &str) {
        if !self.fail_destinations.iter().any(|item| item == destination) {
            self.fail_destinations.push(destination.to_string());
        }
    }

    pub fn fail_once_destination(&mut self, destination: &str) {
        if !self
            .fail_once_destinations
            .iter()
            .any(|item| item == destination)
        {
            self.fail_once_destinations.push(destination.to_string());
        }
    }

    pub fn clear_failures(&mut self) {
        self.fail_destinations.clear();
        self.fail_once_destinations.clear();
    }

    pub fn calls(&self) -> usize {
        self.calls
    }

    pub fn receipt(&self, idempotency_key: &str) -> Option<&PublishReceipt> {
        self.receipts.get(idempotency_key)
    }

    pub fn receipts(&self) -> Vec<PublishReceipt> {
        self.receipts.values().cloned().collect()
    }

    /// Publishes one destination. Replaying the same idempotency key returns
    /// the stored receipt without another provider call. A failed target can
    /// be retried while only that destination is sent.
    pub fn publish(&mut self, request: PublishRequest) -> Result<PublishReceipt, PublishError> {
        if let Some(existing) = self.receipts.get(&request.idempotency_key) {
            match existing.status {
                PublishStatus::Published => return Ok(existing.clone()),
                PublishStatus::Failed => {
                    // Retry only the failed destination; never touch siblings.
                }
                PublishStatus::Queued | PublishStatus::InProgress | PublishStatus::Skipped => {
                    return Ok(existing.clone());
                }
            }
            if existing.content_fingerprint != request.content_fingerprint() {
                return Err(PublishError::IdempotencyConflict);
            }
        }
        validate_request(&self.matrix, &request)?;
        let now = Utc::now();
        let previous = self.receipts.get(&request.idempotency_key).cloned();
        let id = previous
            .as_ref()
            .map(|existing| existing.id)
            .unwrap_or_else(Uuid::new_v4);
        let attempts = previous
            .as_ref()
            .map(|existing| existing.attempts.saturating_add(1))
            .unwrap_or(1);
        self.calls += 1;
        let should_fail = self
            .fail_destinations
            .iter()
            .any(|item| item.as_str() == request.destination.as_str())
            || (attempts == 1
                && self
                    .fail_once_destinations
                    .iter()
                    .any(|item| item.as_str() == request.destination.as_str()));
        let mut receipt = PublishReceipt::from_request(
            id,
            &request,
            previous.as_ref().and_then(|existing| existing.connection_id),
            if should_fail {
                PublishStatus::Failed
            } else {
                PublishStatus::Published
            },
            previous
                .as_ref()
                .map(|existing| existing.created_at)
                .unwrap_or(now),
        );
        receipt.attempts = attempts;
        receipt.updated_at = now;
        if should_fail {
            receipt.error = Some("simulated provider failure".to_string());
        } else {
            receipt.remote_id = Some(format!("double:{}", request.idempotency_key));
            receipt.permalink = Some(format!("https://double.invalid/{}", request.idempotency_key));
        }
        self.receipts
            .insert(request.idempotency_key.clone(), receipt.clone());
        Ok(receipt)
    }
}

/// Shared-state wrapper so a double can satisfy the async adapter contract.
pub struct DeterministicPublishAdapter {
    provider: String,
    inner: Mutex<DeterministicPublishDouble>,
}

impl DeterministicPublishAdapter {
    pub fn new(matrix: CapabilityMatrix, provider: &str) -> Self {
        Self {
            provider: provider.to_string(),
            inner: Mutex::new(DeterministicPublishDouble::new(matrix)),
        }
    }

    /// Marks a destination to fail on its first attempt only.
    pub fn fail_once(&self, destination: &str) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.fail_once_destination(destination);
        }
    }

    /// Marks a destination to keep failing until cleared.
    pub fn fail_always(&self, destination: &str) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.fail_destination(destination);
        }
    }
}

impl PublishAdapter for DeterministicPublishAdapter {
    fn provider(&self) -> &str {
        &self.provider
    }

    fn publish<'a>(
        &'a self,
        request: &'a PublishRequest,
    ) -> Pin<Box<dyn Future<Output = Result<AdapterOutcome, PublishError>> + Send + 'a>> {
        Box::pin(async move {
            let mut inner = self.inner.lock().map_err(|_| {
                PublishError::ProviderFailure("deterministic double lock poisoned".to_string())
            })?;
            let receipt = inner.publish(request.clone())?;
            match receipt.status {
                PublishStatus::Published => {
                    let fallback_id = receipt.id.to_string();
                    Ok(AdapterOutcome {
                        remote_id: receipt.remote_id.unwrap_or(fallback_id),
                        permalink: receipt.permalink,
                        async_job_id: None,
                    })
                }
                PublishStatus::Failed => Err(PublishError::ProviderFailure(
                    receipt
                        .error
                        .unwrap_or_else(|| "simulated provider failure".to_string()),
                )),
                PublishStatus::Queued | PublishStatus::InProgress | PublishStatus::Skipped => {
                    Err(PublishError::ProviderFailure(
                        "deterministic double returned a non-terminal state".to_string(),
                    ))
                }
            }
        })
    }
}

/// Convenience for adapters that need to build a deterministic request fixture.
pub fn sample_request(
    source_id: Uuid,
    destination: &str,
    media_kind: MediaKind,
    idempotency_key: &str,
) -> Result<PublishRequest, PublishError> {
    Ok(PublishRequest {
        source_id,
        source_kind: "campaign".to_string(),
        destination: super::types::ProviderId::parse(destination)?,
        media_kind,
        asset_url: Some("https://assets.invalid/fixture.png".to_string()),
        asset_bytes: None,
        caption: Some("fixture caption".to_string()),
        link: None,
        schedule_at: None,
        target_account: Some("acct-1".to_string()),
        target_page: None,
        target_channel: None,
        metadata: BTreeMap::new(),
        idempotency_key: idempotency_key.to_string(),
    })
}

/// Returns the latest updated timestamp for a batch of receipts.
pub fn latest_receipt_time(receipts: &[PublishReceipt]) -> Option<DateTime<Utc>> {
    receipts.iter().map(|receipt| receipt.updated_at).max()
}
