//! Provider capability matrix exposed to the API, UI and adapters.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::types::{MediaKind, ProviderId};

/// Provider capability row used by the UI matrix and request validation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderCapability {
    pub provider_id: ProviderId,
    pub display_name: String,
    pub supports_text: bool,
    pub supports_image: bool,
    pub supports_video: bool,
    pub supports_link: bool,
    pub max_bytes: u64,
    pub max_caption_chars: usize,
    pub async_publish: bool,
    pub auth_kind: String,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub token_refresh: bool,
    #[serde(default)]
    pub requires_connection: bool,
    /// Target selectors this destination accepts (`account`, `page`, `channel`).
    #[serde(default)]
    pub account_selection: Vec<String>,
    /// Image byte limit when it is tighter than `max_bytes` (0 = use `max_bytes`).
    #[serde(default)]
    pub max_image_bytes: u64,
    /// Video byte limit when it is tighter than `max_bytes` (0 = use `max_bytes`).
    #[serde(default)]
    pub max_video_bytes: u64,
    /// Video duration ceiling in seconds (0 = destination does not publish one).
    #[serde(default)]
    pub max_video_duration_secs: u64,
    /// Minimum image aspect ratio (width / height) in thousandths.
    #[serde(default)]
    pub min_image_aspect_ratio_milli: u32,
    /// Maximum image aspect ratio (width / height) in thousandths.
    #[serde(default)]
    pub max_image_aspect_ratio_milli: u32,
    /// Accepted image MIME types when the destination restricts them.
    #[serde(default)]
    pub image_mime_types: Vec<String>,
    /// Accepted video MIME types when the destination restricts them.
    #[serde(default)]
    pub video_mime_types: Vec<String>,
    /// Maximum attachments per publish request (0 = destination does not cap).
    #[serde(default)]
    pub max_attachments: u32,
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

    pub fn is_offline_double(&self) -> bool {
        self.auth_kind == "offline_double"
    }

    /// Byte ceiling for one media kind, honoring tighter per-kind limits.
    pub fn max_bytes_for(&self, kind: MediaKind) -> u64 {
        match kind {
            MediaKind::Image if self.max_image_bytes > 0 => self.max_image_bytes,
            MediaKind::Video if self.max_video_bytes > 0 => self.max_video_bytes,
            _ => self.max_bytes,
        }
    }

    /// Adds media-specific limits without changing the shared contract shape.
    pub fn with_media_limits(
        mut self,
        max_image_bytes: u64,
        max_video_bytes: u64,
        max_video_duration_secs: u64,
        min_image_aspect_ratio_milli: u32,
        max_image_aspect_ratio_milli: u32,
    ) -> Self {
        self.max_image_bytes = max_image_bytes;
        self.max_video_bytes = max_video_bytes;
        self.max_video_duration_secs = max_video_duration_secs;
        self.min_image_aspect_ratio_milli = min_image_aspect_ratio_milli;
        self.max_image_aspect_ratio_milli = max_image_aspect_ratio_milli;
        self
    }
}

/// Capability matrix keyed by provider id.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityMatrix {
    pub providers: BTreeMap<ProviderId, ProviderCapability>,
}

impl CapabilityMatrix {
    pub fn register(&mut self, capability: ProviderCapability) {
        self.providers
            .insert(capability.provider_id.clone(), capability);
    }

    pub fn capability(&self, provider_id: &str) -> Option<&ProviderCapability> {
        self.providers
            .iter()
            .find(|(id, _)| id.as_str() == provider_id)
            .map(|(_, capability)| capability)
    }

    pub fn contains(&self, provider_id: &str) -> bool {
        self.capability(provider_id).is_some()
    }

    pub fn provider_ids(&self) -> Vec<String> {
        self.providers.keys().map(|id| id.to_string()).collect()
    }

    /// Public capability rows in deterministic provider-id order.
    pub fn rows(&self) -> Vec<ProviderCapability> {
        self.providers.values().cloned().collect()
    }
}

fn scope_list(raw: &[&str]) -> Vec<String> {
    raw.iter().map(|value| (*value).to_string()).collect()
}

fn selection(raw: &[&str]) -> Vec<String> {
    raw.iter().map(|value| (*value).to_string()).collect()
}

macro_rules! capability {
    ($id:expr, $display_name:expr, $flags:expr, $max_bytes:expr, $max_caption_chars:expr, $async_publish:expr, $auth_kind:expr, $scopes:expr, $token_refresh:expr, $requires_connection:expr, $account_selection:expr $(,)?) => {
        ProviderCapability {
            provider_id: ProviderId::builtin($id),
            display_name: $display_name.to_string(),
            supports_text: $flags.0,
            supports_image: $flags.1,
            supports_video: $flags.2,
            supports_link: $flags.3,
            max_bytes: $max_bytes,
            max_caption_chars: $max_caption_chars,
            async_publish: $async_publish,
            auth_kind: $auth_kind.to_string(),
            scopes: scope_list($scopes),
            token_refresh: $token_refresh,
            requires_connection: $requires_connection,
            account_selection: selection($account_selection),
            max_image_bytes: 0,
            max_video_bytes: 0,
            max_video_duration_secs: 0,
            min_image_aspect_ratio_milli: 0,
            max_image_aspect_ratio_milli: 0,
            image_mime_types: Vec::new(),
            video_mime_types: Vec::new(),
            max_attachments: 0,
        }
    };
}

