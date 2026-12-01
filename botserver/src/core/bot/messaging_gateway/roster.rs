//! The deliverable platform roster of the messaging gateway (#3094, #3103).
//!
//! One botserver process hosts every row below: the roster is the registry the
//! pipeline resolves a channel name against, and it is the source of the
//! published capability matrix. A row is a *description*, never a promise: the
//! effective matrix a bot gets is `platform.capabilities` intersected with the
//! adapter compiled in and the credentials in Vault.
//!
//! `PLATFORMS` is the documented roster: every row in it is deliverable in a
//! default build, so the published documented count can never exceed it.
//! Transport families that still need their own adapter live in
//! `PENDING_PLATFORMS`: they are published as pending, never as reachable, and
//! a channel id that resolves to one degrades with a clear reason.
//!
//! Adding a platform is one row here plus, when the platform has a JSON or
//! form-encoded send API, one `SendContract` in `contracts.rs`. Nothing else in
//! the gateway changes: sessions, degradation, typing and publication are
//! platform agnostic.

use super::limits::{
    LIMITS_CALL, LIMITS_CHAT, LIMITS_FULL, LIMITS_MAIL, LIMITS_MESSENGER, LIMITS_NONE, LIMITS_TEXT,
};
use super::matrices::{
    MATRIX_CALL, MATRIX_CHAT, MATRIX_FULL, MATRIX_INSTAGRAM, MATRIX_KAKAO, MATRIX_MAIL,
    MATRIX_MASTODON, MATRIX_NONE, MATRIX_RICH, MATRIX_SIGNAL, MATRIX_TEXT, MATRIX_THREEMA,
    MATRIX_WECHAT,
};
use super::platform::{AdapterKind, PlatformProfile, Transport};

/// The profile the planner degrades against for a channel the roster does not
/// know, so an unknown channel still produces a note instead of a panic.
pub const UNKNOWN_PLATFORM: PlatformProfile = PlatformProfile {
    id: "unknown",
    name: "Unknown channel",
    name_key: "channel-gateway-platform-unknown",
    transport: Transport::Webhook,
    adapter: AdapterKind::None,
    capabilities: MATRIX_NONE,
    limits: LIMITS_NONE,
    credential_fields: &[],
};

/// Every platform the gateway documents and can deliver to in a default build.
/// The order is the published order.
pub const PLATFORMS: [PlatformProfile; 20] = [
    PlatformProfile {
        id: "web",
        name: "Web Chat",
        name_key: "channel-gateway-platform-web",
        transport: Transport::Socket,
        adapter: AdapterKind::BuiltIn,
        capabilities: MATRIX_FULL,
        limits: LIMITS_FULL,
        credential_fields: &[],
    },
    PlatformProfile {
        id: "voice",
        name: "Voice",
        name_key: "channel-gateway-platform-voice",
        transport: Transport::Voice,
        adapter: AdapterKind::BuiltIn,
        capabilities: MATRIX_CALL,
        limits: LIMITS_CALL,
        credential_fields: &[],
    },
    PlatformProfile {
        id: "telegram",
        name: "Telegram",
        name_key: "channel-gateway-platform-telegram",
        transport: Transport::Webhook,
        adapter: AdapterKind::Feature("telegram"),
        capabilities: MATRIX_RICH,
        limits: LIMITS_CHAT,
        credential_fields: &["bot-token", "webhook-secret"],
    },
    PlatformProfile {
        id: "whatsapp",
        name: "WhatsApp",
        name_key: "channel-gateway-platform-whatsapp",
        transport: Transport::Webhook,
        adapter: AdapterKind::Feature("whatsapp"),
        capabilities: MATRIX_CHAT,
        limits: LIMITS_MESSENGER,
        credential_fields: &["api-key", "verify-token", "phone-number-id"],
    },
    PlatformProfile {
        id: "instagram",
        name: "Instagram",
        name_key: "channel-gateway-platform-instagram",
        transport: Transport::Webhook,
        adapter: AdapterKind::Feature("instagram"),
        capabilities: MATRIX_INSTAGRAM,
        limits: LIMITS_MESSENGER,
        credential_fields: &["access-token", "page-id", "app-secret"],
    },
    PlatformProfile {
        id: "messenger",
        name: "Facebook Messenger",
        name_key: "channel-gateway-platform-messenger",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_CHAT,
        limits: LIMITS_MESSENGER,
        credential_fields: &["access-token", "verify-token", "app-secret"],
    },
    PlatformProfile {
        id: "msteams",
        name: "Microsoft Teams",
        name_key: "channel-gateway-platform-msteams",
        transport: Transport::Webhook,
        adapter: AdapterKind::Feature("msteams"),
        capabilities: MATRIX_RICH,
        limits: LIMITS_CHAT,
        credential_fields: &["app-id", "app-secret", "tenant-id", "bot-id"],
    },
    PlatformProfile {
        id: "slack",
        name: "Slack",
        name_key: "channel-gateway-platform-slack",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_RICH,
        limits: LIMITS_CHAT,
        credential_fields: &["bot-token", "signing-secret", "app-id"],
    },
    PlatformProfile {
        id: "discord",
        name: "Discord",
        name_key: "channel-gateway-platform-discord",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_RICH,
        limits: LIMITS_CHAT,
        credential_fields: &["bot-token", "client-id", "client-secret", "public-key"],
    },
    PlatformProfile {
        id: "matrix",
        name: "Matrix",
        name_key: "channel-gateway-platform-matrix",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_RICH,
        limits: LIMITS_CHAT,
        credential_fields: &["access-token", "server-url"],
    },
    PlatformProfile {
        id: "googlechat",
        name: "Google Chat",
        name_key: "channel-gateway-platform-googlechat",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_RICH,
        limits: LIMITS_CHAT,
        credential_fields: &["access-token", "service-account"],
    },
    PlatformProfile {
        id: "line",
        name: "LINE",
        name_key: "channel-gateway-platform-line",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_CHAT,
        limits: LIMITS_MESSENGER,
        credential_fields: &["access-token", "channel-secret"],
    },
    PlatformProfile {
        id: "viber",
        name: "Viber",
        name_key: "channel-gateway-platform-viber",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_CHAT,
        limits: LIMITS_MESSENGER,
        credential_fields: &["auth-token", "sender-id"],
    },
    PlatformProfile {
        id: "wechat",
        name: "WeChat",
        name_key: "channel-gateway-platform-wechat",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_WECHAT,
        limits: LIMITS_MESSENGER,
        credential_fields: &["app-id", "app-secret"],
    },
    PlatformProfile {
        id: "kakao",
        name: "KakaoTalk",
        name_key: "channel-gateway-platform-kakao",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_KAKAO,
        limits: LIMITS_CHAT,
        credential_fields: &["access-token"],
    },
    PlatformProfile {
        id: "zalo",
        name: "Zalo",
        name_key: "channel-gateway-platform-zalo",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_CHAT,
        limits: LIMITS_MESSENGER,
        credential_fields: &["access-token", "app-secret"],
    },
    PlatformProfile {
        id: "threema",
        name: "Threema",
        name_key: "channel-gateway-platform-threema",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_THREEMA,
        limits: LIMITS_MESSENGER,
        credential_fields: &["gateway-secret", "from-id"],
    },
    PlatformProfile {
        id: "wire",
        name: "Wire",
        name_key: "channel-gateway-platform-wire",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_CHAT,
        limits: LIMITS_MESSENGER,
        credential_fields: &["access-token", "client-id"],
    },
    PlatformProfile {
        id: "rocketchat",
        name: "Rocket.Chat",
        name_key: "channel-gateway-platform-rocketchat",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_RICH,
        limits: LIMITS_CHAT,
        credential_fields: &["auth-token", "user-id", "server-url"],
    },
    PlatformProfile {
        id: "mattermost",
        name: "Mattermost",
        name_key: "channel-gateway-platform-mattermost",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_RICH,
        limits: LIMITS_CHAT,
        credential_fields: &["access-token", "server-url"],
    },
];

