//! The deliverable platform roster of the messaging gateway (#3094, #3103).
//!
//! One botserver process hosts every row below: the roster is the registry the
//! pipeline resolves a channel name against, and it is the source of the
//! published capability matrix. A row is a *description*, never a promise: the
//! effective matrix a bot gets is `platform.capabilities` intersected with the
//! adapter compiled in and the credentials in Vault.
//!
//! `PLATFORMS` is the documented roster: every row in it has a delivery path in
//! a default build, so the published documented count can never exceed it. Each
//! row also names *which* component sends the turn (`DeliveryPath`): the socket
//! for `web`, the channel crate for `telegram`/`whatsapp`/`instagram`/`msteams`,
//! the gateway's own JSON transport for the rest. Transport families that still
//! need their own adapter live in `PENDING_PLATFORMS`: they are published as
//! pending, never as reachable, and a channel id that resolves to one degrades
//! with a clear reason.
//!
//! A gateway-http row also says whether an inbound turn reaches the bot
//! (`answers_inbound`): `mattermost` is answered by `super::inbound`, the rest
//! have a send contract only, so the published matrix marks them deliverable
//! but not end to end.
//!
//! `credential_fields` are the exact configuration keys the adapter reads — not
//! a prettified description of them. The matrix uses the same list to decide
//! whether a channel is connected, so a working channel can never be reported
//! as missing a credential (the key it checks is the key the adapter reads).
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
    answers_inbound: false,
};

