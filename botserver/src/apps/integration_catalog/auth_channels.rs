//! Auth profiles for the messaging channels and carriers (#3235).
//!
//! Split from `auth.rs` so neither file passes the 450-line limit: `auth.rs`
//! keeps the shared profiles (OAuth, API key, token, basic, IMAP, AWS) and
//! this file holds the channel/carrier credential sets that `config.csv` used
//! to own — WhatsApp, Telegram, Instagram, Microsoft Teams, Twilio, Vonage,
//! MessageBird and the weather key.
//!
//! Every field here is rendered by the Integrations form and written to the
//! connection record: secret-shaped values go to the connection Vault entry,
//! the rest to the connection `configuration` object.

use super::auth::field;
use super::auth_steps::{
    API_KEY_STEPS, BASIC_STEPS, DISCORD_STEPS, INSTAGRAM_OAUTH2_STEPS, LINKEDIN_ORGANIC_STEPS,
    MICROSOFT_OAUTH2_STEPS, TELEGRAM_STEPS, WHATSAPP_STEPS,
};
use super::types::{AuthField, AuthMethod, AuthProfile, InputType};

pub(crate) static INSTAGRAM_OAUTH2: AuthProfile = AuthProfile {
    method: AuthMethod::OAuth2,
    fields: INSTAGRAM_FIELDS,
    instructions: "Authorize through the Meta app consent screen with Instagram Graph API permissions, or paste the access token that Meta issues. The connected Instagram account must be a Business or Creator account linked to a Facebook Page; Instagram personal accounts are not supported.",
    setup_steps: INSTAGRAM_OAUTH2_STEPS,
    least_privilege: "Request only instagram_basic, instagram_content_publish, pages_show_list and pages_read_engagement; prefer a dedicated Meta app per tenant over a shared app.",
};

/// #3235 — the Instagram access token, page id and account id (`config.csv`
/// used to carry them), plus the two webhook values the channel gate checks.
const INSTAGRAM_FIELDS: &[AuthField] = &[
    field(
        "access_token",
        "Access Token",
        InputType::Password,
        true,
        true,
        "Graph API token for the Page — stored in the secrets vault",
    ),
    field(
        "page_id",
        "Facebook Page ID",
        InputType::Text,
        false,
        true,
        "Page linked to the Instagram Business account",
    ),
    field(
        "account_id",
        "Instagram Account ID",
        InputType::Text,
        false,
        false,
        "Instagram Business account id (resolved from the Page when empty)",
    ),
    field(
        "app_secret",
        "App Secret",
        InputType::Password,
        true,
        false,
        "Signs every webhook delivery — stored in the secrets vault",
    ),
    field(
        "verify_token",
        "Webhook Verify Token",
        InputType::Password,
        true,
        false,
        "Webhook subscription verification token",
    ),
];

const TELEGRAM_FIELDS: &[AuthField] = &[
    field(
        "bot_token",
        "Bot Token",
        InputType::Password,
        true,
        true,
        "From @BotFather — stored in the secrets vault",
    ),
    field(
        "webhook_secret",
        "Webhook Secret",
        InputType::Password,
        true,
        false,
        "X-Telegram-Bot-Api-Secret-Token check for signed deliveries",
    ),
    field(
        "chat_id",
        "Chat ID",
        InputType::Text,
        false,
        false,
        "Target channel/group @username or numeric chat id",
    ),
];

/// #3235 — the six `whatsapp_*` keys `config.csv` used to hold are these six
/// catalog fields; the connection record is the only source the adapter reads.
const WHATSAPP_FIELDS: &[AuthField] = &[
    field(
        "api_key",
        "Access Token",
        InputType::Password,
        true,
        true,
        "Graph API access token — stored in the secrets vault",
    ),
    field(
        "verify_token",
        "Webhook Verify Token",
        InputType::Password,
        true,
        false,
        "Webhook subscription verification token",
    ),
    field(
        "phone_number_id",
        "Phone Number ID",
        InputType::Text,
        false,
        true,
        "WhatsApp Business phone number id",
    ),
    field(
        "business_account_id",
        "WABA ID",
        InputType::Text,
        false,
        false,
        "WhatsApp Business Account id",
    ),
    field(
        "api_url",
        "Graph API Base URL",
        InputType::Text,
        false,
        false,
        "https://graph.facebook.com/v21.0",
    ),
    field(
        "app_secret",
        "App Secret",
        InputType::Password,
        true,
        false,
        "Signs every webhook delivery — stored in the secrets vault",
    ),
];

