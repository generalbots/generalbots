//! #4577 — shared publishing contract for provider-neutral destinations.
//!
//! One typed contract describes a destination's capabilities, validates a
//! publish request before enqueueing, and records a durable receipt per
//! destination. Provider adapters stay responsible only for provider-specific
//! validation/HTTP; they never invent another posting stack or receipt shape.

use std::collections::BTreeMap;
use std::fmt;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Media kind carried by a publish request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Text,
    Image,
    Video,
    Link,
}

/// Provider capability row used by the UI matrix and request validation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderCapability {
    pub provider_id: String,
    pub supports_text: bool,
    pub supports_image: bool,
    pub supports_video: bool,
    pub supports_link: bool,
    pub max_bytes: u64,
    pub max_caption_chars: usize,
    pub async_publish: bool,
    pub auth_kind: String,
}

impl ProviderCapability {
    pub fn supports(&self, kind: MediaKind) -> bool {
        match kind {
            MediaKind::Text => self.supports_text,
            MediaKind::Image => self.supports_image,
            MediaKind::Video => self.supports_video,
            MediaKind::Link => self.supports_link,
        }
    }
}

/// Capability matrix exposed to Integrations and publishing flows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityMatrix {
    pub providers: BTreeMap<String, ProviderCapability>,
}

impl CapabilityMatrix {
    pub fn register(&mut self, capability: ProviderCapability) {
        self.providers.insert(capability.provider_id.clone(), capability);
    }

    pub fn capability(&self, provider_id: &str) -> Option<&ProviderCapability> {
        self.providers.get(provider_id)
    }
}

/// Typed publish request shared by Campaign, Social and Video surfaces.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishRequest {
    pub source_id: Uuid,
    pub source_kind: String,
    pub destination: String,
    pub media_kind: MediaKind,
    pub asset_url: Option<String>,
    pub asset_bytes: Option<Vec<u8>>,
    pub caption: Option<String>,
    pub link: Option<String>,
    pub schedule_at: Option<DateTime<Utc>>,
    pub target_account: Option<String>,
    pub idempotency_key: String,
}

/// Per-destination receipt stored by the outbox worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishReceipt {
    pub id: Uuid,
    pub source_id: Uuid,
    pub destination: String,
    pub status: PublishStatus,
    pub remote_id: Option<String>,
    pub permalink: Option<String>,
    pub error: Option<String>,
    pub attempts: u32,
    pub idempotency_key: String,
    pub updated_at: DateTime<Utc>,
}

/// Receipt lifecycle. Failed targets can be retried without resending others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublishStatus {
    Queued,
    InProgress,
    Published,
    Failed,
    Skipped,
}

/// Validation / transport errors. Messages are intentionally user-facing and
/// never contain credentials or raw provider responses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublishError {
    UnknownProvider(String),
    UnsupportedMedia { destination: String, media_kind: MediaKind },
    MissingAsset,
    AssetTooLarge { limit: u64 },
    CaptionTooLong { limit: usize },
    MissingIdempotencyKey,
    IdempotencyConflict,
    InvalidRequest(String),
    ProviderFailure(String),
}

impl fmt::Display for PublishError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PublishError::UnknownProvider(provider) => {
                write!(f, "publishing destination '{provider}' is not registered")
            }
            PublishError::UnsupportedMedia { destination, media_kind } => {
                write!(f, "destination '{destination}' does not support {media_kind:?} media")
            }
            PublishError::MissingAsset => write!(f, "publishing request is missing its asset"),
            PublishError::AssetTooLarge { limit } => {
                write!(f, "publishing asset exceeds the destination limit of {limit} bytes")
            }
            PublishError::CaptionTooLong { limit } => {
                write!(f, "publishing caption exceeds the destination limit of {limit} characters")
            }
            PublishError::MissingIdempotencyKey => write!(f, "publishing request needs an idempotency key"),
            PublishError::IdempotencyConflict => {
                write!(f, "publishing idempotency key was reused for a different request")
            }
            PublishError::InvalidRequest(message) => write!(f, "invalid publishing request: {message}"),
            PublishError::ProviderFailure(message) => write!(f, "publishing provider failed: {message}"),
        }
    }
}

impl std::error::Error for PublishError {}

