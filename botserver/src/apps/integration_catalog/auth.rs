use super::auth_steps::{
    API_KEY_STEPS, AWS_STEPS, BANKING_CONSENT_STEPS, BANKING_READ_STEPS, BASIC_STEPS,
    BLUESKY_STEPS, GOOGLE_BUSINESS_PROFILE_STEPS, GOOGLE_OAUTH2_STEPS, IMAP_STEPS, KEYLESS_STEPS, MICROSOFT_OAUTH2_STEPS,
    OAUTH2_STEPS, OPENAI_COMPATIBLE_STEPS, PLUGGY_CONSENT_STEPS, TOKEN_STEPS,
    TRELLO_KEY_TOKEN_STEPS, UNKNOWN_STEPS, UNSUPPORTED_STEPS, ZENDESK_TOKEN_STEPS,
    SENDPULSE_STEPS,
};
use super::types::{AuthField, AuthMethod, AuthProfile, InputType};

/// Shared field constructor; `auth_channels` reuses it for the channel and
/// carrier credential sets (#3235).
pub(super) const fn field(
    key: &'static str,
    label: &'static str,
    input_type: InputType,
    secret: bool,
    required: bool,
    placeholder: &'static str,
) -> AuthField {
    AuthField {
        key,
        label,
        input_type,
        secret,
        required,
        placeholder,
    }
}

const OAUTH_FIELDS: &[AuthField] = &[
    field("client_id", "Client ID", InputType::Text, false, false, "Managed OAuth app or client ID"),
    field("client_secret", "Client Secret", InputType::Password, true, false, "Stored in the secrets vault"),
];

const API_KEY_FIELDS: &[AuthField] = &[
    field("api_key", "API Key", InputType::Password, true, true, "Stored in the secrets vault"),
];

const TOKEN_FIELDS: &[AuthField] = &[
    field("token", "Access Token", InputType::Password, true, true, "Stored in the secrets vault"),
];

const BLUESKY_FIELDS: &[AuthField] = &[
    field(
        "identifier",
        "Handle or identifier",
        InputType::Text,
        false,
        true,
        "alice.bsky.social",
    ),
    field(
        "app_password",
        "App password",
        InputType::Password,
        true,
        true,
        "Stored in the secrets vault",
    ),
];

const BANKING_TOKEN_FIELD: AuthField = field(
    "token",
    "Read-Only Banking Token",
    InputType::Password,
    true,
    true,
    "Stored in the secrets vault",
);

const BANKING_CONSENT_FIELDS: &[AuthField] = &[
    field(
        "client_id",
        "Provider Application Client ID",
        InputType::Text,
        false,
        false,
        "Managed application or provider client ID",
    ),
    field(
        "client_secret",
        "Provider Application Secret",
        InputType::Password,
        true,
        false,
        "Stored in the secrets vault",
    ),
];

const PLUGGY_CONSENT_FIELDS: &[AuthField] = &[
    field(
        "client_id",
        "Pluggy Application Client ID",
        InputType::Text,
        true,
        true,
        "Pluggy dashboard application client ID",
    ),
    field(
        "client_secret",
        "Pluggy Application Client Secret",
        InputType::Password,
        true,
        true,
        "Stored in the secrets vault",
    ),
    field(
        "environment",
        "Pluggy Environment",
        InputType::Text,
        false,
        false,
        "sandbox (production is pending verification)",
    ),
];

const ZENDESK_TOKEN_FIELDS: &[AuthField] = &[
    field(
        "subdomain",
        "Zendesk Subdomain",
        InputType::Text,
        false,
        true,
        "acme (from acme.zendesk.com)",
    ),
    field(
        "email",
        "Account Email",
        InputType::Text,
        false,
        true,
        "agent@company.com",
    ),
    field(
        "token",
        "API Token",
        InputType::Password,
        true,
        true,
        "Stored in the secrets vault",
    ),
];

const TRELLO_KEY_TOKEN_FIELDS: &[AuthField] = &[
    field(
        "key",
        "API Key",
        InputType::Password,
        true,
        true,
        "From trello.com/power-ups/admin",
    ),
    field(
        "token",
        "Member Token",
        InputType::Password,
        true,
        true,
        "Generated next to the API key",
    ),
];