pub(crate) static TELEGRAM: AuthProfile = AuthProfile {
    method: AuthMethod::Token,
    fields: TELEGRAM_FIELDS,
    instructions: "Create the bot via @BotFather and store the token in the secrets vault (Vault-only: the token is never written to bot configuration). Bot-token connections can discover channels and groups where the bot can post and publish text, photo and video through Integrations. When a webhook secret is configured, deliveries must carry Telegram's signature header, otherwise unsigned deliveries are rejected.",
    setup_steps: TELEGRAM_STEPS,
    least_privilege: "Use a dedicated bot token per tenant and grant posting rights only in the channels or groups where it publishes; disable unused channel bindings and inline keyboards.",
};

pub(crate) static WHATSAPP: AuthProfile = AuthProfile {
    method: AuthMethod::Token,
    fields: WHATSAPP_FIELDS,
    instructions: "Create a WhatsApp Business app in the Meta developer portal and store the access token in the secrets vault (Vault-only: the token is never written to config.csv). This connection uses the WhatsApp Business Cloud API for contact messaging and campaign broadcasts to phone numbers; WhatsApp Channels publishing is unsupported (verified 2026-12-27) and is not configured here.",
    setup_steps: WHATSAPP_STEPS,
    least_privilege: "Use a permanent System User token scoped to one phone number id; disable unused webhook fields and templates.",
};

/// #3235 — the five `teams-*` keys `config.csv` used to hold.
const MS_TEAMS_FIELDS: &[AuthField] = &[
    field(
        "app_id",
        "Microsoft App ID",
        InputType::Text,
        false,
        true,
        "Application (client) ID of the Azure Bot registration",
    ),
    field(
        "app_password",
        "App Client Secret",
        InputType::Password,
        true,
        true,
        "Client secret of the app registration — stored in the secrets vault",
    ),
    field(
        "tenant_id",
        "Tenant ID",
        InputType::Text,
        false,
        false,
        "Directory (tenant) id; empty means multi-tenant botframework.com",
    ),
    field(
        "bot_id",
        "Bot ID",
        InputType::Text,
        false,
        false,
        "Bot handle used in activity payloads (defaults to the app id)",
    ),
    field(
        "service_url",
        "Bot Service URL",
        InputType::Text,
        false,
        false,
        "https://smba.trafficmanager.net",
    ),
];

pub(crate) static MS_TEAMS: AuthProfile = AuthProfile {
    method: AuthMethod::Basic,
    fields: MS_TEAMS_FIELDS,
    instructions: "Register the bot in the Microsoft Entra admin center, then paste the application id and a client secret. The secret is stored in the connection vault and only exchanged for a short-lived Bot Framework token.",
    setup_steps: MICROSOFT_OAUTH2_STEPS,
    least_privilege: "Use a dedicated app registration with only the Bot Framework scope and disable unused channels.",
};

/// #3235 — the three `twilio-*` keys `config.csv` used to hold.
const TWILIO_FIELDS: &[AuthField] = &[
    field(
        "account_sid",
        "Account SID",
        InputType::Text,
        false,
        true,
        "AC… identifier from the Twilio console",
    ),
    field(
        "auth_token",
        "Auth Token",
        InputType::Password,
        true,
        true,
        "Signs every REST call — stored in the secrets vault",
    ),
    field(
        "from_number",
        "From Number",
        InputType::Text,
        false,
        true,
        "+15551234567",
    ),
];

pub(crate) static TWILIO: AuthProfile = AuthProfile {
    method: AuthMethod::Basic,
    fields: TWILIO_FIELDS,
    instructions: "Copy the Account SID, Auth Token and a verified sender number from the Twilio console. The auth token is stored in the connection vault and never enters LLM context.",
    setup_steps: BASIC_STEPS,
    least_privilege: "Use a restricted API key pair instead of the account auth token when the workspace only sends messages.",
};

/// #3235 — the three `vonage-*` keys `config.csv` used to hold.
const VONAGE_FIELDS: &[AuthField] = &[
    field(
        "api_key",
        "API Key",
        InputType::Password,
        true,
        true,
        "Stored in the secrets vault",
    ),
    field(
        "api_secret",
        "API Secret",
        InputType::Password,
        true,
        true,
        "Stored in the secrets vault",
    ),
    field(
        "from_number",
        "From Number",
        InputType::Text,
        false,
        true,
        "Sender id or number registered with Vonage",
    ),
];

pub(crate) static VONAGE: AuthProfile = AuthProfile {
    method: AuthMethod::Basic,
    fields: VONAGE_FIELDS,
    instructions: "Create an API key/secret pair in the Vonage dashboard and register the sender id you send from. Both values stay in the connection vault.",
    setup_steps: BASIC_STEPS,
    least_privilege: "Create a key pair used only by this workspace's SMS route.",
};

