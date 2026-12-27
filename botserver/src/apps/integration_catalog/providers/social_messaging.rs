use super::super::actions::{
    ANALYTICS_ACTIONS, CALENDAR_ACTIONS, CONTENT_ACTIONS, LINKEDIN_ORGANIC_ACTIONS,
    LOCAL_POSTS_ACTIONS, MARKETING_ACTIONS, MESSAGING_ACTIONS, SOCIAL_ACTIONS,
};
use super::super::auth::{
    API_KEY, BLUESKY, DISCORD, GOOGLE_BUSINESS_PROFILE_OAUTH2, GOOGLE_OAUTH2, INSTAGRAM_OAUTH2,
    LINKEDIN_ORGANIC, MASTODON, OAUTH2, REDDIT, TELEGRAM, THREADS_OAUTH2, TOKEN, UNKNOWN,
    UNSUPPORTED, WHATSAPP,
};
use super::super::types::{Category, Priority, ProviderSeed, Strategy};
use super::{provider, ProviderSpec};

pub(super) const PROVIDERS: &[ProviderSeed] = &[
    // #1424/#1427 — Telegram and WhatsApp are live channel adapters
    // (`bottelegram`/`botwhatsapp`): the seeds give them the same vault-backed
    // credential setter as every other provider (Sources UI + chat), so the
    // channel secrets (bot token, webhook secret, access token, verify
    // token, phone number id) are settable without config.csv.
    // #4582 — Telegram is also a broadcast publishing destination through
    // `botchannels::telegram` + `botintegrations::providers::telegram`, with
    // the selected channel/group `chat_id` in connection configuration.
    provider(
        "telegram",
        "Telegram",
        ProviderSpec {
            category: Category::SocialMessaging,
            strategy: Strategy::Integrate,
            planned: false,
            priority: Priority::Must,
            module: Some("bottelegram"),
            official_docs: Some("https://core.telegram.org/bots/api"),
            auth: &TELEGRAM,
            actions: MESSAGING_ACTIONS,
        },
    ),
    provider(
        "whatsapp",
        "WhatsApp Business",
        ProviderSpec {
            category: Category::SocialMessaging,
            strategy: Strategy::Integrate,
            planned: false,
            priority: Priority::Must,
            module: Some("botwhatsapp"),
            official_docs: Some("https://developers.facebook.com/docs/whatsapp/cloud-api"),
            auth: &WHATSAPP,
            actions: MESSAGING_ACTIONS,
        },
    ),
    // Instagram is a live adapter (`botintegrations::providers::instagram`),
    // so the seed flips llm_available while `action_is_implemented` keeps the
    // per-action truth in sync with the registered adapter. The derived badge
    // is partial because the Graph API exposes no media search and no media
    // delete for Instagram, so only list/get/publish execute today.
    ProviderSeed {
        llm_available: true,
        ..provider(
            "instagram",
            "Instagram",
            ProviderSpec {
                category: Category::SocialMessaging,
                strategy: Strategy::Integrate,
                planned: false,
                priority: Priority::Must,
                module: Some("botinstagram"),
                official_docs: Some("https://developers.facebook.com/docs/instagram-platform"),
                auth: &INSTAGRAM_OAUTH2,
                actions: SOCIAL_ACTIONS,
            },
        )
    },
    provider(
        "facebook_pages",
        "Facebook Pages",
        ProviderSpec {
            category: Category::SocialMessaging,
            strategy: Strategy::Integrate,
            planned: false,
            priority: Priority::Must,
            module: Some("botsocial"),
            official_docs: Some("https://developers.facebook.com/docs/pages-api/"),
            auth: &OAUTH2,
            actions: SOCIAL_ACTIONS,
        },
    ),
    provider(
        "pinterest",
        "Pinterest",
        ProviderSpec {
            category: Category::SocialMessaging,
            strategy: Strategy::Integrate,
            planned: false,
            priority: Priority::Nice,
            module: None,
            official_docs: Some("https://developers.pinterest.com/docs/api/v5/"),
            auth: &OAUTH2,
            actions: SOCIAL_ACTIONS,
        },
    ),
    // #4588 — Reddit OAuth publishing destination: tokens stay in Vault,
    // subreddit selection is a non-secret target, text/link/image submit
    // through documented endpoints and video is rejected explicitly.
    provider(
        "reddit",
        "Reddit",
        ProviderSpec {
            category: Category::SocialMessaging,
            strategy: Strategy::Integrate,
            planned: false,
            priority: Priority::Nice,
            module: Some("botchannels"),
            official_docs: Some("https://www.reddit.com/dev/api/"),
            auth: &REDDIT,
            actions: SOCIAL_ACTIONS,
        },
    ),
    provider(
        "twitch",
        "Twitch",
        ProviderSpec {
            category: Category::SocialMessaging,
            strategy: Strategy::Integrate,
            planned: false,
            priority: Priority::Nice,
            module: None,
            official_docs: Some("https://dev.twitch.tv/docs/api/"),
            auth: &OAUTH2,
            actions: SOCIAL_ACTIONS,
        },
    ),
    // #4583 — Google Business Profile is a local post destination with its
    // own business.manage OAuth scope, account/location selection and local
    // post adapter.
    provider(
        "google_business_profile",
        "Google Business Profile",
        ProviderSpec {
            category: Category::SocialMessaging,
            strategy: Strategy::Integrate,
            planned: false,
            priority: Priority::Must,
            module: Some("botintegrations"),
            official_docs: Some("https://developers.google.com/my-business/reference/rest"),
            auth: &GOOGLE_BUSINESS_PROFILE_OAUTH2,
            actions: LOCAL_POSTS_ACTIONS,
        },
    ),
    // #4589 — Discord is a publishing destination backed by the existing
    // botchannels Discord sender and Vault-stored webhook/bot credentials.
    provider(
        "discord",
        "Discord",
        ProviderSpec {
            category: Category::SocialMessaging,
            strategy: Strategy::Integrate,
            planned: false,
            priority: Priority::Must,
            module: Some("botchannels"),
            official_docs: Some("https://discord.com/developers/docs/intro"),
            auth: &DISCORD,
            actions: MESSAGING_ACTIONS,
        },
    ),
    // #4579 — Threads is an organic publishing destination through the Meta
    // Threads OAuth app, resolving the connected user id and reusing the
    // botchannels container create/status-poll/publish flow.
    provider(
        "threads",
        "Threads",
        ProviderSpec {
            category: Category::SocialMessaging,
            strategy: Strategy::Integrate,
            planned: false,
            priority: Priority::Must,
            module: Some("botchannels"),
            official_docs: Some("https://developers.facebook.com/docs/threads"),
            auth: &THREADS_OAUTH2,
            actions: SOCIAL_ACTIONS,
        },
    ),
    provider(
        "bluesky",
        "Bluesky",
        ProviderSpec {
            category: Category::SocialMessaging,
            strategy: Strategy::Integrate,
            planned: false,
            priority: Priority::Nice,
            module: None,
            official_docs: Some("https://docs.bsky.app/docs/api/at-protocol-xrpc-api"),
            auth: &BLUESKY,
            actions: SOCIAL_ACTIONS,
        },
    ),
    provider(
        "mastodon",
        "Mastodon",
        ProviderSpec {
            category: Category::SocialMessaging,
            strategy: Strategy::Integrate,
            planned: false,
            priority: Priority::Nice,
            module: Some("botintegrations"),
            official_docs: Some("https://docs.joinmastodon.org/api/"),
            auth: &MASTODON,
            actions: SOCIAL_ACTIONS,
        },
    ),
    provider(
        "signal",
        "Signal",
        ProviderSpec {
            category: Category::SocialMessaging,
            strategy: Strategy::Verify,
            planned: false,
            priority: Priority::Nice,
            module: None,
            official_docs: Some("https://signal.org/docs/"),
            auth: &UNSUPPORTED,
            actions: MESSAGING_ACTIONS,
        },
    ),
    provider(
        "youtube_analytics",
        "YouTube Analytics",
        ProviderSpec {
            category: Category::SocialMessaging,
            strategy: Strategy::Integrate,
            planned: false,
            priority: Priority::Nice,
            module: None,
            official_docs: Some("https://developers.google.com/youtube/analytics"),
            auth: &GOOGLE_OAUTH2,
            actions: ANALYTICS_ACTIONS,
        },
    ),
    provider(
        "linkedin_ads",
        "LinkedIn Ads",
        ProviderSpec {
            category: Category::SocialMessaging,
            strategy: Strategy::Integrate,
            planned: false,
            priority: Priority::Nice,
            module: None,
            official_docs: Some("https://learn.microsoft.com/linkedin/marketing/"),
            auth: &OAUTH2,
            actions: MARKETING_ACTIONS,
        },
    ),
    // #4578 — LinkedIn Organic is separate from the ads-only LinkedIn Ads
    // connector: member/page author discovery plus text/image/video posts via
    // the versioned /rest/posts and initializeUpload APIs.
    provider(
        "linkedin_organic",
        "LinkedIn Organic",
        ProviderSpec {
            category: Category::SocialMessaging,
            strategy: Strategy::Integrate,
            planned: false,
            priority: Priority::Nice,
            module: Some("botintegrations"),
            official_docs: Some(
                "https://learn.microsoft.com/linkedin/consumer/integrations/self-serve/share-on-linkedin",
            ),
            auth: &LINKEDIN_ORGANIC,
            actions: LINKEDIN_ORGANIC_ACTIONS,
        },
    ),
    provider(
        "luma",
        "Luma",
        ProviderSpec {
            category: Category::SocialMessaging,
            strategy: Strategy::Integrate,
            planned: false,
            priority: Priority::Nice,
            module: None,
            official_docs: Some("https://docs.luma.com/reference/getting-started-with-your-api"),
            auth: &API_KEY,
            actions: CALENDAR_ACTIONS,
        },
    ),
    provider(
        "blogger",
        "Blogger",
        ProviderSpec {
            category: Category::SocialMessaging,
            strategy: Strategy::Integrate,
            planned: false,
            priority: Priority::Nice,
            module: None,
            official_docs: Some("https://developers.google.com/blogger/docs/3.0/getting_started"),
            auth: &GOOGLE_OAUTH2,
            actions: CONTENT_ACTIONS,
        },
    ),
    provider(
        "beehiiv",
        "Beehiiv",
        ProviderSpec {
            category: Category::SocialMessaging,
            strategy: Strategy::Integrate,
            planned: false,
            priority: Priority::Nice,
            module: None,
            official_docs: Some("https://developers.beehiiv.com/api-reference"),
            auth: &API_KEY,
            actions: CONTENT_ACTIONS,
        },
    ),
    provider(
        "moltbook",
        "Moltbook",
        ProviderSpec {
            category: Category::SocialMessaging,
            strategy: Strategy::Verify,
            planned: false,
            priority: Priority::Nice,
            module: None,
            official_docs: Some("https://www.moltbook.com/developers"),
            auth: &UNKNOWN,
            actions: CONTENT_ACTIONS,
        },
    ),
];