const BASIC_FIELDS: &[AuthField] = &[
    field(
        "username",
        "Username",
        InputType::Text,
        false,
        true,
        "Account or API username",
    ),
    field(
        "password",
        "Password or API Secret",
        InputType::Password,
        true,
        true,
        "Stored in the secrets vault",
    ),
];

const IMAP_FIELDS: &[AuthField] = &[
    field(
        "host",
        "IMAP Host",
        InputType::Text,
        false,
        true,
        "imap.example.com",
    ),
    field("port", "IMAP Port", InputType::Number, false, true, "993"),
    field(
        "username",
        "Mailbox Username",
        InputType::Text,
        false,
        true,
        "user@example.com",
    ),
    field(
        "password",
        "Password, App Password, or Token",
        InputType::Password,
        true,
        true,
        "Stored in the secrets vault",
    ),
];

const AWS_FIELDS: &[AuthField] = &[
    field(
        "access_key_id",
        "Access Key ID",
        InputType::Password,
        true,
        true,
        "Stored in the secrets vault",
    ),
    field(
        "secret_access_key",
        "Secret Access Key",
        InputType::Password,
        true,
        true,
        "Stored in the secrets vault",
    ),
    field(
        "session_token",
        "Session Token",
        InputType::Password,
        true,
        false,
        "Optional temporary STS token",
    ),
    field(
        "region",
        "Region",
        InputType::Text,
        false,
        false,
        "us-east-1",
    ),
];

pub(crate) static OAUTH2: AuthProfile = AuthProfile {
    method: AuthMethod::OAuth2,
    fields: OAUTH_FIELDS,
    instructions: "Authorize through the provider OAuth 2.0 consent flow. OAuth credentials are stored only in the secrets vault.",
    setup_steps: OAUTH2_STEPS,
    least_privilege: "Request only scopes required by enabled actions and prefer short-lived, refreshable grants.",
};

const SENDPULSE_FIELDS: &[AuthField] = &[
    field("client_id", "Client ID", InputType::Text, false, true, "SendPulse account API client ID"),
    field("client_secret", "Client Secret", InputType::Password, true, true, "Stored in the secrets vault"),
];

pub(crate) static SENDPULSE_OAUTH2: AuthProfile = AuthProfile {
    method: AuthMethod::OAuth2,
    fields: SENDPULSE_FIELDS,
    instructions: "Connect with SendPulse OAuth 2.0 client credentials from Settings > API. Client credentials stay in the secrets vault and are exchanged for a short-lived access token only when an action runs.",
    setup_steps: SENDPULSE_STEPS,
    least_privilege: "Use a dedicated SendPulse account/client and keep only the email, message and domain actions you need; messages.send and domains.delete require approval and tokens are never exposed to the LLM.",
};

pub(crate) static GOOGLE_OAUTH2: AuthProfile = AuthProfile {
    method: AuthMethod::OAuth2,
    fields: OAUTH_FIELDS,
    instructions: "Use Google OAuth 2.0 and grant access through the Google consent screen. Tokens remain outside LLM context.",
    setup_steps: GOOGLE_OAUTH2_STEPS,
    least_privilege: "Select the narrowest Google API scopes needed by enabled actions; avoid broad Workspace scopes.",
};

pub(crate) static GOOGLE_BUSINESS_PROFILE_OAUTH2: AuthProfile = AuthProfile {
    method: AuthMethod::OAuth2,
    fields: OAUTH_FIELDS,
    instructions: "Authorize through Google OAuth 2.0 with the dedicated Business Profile scope. Tokens stay in the secrets vault and are never shared with Gmail, Drive or Calendar connections.",
    setup_steps: GOOGLE_BUSINESS_PROFILE_STEPS,
    least_privilege: "Request only https://www.googleapis.com/auth/business.manage and select a single Business Profile account and location per connection.",
};

pub(crate) static MICROSOFT_OAUTH2: AuthProfile = AuthProfile {
    method: AuthMethod::OAuth2,
    fields: OAUTH_FIELDS,
    instructions: "Use Microsoft identity platform OAuth 2.0 for Microsoft Graph. Tokens remain in the secrets vault.",
    setup_steps: MICROSOFT_OAUTH2_STEPS,
    least_privilege: "Prefer delegated permissions and the narrowest Graph scopes required by enabled actions.",
};