/// Built-in social publishing providers plus the offline deterministic double.
///
/// Scopes mirror `oauth::provider_config` for OAuth providers so the
/// Integrations metadata and the consent screen never drift apart.
pub fn built_in_publishing_matrix() -> CapabilityMatrix {
    let mut matrix = CapabilityMatrix::default();
    matrix.register(capability!(
        "instagram",
        "Instagram",
        (false, true, true, false),
        8 * 1024 * 1024,
        2_200,
        true,
        "oauth2",
        &[
            "instagram_basic",
            "instagram_content_publish",
            "pages_show_list",
            "pages_read_engagement",
            "business_management",
        ],
        true,
        true,
        &["page", "account"],
    ));
    matrix.register(capability!(
        "facebook_pages",
        "Facebook Pages",
        (true, true, true, true),
        25 * 1024 * 1024,
        63_206,
        false,
        "oauth2",
        &[
            "pages_show_list",
            "pages_read_engagement",
            "pages_manage_posts",
        ],
        true,
        true,
        &["page"],
    ));
    matrix.register(
        capability!(
            "bluesky",
            "Bluesky",
            (true, true, true, true),
            300_000_000,
            300,
            true,
            "protocol",
            &[],
            false,
            true,
            &["account"],
        )
        // #4581 — AT Protocol media limits: images 1,000,000 bytes each, video
        // MP4 up to 300,000,000 bytes / 180s, aspect ratio 0.05..=20.
        .with_media_limits(1_000_000, 300_000_000, 180, 50, 20_000),
    );
    // #4589 — Discord webhook or bot-token destination. Standard server
    // upload ceiling is 10 MiB per attachment; message text is capped at 2000
    // characters and images/videos are restricted to Discord-renderable types.
    let mut discord = capability!(
        "discord",
        "Discord",
        (true, true, true, true),
        10 * 1024 * 1024,
        2_000,
        false,
        "token",
        &[],
        false,
        true,
        &["channel", "guild"],
    )
    .with_media_limits(10 * 1024 * 1024, 10 * 1024 * 1024, 0, 0, 0);
    discord.image_mime_types = vec![
        "image/png".to_string(),
        "image/jpeg".to_string(),
        "image/gif".to_string(),
        "image/webp".to_string(),
    ];
    discord.video_mime_types = vec!["video/mp4".to_string(), "video/webm".to_string()];
    discord.max_attachments = 1;
    matrix.register(discord);
    matrix.register(capability!(
        "tiktok",
        "TikTok",
        (false, true, true, false),
        100 * 1024 * 1024,
        2_200,
        true,
        "oauth2",
        &["video.publish", "video.upload", "user.info.basic"],
        true,
        true,
        &["account"],
    ));
    matrix.register(capability!(
        "youtube",
        "YouTube",
        (false, false, true, false),
        256 * 1024 * 1024,
        5_000,
        true,
        "oauth2",
        &["https://www.googleapis.com/auth/youtube.upload"],
        true,
        true,
        &["channel"],
    ));
    matrix.register(capability!(
        "pinterest",
        "Pinterest",
        (false, true, true, true),
        100 * 1024 * 1024,
        500,
        false,
        "oauth2",
        &["boards:read", "pins:write"],
        true,
        true,
        &["channel"],
    ));
    matrix.register(capability!(
        "deterministic",
        "Deterministic double",
        (true, true, true, true),
        4_096,
        120,
        false,
        "offline_double",
        &[],
        false,
        false,
        &[],
    ));
    matrix.register(capability!(
        "deterministic-flaky",
        "Deterministic flaky double",
        (true, true, true, true),
        4_096,
        120,
        false,
        "offline_double",
        &[],
        false,
        false,
        &[],
    ));
    matrix
}

/// Response body of `GET /api/apps/integrations/publishing/capabilities`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishingCapabilitiesResponse {
    pub contract_version: u32,
    pub providers: Vec<ProviderCapability>,
    pub media_kinds: Vec<String>,
    pub statuses: Vec<String>,
    /// Fields present on every per-destination receipt.
    pub receipt_fields: Vec<String>,
    /// Idempotency scope used by the enqueue endpoint.
    pub idempotency: String,
    /// Credentials for publishing connections are stored only in Vault.
    pub credential_storage: String,
}

pub fn publishing_capabilities_response() -> PublishingCapabilitiesResponse {
    let matrix = built_in_publishing_matrix();
    PublishingCapabilitiesResponse {
        contract_version: 1,
        providers: matrix.rows(),
        media_kinds: vec![
            "text".to_string(),
            "image".to_string(),
            "video".to_string(),
            "link".to_string(),
        ],
        statuses: vec![
            "queued".to_string(),
            "in_progress".to_string(),
            "published".to_string(),
            "failed".to_string(),
            "skipped".to_string(),
        ],
        receipt_fields: vec![
            "id".to_string(),
            "source_id".to_string(),
            "source_kind".to_string(),
            "destination".to_string(),
            "status".to_string(),
            "remote_id".to_string(),
            "permalink".to_string(),
            "error".to_string(),
            "attempts".to_string(),
            "idempotency_key".to_string(),
        ],
        idempotency: "source_id + destination + idempotency_key (content fingerprinted)"
            .to_string(),
        credential_storage: "vault_only".to_string(),
    }
}