/// #3235 — the two `messagebird-*` keys `config.csv` used to hold.
const MESSAGEBIRD_FIELDS: &[AuthField] = &[
    field(
        "api_key",
        "API Key",
        InputType::Password,
        true,
        true,
        "Stored in the secrets vault",
    ),
    field(
        "originator",
        "Originator",
        InputType::Text,
        false,
        true,
        "Sender name or number (max 11 alphanumeric characters)",
    ),
];

pub(crate) static MESSAGEBIRD: AuthProfile = AuthProfile {
    method: AuthMethod::ApiKey,
    fields: MESSAGEBIRD_FIELDS,
    instructions: "Create a restricted access key in the MessageBird dashboard and set the originator the messages are sent from.",
    setup_steps: API_KEY_STEPS,
    least_privilege: "Restrict the key to the SMS product and the single originator this workspace uses.",
};

/// #3235 — the single `weather-api-key` `config.csv` used to hold.
const WEATHER_FIELDS: &[AuthField] = &[field(
    "api_key",
    "API Key",
    InputType::Password,
    true,
    true,
    "Stored in the secrets vault",
)];

pub(crate) static WEATHER: AuthProfile = AuthProfile {
    method: AuthMethod::ApiKey,
    fields: WEATHER_FIELDS,
    instructions: "Create a free API key at the weather provider and paste it here; the connection vault is the only place it is stored.",
    setup_steps: API_KEY_STEPS,
    least_privilege: "Use a key scoped to the current-conditions endpoint the WEATHER keyword calls.",
};

const DISCORD_FIELDS: &[AuthField] = &[
    field(
        "webhook_url",
        "Webhook URL",
        InputType::Password,
        true,
        false,
        "https://discord.com/api/webhooks/... — stored in the secrets vault",
    ),
    field(
        "bot_token",
        "Bot Token",
        InputType::Password,
        true,
        false,
        "Bot token from the Discord Developer Portal — stored in the secrets vault",
    ),
    field(
        "guild_id",
        "Guild ID",
        InputType::Text,
        false,
        false,
        "Discord server id used for channel discovery",
    ),
    field(
        "channel_id",
        "Channel ID",
        InputType::Text,
        false,
        false,
        "Text or announcement channel id",
    ),
];

pub(crate) static DISCORD: AuthProfile = AuthProfile {
    method: AuthMethod::Token,
    fields: DISCORD_FIELDS,
    instructions: "Connect Discord with either a channel webhook URL or a bot token. Bot-token connections can discover guilds and writable text/announcement channels in Integrations. Credentials are stored only in the secrets vault and never written to bot configuration.",
    setup_steps: DISCORD_STEPS,
    least_privilege: "Use a dedicated webhook for one channel or a least-privilege bot with View Channels, Send Messages and Attach Files only in the selected channel.",
};

const LINKEDIN_ORGANIC_FIELDS: &[AuthField] = &[
    field(
        "access_token",
        "OAuth Access Token",
        InputType::Password,
        true,
        true,
        "LinkedIn OAuth 2.0 token — stored in the secrets vault",
    ),
    field(
        "refresh_token",
        "Refresh Token",
        InputType::Password,
        true,
        false,
        "Optional refresh token — stored in the secrets vault",
    ),
    field(
        "member_id",
        "Member ID",
        InputType::Text,
        false,
        false,
        "LinkedIn member sub id or urn:li:person:... (optional default author)",
    ),
    field(
        "organization_id",
        "Organization Page ID",
        InputType::Text,
        false,
        false,
        "LinkedIn organization id or urn:li:organization:... (optional page author)",
    ),
    field(
        "author_type",
        "Default Author Type",
        InputType::Text,
        false,
        false,
        "member or organization (optional)",
    ),
];

pub(crate) static LINKEDIN_ORGANIC: AuthProfile = AuthProfile {
    method: AuthMethod::OAuth2,
    fields: LINKEDIN_ORGANIC_FIELDS,
    instructions: "Connect LinkedIn Organic with an OAuth 2.0 access token and optional member/organization author selectors. Publishing uses the versioned /rest/posts API and initializeUpload for member or page text, image and video posts; tokens stay in the secrets vault. This is separate from LinkedIn Ads.",
    setup_steps: LINKEDIN_ORGANIC_STEPS,
    least_privilege: "Request only openid/profile for author discovery plus w_member_social for member posts and r_organization_social/w_organization_social (with organization admin read) for page posts; never grant advertising scopes for organic publishing.",
};