/// Every platform the gateway documents and can deliver to in a default build.
/// The order is the published order.
pub const PLATFORMS: [PlatformProfile; 19] = [
    PlatformProfile {
        id: "web",
        name: "Web Chat",
        name_key: "channel-gateway-platform-web",
        transport: Transport::Socket,
        adapter: AdapterKind::BuiltIn,
        capabilities: MATRIX_FULL,
        limits: LIMITS_FULL,
        credential_fields: &[],
        answers_inbound: false,
    },
    PlatformProfile {
        id: "telegram",
        name: "Telegram",
        name_key: "channel-gateway-platform-telegram",
        transport: Transport::Webhook,
        adapter: AdapterKind::Feature("telegram"),
        capabilities: MATRIX_RICH,
        limits: LIMITS_CHAT,
        // `bottelegram` reads these literal keys; the webhook secret is a
        // mandatory gate, so a bot without it cannot receive a turn at all.
        credential_fields: &["telegram-bot-token", "telegram-webhook-secret"],
        answers_inbound: false,
    },
    PlatformProfile {
        id: "whatsapp",
        name: "WhatsApp",
        name_key: "channel-gateway-platform-whatsapp",
        transport: Transport::Webhook,
        adapter: AdapterKind::Feature("whatsapp"),
        capabilities: MATRIX_CHAT,
        limits: LIMITS_MESSENGER,
        credential_fields: &[
            "whatsapp-phone-number-id",
            "whatsapp-api-key",
            "whatsapp-verify-token",
            "whatsapp-app-secret",
        ],
        answers_inbound: false,
    },
    PlatformProfile {
        id: "instagram",
        name: "Instagram",
        name_key: "channel-gateway-platform-instagram",
        transport: Transport::Webhook,
        adapter: AdapterKind::Feature("instagram"),
        capabilities: MATRIX_INSTAGRAM,
        limits: LIMITS_MESSENGER,
        credential_fields: &[
            "instagram-access-token",
            "instagram-page-id",
            "instagram-app-secret",
            "instagram-verify-token",
        ],
        answers_inbound: false,
    },
    PlatformProfile {
        id: "messenger",
        name: "Facebook Messenger",
        name_key: "channel-gateway-platform-messenger",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_CHAT,
        limits: LIMITS_MESSENGER,
        credential_fields: &[
            "messenger-access-token",
            "messenger-verify-token",
            "messenger-app-secret",
        ],
        answers_inbound: false,
    },
    PlatformProfile {
        id: "msteams",
        name: "Microsoft Teams",
        name_key: "channel-gateway-platform-msteams",
        transport: Transport::Webhook,
        adapter: AdapterKind::Feature("msteams"),
        capabilities: MATRIX_RICH,
        limits: LIMITS_CHAT,
        credential_fields: &["teams-app-id", "teams-app-password", "teams-tenant-id"],
        answers_inbound: false,
    },
    PlatformProfile {
        id: "slack",
        name: "Slack",
        name_key: "channel-gateway-platform-slack",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_RICH,
        limits: LIMITS_CHAT,
        credential_fields: &["slack-bot-token", "slack-signing-secret", "slack-app-id"],
        answers_inbound: false,
    },
    PlatformProfile {
        id: "discord",
        name: "Discord",
        name_key: "channel-gateway-platform-discord",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_RICH,
        limits: LIMITS_CHAT,
        credential_fields: &[
            "discord-bot-token",
            "discord-client-id",
            "discord-client-secret",
            "discord-public-key",
        ],
        answers_inbound: false,
    },
    PlatformProfile {
        id: "matrix",
        name: "Matrix",
        name_key: "channel-gateway-platform-matrix",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_RICH,
        limits: LIMITS_CHAT,
        credential_fields: &["matrix-access-token", "matrix-server-url"],
        answers_inbound: false,
    },
    PlatformProfile {
        id: "googlechat",
        name: "Google Chat",
        name_key: "channel-gateway-platform-googlechat",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_RICH,
        limits: LIMITS_CHAT,
        credential_fields: &["googlechat-access-token", "googlechat-service-account"],
        answers_inbound: false,
    },
    PlatformProfile {
        id: "line",
        name: "LINE",
        name_key: "channel-gateway-platform-line",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_CHAT,
        limits: LIMITS_MESSENGER,
        credential_fields: &["line-access-token", "line-channel-secret"],
        answers_inbound: false,
    },
    PlatformProfile {
        id: "viber",
        name: "Viber",
        name_key: "channel-gateway-platform-viber",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_CHAT,
        limits: LIMITS_MESSENGER,
        credential_fields: &["viber-auth-token", "viber-sender-id"],
        answers_inbound: false,
    },
    PlatformProfile {
        id: "wechat",
        name: "WeChat",
        name_key: "channel-gateway-platform-wechat",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_WECHAT,
        limits: LIMITS_MESSENGER,
        credential_fields: &["wechat-app-id", "wechat-app-secret", "wechat-access-token"],
        // The send API authenticates with the short-lived `access_token` the
        // app id and secret are exchanged for; the generic transport can only
        // read one value, so the matrix publishes that token's own key instead
        // of claiming the exchange happens inside the gateway.
        answers_inbound: false,
    },
    PlatformProfile {
        id: "kakao",
        name: "KakaoTalk",
        name_key: "channel-gateway-platform-kakao",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_KAKAO,
        limits: LIMITS_CHAT,
        credential_fields: &["kakao-access-token"],
        answers_inbound: false,
    },
    PlatformProfile {
        id: "zalo",
        name: "Zalo",
        name_key: "channel-gateway-platform-zalo",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_CHAT,
        limits: LIMITS_MESSENGER,
        credential_fields: &["zalo-access-token", "zalo-app-secret"],
        answers_inbound: false,
    },
    PlatformProfile {
        id: "threema",
        name: "Threema",
        name_key: "channel-gateway-platform-threema",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_THREEMA,
        limits: LIMITS_MESSENGER,
        credential_fields: &["threema-gateway-secret", "threema-from-id"],
        answers_inbound: false,
    },
    PlatformProfile {
        id: "wire",
        name: "Wire",
        name_key: "channel-gateway-platform-wire",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_CHAT,
        limits: LIMITS_MESSENGER,
        credential_fields: &["wire-access-token", "wire-client-id"],
        answers_inbound: false,
    },
    PlatformProfile {
        id: "rocketchat",
        name: "Rocket.Chat",
        name_key: "channel-gateway-platform-rocketchat",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_RICH,
        limits: LIMITS_CHAT,
        credential_fields: &[
            "rocketchat-auth-token",
            "rocketchat-user-id",
            "rocketchat-server-url",
        ],
        answers_inbound: false,
    },
    PlatformProfile {
        id: "mattermost",
        name: "Mattermost",
        name_key: "channel-gateway-platform-mattermost",
        transport: Transport::Webhook,
        adapter: AdapterKind::Generic,
        capabilities: MATRIX_RICH,
        limits: LIMITS_CHAT,
        credential_fields: &[
            "mattermost-access-token",
            "mattermost-server-url",
            "mattermost-verify-token",
        ],
        // The gateway's own inbound route answers Mattermost turns: the
        // outgoing webhook is normalised, the pipeline runs and the answer
        // leaves through the same send contract (#3094). The verify token is
        // the webhook's own secret and is mandatory: an unconfigured token
        // refuses every delivery.
        answers_inbound: true,
    },
];