/// Validates a request against the registered destination capability matrix.
pub fn validate_request<'a>(
    matrix: &'a CapabilityMatrix,
    request: &PublishRequest,
) -> Result<&'a ProviderCapability, PublishError> {
    if request.idempotency_key.trim().is_empty() {
        return Err(PublishError::MissingIdempotencyKey);
    }
    if request.destination.trim().is_empty() {
        return Err(PublishError::InvalidRequest("destination is required".to_string()));
    }
    if request.source_kind.trim().is_empty() {
        return Err(PublishError::InvalidRequest("source_kind is required".to_string()));
    }
    let capability = matrix
        .capability(&request.destination)
        .ok_or_else(|| PublishError::UnknownProvider(request.destination.clone()))?;
    if !capability.supports(request.media_kind) {
        return Err(PublishError::UnsupportedMedia {
            destination: request.destination.clone(),
            media_kind: request.media_kind,
        });
    }
    if matches!(request.media_kind, MediaKind::Image | MediaKind::Video)
        && request.asset_url.is_none()
        && request.asset_bytes.is_none()
    {
        return Err(PublishError::MissingAsset);
    }
    if matches!(request.media_kind, MediaKind::Link) && request.link.is_none() {
        return Err(PublishError::MissingAsset);
    }
    if let Some(bytes) = request.asset_bytes.as_ref() {
        if bytes.len() as u64 > capability.max_bytes {
            return Err(PublishError::AssetTooLarge { limit: capability.max_bytes });
        }
    }
    if let Some(caption) = request.caption.as_ref() {
        if caption.chars().count() > capability.max_caption_chars {
            return Err(PublishError::CaptionTooLong { limit: capability.max_caption_chars });
        }
    }
    Ok(capability)
}

/// Deterministic provider double for contract tests and offline browser UAT.
/// It never performs network I/O and never calls public provider APIs.
#[derive(Debug, Default)]
pub struct DeterministicPublishDouble {
    matrix: CapabilityMatrix,
    receipts: BTreeMap<String, PublishReceipt>,
    requests: BTreeMap<String, PublishRequest>,
    calls: usize,
    fail_destinations: Vec<String>,
}

impl DeterministicPublishDouble {
    pub fn new(matrix: CapabilityMatrix) -> Self {
        Self {
            matrix,
            receipts: BTreeMap::new(),
            requests: BTreeMap::new(),
            calls: 0,
            fail_destinations: Vec::new(),
        }
    }

    pub fn fail_destination(&mut self, destination: &str) {
        if !self.fail_destinations.iter().any(|item| item == destination) {
            self.fail_destinations.push(destination.to_string());
        }
    }

    pub fn calls(&self) -> usize {
        self.calls
    }

    pub fn receipt(&self, idempotency_key: &str) -> Option<&PublishReceipt> {
        self.receipts.get(idempotency_key)
    }