/// No credentials required (e.g. free-tier gateway models with no auth).
pub(crate) static KEYLESS: AuthProfile = AuthProfile {
    method: AuthMethod::ApiKey,
    fields: &[],
    instructions: "This provider requires no API key — free gateway models are used as-is.",
    setup_steps: KEYLESS_STEPS,
    least_privilege: "No credentials are collected or stored for this provider.",
};

pub(crate) static API_KEY: AuthProfile = AuthProfile {
    method: AuthMethod::ApiKey,
    fields: API_KEY_FIELDS,
    instructions: "Create a provider API key and store it in the secrets vault. The key is never included in LLM context.",
    setup_steps: API_KEY_STEPS,
    least_privilege: "Use a dedicated restricted key and disable unused products, resources, and write permissions.",
};

pub(crate) static BLUESKY: AuthProfile = AuthProfile {
    method: AuthMethod::Protocol,
    fields: BLUESKY_FIELDS,
    instructions: "Connect with your Bluesky handle and a dedicated app password. Both values are stored in the secrets vault; sessions use AT Protocol createSession and never expose the password to the language model.",
    setup_steps: BLUESKY_STEPS,
    least_privilege: "Use a dedicated app password and revoke it in Bluesky settings when access changes; media uploads use short-lived AT Protocol service tokens.",
};

pub(crate) static TOKEN: AuthProfile = AuthProfile {
    method: AuthMethod::Token,
    fields: TOKEN_FIELDS,
    instructions: "Create a dedicated access token and store it in the secrets vault. Tokens are never exposed to the LLM.",
    setup_steps: TOKEN_STEPS,
    least_privilege: "Grant only scopes needed by enabled actions and use an expiry when the provider supports one.",
};

pub(crate) static ZENDESK_TOKEN: AuthProfile = AuthProfile {
    method: AuthMethod::Token,
    fields: ZENDESK_TOKEN_FIELDS,
    instructions: "In Zendesk Admin Center create an API token, then provide your tenant subdomain, account email and the token. All three are required for Basic {email}/token authentication over TLS.",
    setup_steps: ZENDESK_TOKEN_STEPS,
    least_privilege: "Use a dedicated agent account whose role covers only ticket operations enabled here.",
};

pub(crate) static TRELLO_KEY_TOKEN: AuthProfile = AuthProfile {
    method: AuthMethod::ApiKey,
    fields: TRELLO_KEY_TOKEN_FIELDS,
    instructions: "Create a Power-Up (or use your developer API key) on trello.com and generate a member token for it. Both the key and the token are stored in the secrets vault.",
    setup_steps: TRELLO_KEY_TOKEN_STEPS,
    least_privilege: "Scope the token to read or write only the boards used by the enabled actions.",
};

pub(crate) static BANKING_READ_TOKEN: AuthProfile = AuthProfile {
    method: AuthMethod::Token,
    fields: &[BANKING_TOKEN_FIELD],
    instructions: "Store a dedicated read-only banking feed token. Online banking usernames or passwords are never collected by the suite; statement and transaction reads use the provider's read-only API only.",
    setup_steps: BANKING_READ_STEPS,
    least_privilege: "Allow account, balance, statement and transaction reads for the selected accounts only. Never grant transfers, payment initiation, Pix sending or profile writes.",
};

pub(crate) static BANKING_CONSENT: AuthProfile = AuthProfile {
    method: AuthMethod::OAuth2,
    fields: &BANKING_CONSENT_FIELDS,
    instructions: "Authorization happens on the provider's hosted consent screen. The bank or authorized provider handles sign-in; General Bots never asks for online banking passwords and stores only the read-only grant tokens in the server-side vault.",
    setup_steps: BANKING_CONSENT_STEPS,
    least_privilege: "Request account, balance and transaction read access for selected accounts only. Never request payment initiation, transfers, mandates or credential sharing.",
};

