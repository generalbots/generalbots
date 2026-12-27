//! Typed identifiers and payloads of the shared publishing contract.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// Provider/destination identifier (`instagram`, `facebook_pages`, ...).
///
/// Lowercase slug only, bounded so a provider id can never carry secrets,
/// paths or SQL fragments into logs, event metadata or capability lookups.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProviderId(String);

const MAX_PROVIDER_ID_LEN: usize = 64;

impl ProviderId {
    pub fn parse(raw: &str) -> Result<Self, PublishError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.len() > MAX_PROVIDER_ID_LEN {
            return Err(PublishError::InvalidRequest(
                "provider id must be 1..=64 characters".to_string(),
            ));
        }
        let valid = trimmed
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_' || ch == '-');
        if !valid {
            return Err(PublishError::InvalidRequest(
                "provider id must use lowercase letters, digits, '_' or '-'".to_string(),
            ));
        }
        Ok(Self(trimmed.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
    }

    /// Internal constructor for compile-time provider constants.
    pub(crate) fn builtin(raw: &str) -> Self {
        Self(raw.to_string())
    }
}

impl fmt::Display for ProviderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for ProviderId {
    type Err = PublishError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl Serialize for ProviderId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for ProviderId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        ProviderId::parse(&raw).map_err(serde::de::Error::custom)
    }
}

/// Media kind carried by a publish request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Text,
    Image,
    Video,
    Link,
}

impl MediaKind {
    pub fn as_str(self) -> &'static str {
        match self {
            MediaKind::Text => "text",
            MediaKind::Image => "image",
            MediaKind::Video => "video",
            MediaKind::Link => "link",
        }
    }
}

/// Receipt lifecycle shared by the outbox store, worker and UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublishStatus {
    Queued,
    InProgress,
    Published,
    Failed,
    Skipped,
}

impl PublishStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            PublishStatus::Queued => "queued",
            PublishStatus::InProgress => "in_progress",
            PublishStatus::Published => "published",
            PublishStatus::Failed => "failed",
            PublishStatus::Skipped => "skipped",
        }
    }

    pub fn is_terminal(self) -> bool {
        matches!(self, PublishStatus::Published | PublishStatus::Skipped)
    }
}

/// Destination target selection (account, page or channel of the connection).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishTarget {
    #[serde(default)]
    pub account_id: Option<String>,
    #[serde(default)]
    pub page_id: Option<String>,
    #[serde(default)]
    pub channel_id: Option<String>,
}

impl PublishTarget {
    pub fn from_request(request: &PublishRequest) -> Self {
        Self {
            account_id: non_empty(request.target_account.as_deref()),
            page_id: non_empty(request.target_page.as_deref()),
            channel_id: non_empty(request.target_channel.as_deref()),
        }
    }

    /// Reads only the documented non-secret target selectors from a connection
    /// configuration object. Unrelated configuration keys never leave the row.
    pub fn from_configuration(configuration: &serde_json::Value) -> Self {
        let read = |keys: &[&str]| -> Option<String> {
            keys.iter()
                .find_map(|key| configuration.get(*key).and_then(serde_json::Value::as_str))
                .and_then(|value| non_empty(Some(value)))
        };
        Self {
            account_id: read(&[
                "account_id",
                "ig_user_id",
                "instagram_user_id",
                "instagram_account_id",
                "handle",
                "username",
            ]),
            page_id: read(&["page_id", "facebook_page_id", "channel_id_page"]),
            channel_id: read(&[
                "channel_id",
                "chat_id",
                "telegram_chat_id",
                "board_id",
                "location_id",
                "playlist_id",
                "subreddit",
            ]),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.account_id.is_none() && self.page_id.is_none() && self.channel_id.is_none()
    }

    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if let Some(value) = self.account_id.as_deref() {
            parts.push(format!("account:{value}"));
        }
        if let Some(value) = self.page_id.as_deref() {
            parts.push(format!("page:{value}"));
        }
        if let Some(value) = self.channel_id.as_deref() {
            parts.push(format!("channel:{value}"));
        }
        parts.join(" · ")
    }
}

fn non_empty(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

/// Typed publish request shared by Campaign, Social and Video surfaces.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishRequest {
    /// Source aggregate (campaign, social post or video asset).
    pub source_id: Uuid,
    /// Source aggregate kind (`campaign`, `social_post`, `video_asset`).
    pub source_kind: String,
    /// Destination provider id.
    pub destination: ProviderId,
    pub media_kind: MediaKind,
    #[serde(default)]
    pub asset_url: Option<String>,
    #[serde(default)]
    pub asset_bytes: Option<Vec<u8>>,
    #[serde(default)]
    pub caption: Option<String>,
    #[serde(default)]
    pub link: Option<String>,
    #[serde(default)]
    pub schedule_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub target_account: Option<String>,
    #[serde(default)]
    pub target_page: Option<String>,
    #[serde(default)]
    pub target_channel: Option<String>,
    /// Non-secret metadata (e.g. campaign id, locale). Secret-ish keys are
    /// rejected by validation so credentials never travel in the envelope.
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
    /// Client-generated key for one logical publish to one destination.
    pub idempotency_key: String,
}