/// Transport families the gateway publishes as pending. A row here is never
/// counted as documented: the roster and the matrix must agree, so a platform
/// with no delivery path in a default build stays out of `PLATFORMS`.
///
/// `voice` is here because the tree has no telephony transport: the built-in
/// `VoiceAdapter` is a placeholder that logs and returns success, so publishing
/// it as a callable channel would promise a call the server cannot place. Voice
/// *notes* still travel as audio attachments on the platforms that take them.
///
/// `email` and `sms` are here because neither is routed through the gateway:
/// mail leaves through `SEND MAIL` (SMTP) and the IMAP indexing path, SMS
/// through the `botchannels::twilio_sms` provider. Both work; neither is a
/// gateway adapter, and the matrix does not count them.
pub const PENDING_PLATFORMS: [PlatformProfile; 5] = [
    PlatformProfile {
        id: "voice",
        name: "Voice",
        name_key: "channel-gateway-platform-voice",
        transport: Transport::Voice,
        adapter: AdapterKind::None,
        capabilities: MATRIX_CALL,
        limits: LIMITS_CALL,
        credential_fields: &[],
        answers_inbound: false,
    },
    PlatformProfile {
        id: "email",
        name: "Email",
        name_key: "channel-gateway-platform-email",
        transport: Transport::Mail,
        adapter: AdapterKind::None,
        capabilities: MATRIX_MAIL,
        limits: LIMITS_MAIL,
        // No gateway adapter, so the gateway declares no key: mail credentials
        // belong to the mailbox configuration `SEND MAIL` and IMAP indexing
        // read, and publishing a guess here would send an operator to a key
        // nothing reads.
        credential_fields: &[],
        answers_inbound: false,
    },
    PlatformProfile {
        id: "sms",
        name: "SMS",
        name_key: "channel-gateway-platform-sms",
        transport: Transport::Webhook,
        adapter: AdapterKind::None,
        capabilities: MATRIX_TEXT,
        limits: LIMITS_TEXT,
        // Twilio credentials belong to the `botchannels::twilio_sms` provider,
        // not to the gateway.
        credential_fields: &[],
        answers_inbound: false,
    },
    PlatformProfile {
        id: "signal",
        name: "Signal",
        name_key: "channel-gateway-platform-signal",
        transport: Transport::Webhook,
        adapter: AdapterKind::None,
        capabilities: MATRIX_SIGNAL,
        limits: LIMITS_MESSENGER,
        credential_fields: &[],
        answers_inbound: false,
    },
    PlatformProfile {
        id: "mastodon",
        name: "Mastodon",
        name_key: "channel-gateway-platform-mastodon",
        transport: Transport::Webhook,
        adapter: AdapterKind::None,
        capabilities: MATRIX_MASTODON,
        limits: LIMITS_CHAT,
        credential_fields: &[],
        answers_inbound: false,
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
/// It reads the delivery path rather than the adapter kind, so a built-in
/// adapter on a transport that does not exist (a stub) can never be counted.
pub fn deliverable_platforms() -> impl Iterator<Item = &'static PlatformProfile> {
    PLATFORMS
        .iter()
        .filter(|profile| profile.delivery_path().is_deliverable())
}

/// Platforms whose delivery is not implemented in this build. The published
/// matrix lists them separately with their true status, so a reader sees the
/// full documented set without any pending row being counted as reachable.
pub fn pending_platforms() -> impl Iterator<Item = &'static PlatformProfile> {
    PENDING_PLATFORMS.iter()
}