pub(crate) static PLUGGY_CONSENT: AuthProfile = AuthProfile {
    method: AuthMethod::OAuth2,
    fields: &PLUGGY_CONSENT_FIELDS,
    instructions: "Connect a Pluggy application created in the Pluggy dashboard. Credentials stay in the server-side vault and are exchanged only for short-lived read-only API keys; General Bots never asks for online banking passwords.",
    setup_steps: PLUGGY_CONSENT_STEPS,
    least_privilege: "Request account, balance and transaction read access for selected Brazilian business accounts only. Never request payment initiation, transfers, Pix sending or credential sharing.",
};

pub(crate) static BASIC: AuthProfile = AuthProfile {
    method: AuthMethod::Basic,
    fields: BASIC_FIELDS,
    instructions: "Use dedicated API credentials over TLS. Secrets are stored in the vault and excluded from LLM context.",
    setup_steps: BASIC_STEPS,
    least_privilege: "Use a non-human integration account with only the permissions required by enabled actions.",
};

pub(crate) static IMAP: AuthProfile = AuthProfile {
    method: AuthMethod::Protocol,
    fields: IMAP_FIELDS,
    instructions: "Connect with IMAP over TLS. Prefer OAuth or an app password when the mail provider supports it.",
    setup_steps: IMAP_STEPS,
    least_privilege: "Use a dedicated mailbox or read-only mailbox grant unless message mutation is explicitly enabled.",
};

pub(crate) static AWS: AuthProfile = AuthProfile {
    method: AuthMethod::AccessKey,
    fields: AWS_FIELDS,
    instructions: "Prefer workload identity or an assumed STS role. Use an IAM user only when workload identity or an STS role is unavailable. Attach a minimum custom IAM policy; never use root or AdministratorAccess. Credentials stay in the secrets vault and never enter LLM context.",
    setup_steps: AWS_STEPS,
    least_privilege: "Scope the custom IAM policy to the exact actions and resource ARNs required. Use temporary STS credentials whenever possible and rotate long-lived keys.",
};

pub(crate) static UNKNOWN: AuthProfile = AuthProfile {
    method: AuthMethod::Unknown,
    fields: &[],
    instructions: "Authentication must be verified against current official provider documentation before implementation.",
    setup_steps: UNKNOWN_STEPS,
    least_privilege: "Do not collect credentials until the supported authentication method and minimum scopes are confirmed.",
};

pub(crate) static UNSUPPORTED: AuthProfile = AuthProfile {
    method: AuthMethod::Unsupported,
    fields: &[],
    instructions:
        "No supported official public API authentication flow is available for this catalog entry.",
    setup_steps: UNSUPPORTED_STEPS,
    least_privilege: "Do not request or store credentials for unsupported providers.",
};

const OPENAI_COMPATIBLE_FIELDS: &[AuthField] = &[
    field(
        "endpoint",
        "Endpoint URL",
        InputType::Text,
        false,
        true,
        "https://api.example.com/v1/chat/completions",
    ),
    field("model", "Model", InputType::Text, false, true, "model-name"),
    field(
        "api_key",
        "API Key",
        InputType::Password,
        true,
        false,
        "Stored in the secrets vault (optional for keyless endpoints)",
    ),
];

pub(crate) static OPENAI_COMPATIBLE: AuthProfile = AuthProfile {
    method: AuthMethod::ApiKey,
    fields: OPENAI_COMPATIBLE_FIELDS,
    instructions: "Configure any OpenAI-compatible chat-completions endpoint (base URL + model) and store its API key in the secrets vault.",
    setup_steps: OPENAI_COMPATIBLE_STEPS,
    least_privilege: "Use a dedicated restricted key and the narrowest endpoint access required.",
};

// The channel and carrier profiles live in their own file (#3235); re-exported
// so every provider seed keeps importing `super::super::auth::{...}`.
pub(crate) use super::auth_channels::{
    DISCORD, INSTAGRAM_OAUTH2, LINKEDIN_ORGANIC, MS_TEAMS, MESSAGEBIRD, TELEGRAM, TWILIO, VONAGE,
    WEATHER, WHATSAPP,
};
pub(crate) use super::auth_reddit::REDDIT;
pub(crate) use super::auth_mastodon::MASTODON;
pub(crate) use super::auth_threads::THREADS_OAUTH2;