/// Transport families the gateway publishes as pending. A row here is never
/// counted as documented: the roster and the matrix must agree, so a platform
/// with no deliverable adapter in a default build stays out of `PLATFORMS`.
pub const PENDING_PLATFORMS: [PlatformProfile; 4] = [
    PlatformProfile {
        id: "email",
        name: "Email",
        name_key: "channel-gateway-platform-email",
        transport: Transport::Mail,
        adapter: AdapterKind::None,
        capabilities: MATRIX_MAIL,
        limits: LIMITS_MAIL,
        credential_fields: &[
            "smtp-host",
            "smtp-port",
            "smtp-user",
            "smtp-password",
            "imap-host",
            "imap-port",
            "from-address",
        ],
    },
    PlatformProfile {
        id: "sms",
        name: "SMS",
        name_key: "channel-gateway-platform-sms",
        transport: Transport::Webhook,
        adapter: AdapterKind::None,
        capabilities: MATRIX_TEXT,
        limits: LIMITS_TEXT,
        credential_fields: &["account-sid", "auth-token", "from-number"],
    },
    PlatformProfile {
        id: "signal",
        name: "Signal",
        name_key: "channel-gateway-platform-signal",
        transport: Transport::Webhook,
        adapter: AdapterKind::None,
        capabilities: MATRIX_SIGNAL,
        limits: LIMITS_MESSENGER,
        credential_fields: &["account", "device-id"],
    },
    PlatformProfile {
        id: "mastodon",
        name: "Mastodon",
        name_key: "channel-gateway-platform-mastodon",
        transport: Transport::Webhook,
        adapter: AdapterKind::None,
        capabilities: MATRIX_MASTODON,
        limits: LIMITS_CHAT,
        credential_fields: &["access-token", "instance-url"],
    },
];

/// Looks a platform up by its channel id.
///
/// The id is trimmed and lower-cased first: a webhook payload, a Vault field
/// name and a route parameter all arrive in different shapes, and a
/// case-sensitive lookup is the classic way a connected channel silently
/// becomes "unknown".
pub fn platform(id: &str) -> Option<&'static PlatformProfile> {
    let normalized = normalize_platform_id(id);
    PLATFORMS
        .iter()
        .chain(PENDING_PLATFORMS.iter())
        .find(|profile| profile.id == normalized.as_str())
}

/// The channel id as the gateway stores it.
pub fn normalize_platform_id(id: &str) -> String {
    id.trim().to_ascii_lowercase()
}

/// Every platform the gateway can deliver to in this build.
///
/// The published matrix iterates `PLATFORMS`, which is already the deliverable
/// set; the filter stays as a compile-time invariant, not a runtime selection.
pub fn deliverable_platforms() -> impl Iterator<Item = &'static PlatformProfile> {
    PLATFORMS
        .iter()
        .filter(|profile| profile.adapter.is_deliverable())
}

/// Platforms whose delivery is not implemented in this build, with the reason
/// the published matrix shows.
pub fn pending_platforms() -> impl Iterator<Item = &'static PlatformProfile> {
    PENDING_PLATFORMS.iter()
}