impl PublishRequest {
    /// Stable fingerprint binding an idempotency key to the content it names.
    pub fn content_fingerprint(&self) -> String {
        let mut hasher = Sha256::new();
        hasher.update(self.source_id.as_bytes());
        hasher.update(b"|");
        hasher.update(self.source_kind.as_bytes());
        hasher.update(b"|");
        hasher.update(self.destination.as_str().as_bytes());
        hasher.update(b"|");
        hasher.update(self.media_kind.as_str().as_bytes());
        hasher.update(b"|");
        hasher.update(self.asset_url.as_deref().unwrap_or("").as_bytes());
        hasher.update(b"|");
        if let Some(bytes) = self.asset_bytes.as_ref() {
            hasher.update((bytes.len() as u64).to_be_bytes());
            hasher.update(bytes);
        }
        hasher.update(b"|");
        hasher.update(self.caption.as_deref().unwrap_or("").as_bytes());
        hasher.update(b"|");
        hasher.update(self.link.as_deref().unwrap_or("").as_bytes());
        hasher.update(b"|");
        hasher.update(self.target_account.as_deref().unwrap_or("").as_bytes());
        hasher.update(b"|");
        hasher.update(self.target_page.as_deref().unwrap_or("").as_bytes());
        hasher.update(b"|");
        hasher.update(self.target_channel.as_deref().unwrap_or("").as_bytes());
        let digest = hasher.finalize();
        digest.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    pub fn target(&self) -> PublishTarget {
        PublishTarget::from_request(self)
    }
}

/// Per-destination receipt stored by the outbox worker and displayed by UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishReceipt {
    pub id: Uuid,
    pub source_id: Uuid,
    pub source_kind: String,
    pub destination: ProviderId,
    pub media_kind: MediaKind,
    #[serde(default)]
    pub target: PublishTarget,
    #[serde(default)]
    pub connection_id: Option<Uuid>,
    pub status: PublishStatus,
    #[serde(default)]
    pub remote_id: Option<String>,
    #[serde(default)]
    pub permalink: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
    pub attempts: u32,
    pub idempotency_key: String,
    pub content_fingerprint: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl PublishReceipt {
    pub fn from_request(
        id: Uuid,
        request: &PublishRequest,
        connection_id: Option<Uuid>,
        status: PublishStatus,
        now: DateTime<Utc>,
    ) -> Self {
        Self {
            id,
            source_id: request.source_id,
            source_kind: request.source_kind.clone(),
            destination: request.destination.clone(),
            media_kind: request.media_kind,
            target: request.target(),
            connection_id,
            status,
            remote_id: None,
            permalink: None,
            error: None,
            attempts: 0,
            idempotency_key: request.idempotency_key.clone(),
            content_fingerprint: request.content_fingerprint(),
            created_at: now,
            updated_at: now,
        }
    }

    pub fn matches_idempotency(&self, request: &PublishRequest) -> bool {
        self.source_id == request.source_id
            && self.destination == request.destination
            && self.idempotency_key == request.idempotency_key
    }

    pub fn is_failed(&self) -> bool {
        self.status == PublishStatus::Failed
    }
}

/// One recorded execution attempt of a receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishAttempt {
    pub attempt: u32,
    pub status: PublishStatus,
    #[serde(default)]
    pub remote_id: Option<String>,
    #[serde(default)]
    pub permalink: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
    pub at: DateTime<Utc>,
}

/// Validation / transport errors. Messages are intentionally user-facing and
/// never contain credentials or raw provider responses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublishError {
    UnknownProvider(String),
    UnsupportedMedia {
        destination: String,
        media_kind: MediaKind,
    },
    MissingAsset,
    AssetTooLarge {
        limit: u64,
    },
    CaptionTooLong {
        limit: usize,
    },
    MissingIdempotencyKey,
    IdempotencyConflict,
    ConnectionRequired {
        destination: String,
    },
    InvalidRequest(String),
    ProviderFailure(String),
}

impl fmt::Display for PublishError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PublishError::UnknownProvider(provider) => {
                write!(f, "publishing destination '{provider}' is not registered")
            }
            PublishError::UnsupportedMedia {
                destination,
                media_kind,
            } => {
                write!(
                    f,
                    "destination '{destination}' does not support {media_kind:?} media"
                )
            }
            PublishError::MissingAsset => write!(f, "publishing request is missing its asset"),
            PublishError::AssetTooLarge { limit } => {
                write!(
                    f,
                    "publishing asset exceeds the destination limit of {limit} bytes"
                )
            }
            PublishError::CaptionTooLong { limit } => {
                write!(
                    f,
                    "publishing caption exceeds the destination limit of {limit} characters"
                )
            }
            PublishError::MissingIdempotencyKey => {
                write!(f, "publishing request needs an idempotency key")
            }
            PublishError::IdempotencyConflict => {
                write!(f, "idempotency key was already used for different content")
            }
            PublishError::ConnectionRequired { destination } => write!(
                f,
                "connect '{destination}' in Integrations before publishing to it"
            ),
            PublishError::InvalidRequest(message) => {
                write!(f, "invalid publishing request: {message}")
            }
            PublishError::ProviderFailure(message) => {
                write!(f, "publishing provider failed: {message}")
            }
        }
    }
}

impl std::error::Error for PublishError {}

impl PublishError {
    pub fn code(&self) -> &'static str {
        match self {
            PublishError::UnknownProvider(_) => "unknown_provider",
            PublishError::UnsupportedMedia { .. } => "unsupported_media",
            PublishError::MissingAsset => "missing_asset",
            PublishError::AssetTooLarge { .. } => "asset_too_large",
            PublishError::CaptionTooLong { .. } => "caption_too_long",
            PublishError::MissingIdempotencyKey => "missing_idempotency_key",
            PublishError::IdempotencyConflict => "idempotency_conflict",
            PublishError::ConnectionRequired { .. } => "connection_required",
            PublishError::InvalidRequest(_) => "invalid_request",
            PublishError::ProviderFailure(_) => "provider_failure",
        }
    }
}