    /// Publishes one destination. Replaying the same idempotency key returns
    /// the stored receipt without another provider call. A failed target can
    /// be retried while only that destination is sent. Reusing a key for a
    /// different request is rejected rather than returning another receipt.
    pub fn publish(&mut self, request: PublishRequest) -> Result<PublishReceipt, PublishError> {
        if let Some(existing) = self.receipts.get(&request.idempotency_key) {
            if self.requests.get(&request.idempotency_key) != Some(&request) {
                return Err(PublishError::IdempotencyConflict);
            }
            match existing.status {
                PublishStatus::Published => return Ok(existing.clone()),
                PublishStatus::Failed => {
                    // Retry only the failed destination; never touch siblings.
                }
                PublishStatus::Queued | PublishStatus::InProgress | PublishStatus::Skipped => {
                    return Ok(existing.clone());
                }
            }
        }
        validate_request(&self.matrix, &request)?;
        self.calls += 1;
        let now = Utc::now();
        let id = self
            .receipts
            .get(&request.idempotency_key)
            .map(|existing| existing.id)
            .unwrap_or_else(Uuid::new_v4);
        let attempts = self
            .receipts
            .get(&request.idempotency_key)
            .map(|existing| existing.attempts + 1)
            .unwrap_or(1);
        if self.fail_destinations.iter().any(|item| item == &request.destination) {
            let receipt = PublishReceipt {
                id,
                source_id: request.source_id,
                destination: request.destination.clone(),
                status: PublishStatus::Failed,
                remote_id: None,
                permalink: None,
                error: Some("simulated provider failure".to_string()),
                attempts,
                idempotency_key: request.idempotency_key.clone(),
                updated_at: now,
            };
            self.requests
                .insert(request.idempotency_key.clone(), request.clone());
            self.receipts.insert(request.idempotency_key, receipt.clone());
            return Ok(receipt);
        }
        let receipt = PublishReceipt {
            id,
            source_id: request.source_id,
            destination: request.destination.clone(),
            status: PublishStatus::Published,
            remote_id: Some(format!("double:{}", request.idempotency_key)),
            permalink: Some(format!("https://double.invalid/{}", request.idempotency_key)),
            error: None,
            attempts,
            idempotency_key: request.idempotency_key.clone(),
            updated_at: now,
        };
        self.requests
            .insert(request.idempotency_key.clone(), request.clone());
        self.receipts.insert(receipt.idempotency_key.clone(), receipt.clone());
        Ok(receipt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matrix() -> CapabilityMatrix {
        let mut matrix = CapabilityMatrix::default();
        matrix.register(ProviderCapability {
            provider_id: "social-double".to_string(),
            supports_text: true,
            supports_image: true,
            supports_video: false,
            supports_link: true,
            max_bytes: 1_024,
            max_caption_chars: 40,
            async_publish: false,
            auth_kind: "oauth".to_string(),
        });
        matrix.register(ProviderCapability {
            provider_id: "video-double".to_string(),
            supports_text: true,
            supports_image: false,
            supports_video: true,
            supports_link: false,
            max_bytes: 10_000,
            max_caption_chars: 120,
            async_publish: true,
            auth_kind: "oauth".to_string(),
        });
        matrix
    }

    fn request(destination: &str, key: &str) -> PublishRequest {
        PublishRequest {
            source_id: Uuid::new_v4(),
            source_kind: "social_post".to_string(),
            destination: destination.to_string(),
            media_kind: MediaKind::Image,
            asset_url: Some("https://assets.invalid/image.png".to_string()),
            asset_bytes: None,
            caption: Some("fixture".to_string()),
            link: None,
            schedule_at: None,
            target_account: Some("acct-1".to_string()),
            idempotency_key: key.to_string(),
        }
    }

    #[test]
    fn unsupported_media_fails_explicitly() {
        let error = validate_request(&matrix(), &request("video-double", "k1"))
            .expect_err("video provider rejects images");
        assert!(matches!(error, PublishError::UnsupportedMedia { .. }));
    }

    #[test]
    fn request_limits_and_missing_assets_are_validated() {
        let mut too_large = request("social-double", "k2");
        too_large.asset_bytes = Some(vec![0; 1_025]);
        too_large.asset_url = None;
        assert!(matches!(
            validate_request(&matrix(), &too_large),
            Err(PublishError::AssetTooLarge { .. })
        ));
        let mut long_caption = request("social-double", "k3");
        long_caption.caption = Some("x".repeat(41));
        assert!(matches!(
            validate_request(&matrix(), &long_caption),
            Err(PublishError::CaptionTooLong { .. })
        ));
        let mut missing = request("social-double", "k4");
        missing.asset_url = None;
        assert_eq!(validate_request(&matrix(), &missing), Err(PublishError::MissingAsset));
    }

    #[test]
    fn duplicate_idempotency_key_prevents_duplicate_external_posts() {
        let mut double = DeterministicPublishDouble::new(matrix());
        let original = request("social-double", "same-key");
        let first = double.publish(original.clone()).expect("first publish");
        let second = double.publish(original).expect("exact replay");
        assert_eq!(first.status, PublishStatus::Published);
        assert_eq!(first.id, second.id);
        assert_eq!(double.calls(), 1, "replay must not call the provider twice");
    }

    #[test]
    fn idempotency_key_rejects_a_changed_request() {
        let original = request("social-double", "shared-key");
        let mut changed_requests = Vec::new();
        let mut changed_source = original.clone();
        changed_source.source_id = Uuid::new_v4();
        changed_requests.push(changed_source);
        let mut changed_destination = original.clone();
        changed_destination.destination = "video-double".to_string();
        changed_requests.push(changed_destination);
        let mut changed_media = original.clone();
        changed_media.media_kind = MediaKind::Text;
        changed_requests.push(changed_media);
        let mut changed_target = original.clone();
        changed_target.target_account = Some("another-account".to_string());
        changed_requests.push(changed_target);
        let mut changed_payload = original.clone();
        changed_payload.caption = Some("different content".to_string());
        changed_requests.push(changed_payload);

        for changed in changed_requests {
            let mut double = DeterministicPublishDouble::new(matrix());
            double.publish(original.clone()).expect("first publish");
            assert_eq!(
                double.publish(changed),
                Err(PublishError::IdempotencyConflict),
                "a changed source, destination, media, account or payload cannot reuse a key"
            );
            assert_eq!(double.calls(), 1, "conflict must not call the provider");
        }
    }

    #[test]
    fn retry_only_resends_the_failed_destination() {
        let mut double = DeterministicPublishDouble::new(matrix());
        double.fail_destination("video-double");
        let mut video = request("video-double", "video-key");
        video.media_kind = MediaKind::Video;
        let failed = double.publish(video).expect("video provider double returns failed receipt");
        assert_eq!(failed.status, PublishStatus::Failed);
        let sibling = double
            .publish(request("social-double", "social-key"))
            .expect("sibling destination succeeds");
        assert_eq!(sibling.status, PublishStatus::Published);

        let mut retry = DeterministicPublishDouble::new(matrix());
        retry.fail_destination("video-double");
        let mut video_retry = request("video-double", "video-retry");
        video_retry.media_kind = MediaKind::Video;
        let first = retry.publish(video_retry.clone()).expect("first attempt");
        assert_eq!(first.status, PublishStatus::Failed);
        // A fresh double with the destination healthy publishes once with same key.
        retry.fail_destinations.clear();
        let second = retry.publish(video_retry).expect("retry success");
        assert_eq!(second.status, PublishStatus::Published);
        assert_eq!(second.id, first.id);
        assert_eq!(second.attempts, 2);
    }
}
