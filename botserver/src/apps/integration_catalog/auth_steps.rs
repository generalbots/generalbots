//! Numbered credential setup guides shared by the catalog auth profiles.
//!
//! #1854: every provider must explain, step by step, where to create the
//! credential it needs. The steps live here instead of inside `auth.rs` so
//! that file stays under the repository's size limit and the same guide is
//! reused by every provider that shares an auth method.

pub(crate) const OAUTH2_STEPS: &[&str] = &[
    "Open the vendor's developer console and create an OAuth 2.0 app, or use the managed app when the vendor offers one.",
    "Add this workspace's callback URL to the app's allowed redirect URIs.",
    "Copy the client ID and client secret into the fields above, then start the authorization flow and approve the requested scopes.",
    "Review the granted scopes after connecting; revoke and reconnect if broader access than needed was approved.",
];

pub(crate) const GOOGLE_OAUTH2_STEPS: &[&str] = &[
    "In Google Cloud Console create or select a project and enable the API for this provider.",
    "Configure the OAuth consent screen and create an OAuth 2.0 Client ID of type Web application.",
    "Add this workspace's callback URL to the authorized redirect URIs, then paste the client ID and secret here.",
    "Authorize with the Google account that owns the data, granting only the scopes required by the actions you enable.",
];

pub(crate) const GOOGLE_BUSINESS_PROFILE_STEPS: &[&str] = &[
    "In Google Cloud Console create or select a project, enable the Business Profile APIs (Account Management, Business Information and Local Posts), and configure the OAuth consent screen.",
    "Create an OAuth 2.0 Client ID of type Web application and add this workspace's callback URL.",
    "Paste the client ID and secret in App configuration, then authorize with a Google account that manages the Business Profile locations.",
    "The connection requests only https://www.googleapis.com/auth/business.manage; after connecting, select the account and location in the Integrations picker.",
];

pub(crate) const REDDIT_STEPS: &[&str] = &[
    "Create a Reddit app at reddit.com/prefs/apps (web or script app), add this workspace's callback URL and note the client id and secret.",
    "Paste the client id and secret in App configuration, then Authorize Reddit and approve identity, read, submit and mysubreddits only.",
    "The permanent refresh token and access token stay in the secrets vault; every request sends a descriptive User-Agent.",
    "After connecting, select a subreddit from the subscribed subreddits picker. Image posts are validated for size and type; video is rejected as unsupported by the official Reddit API.",
];

pub(crate) const MICROSOFT_OAUTH2_STEPS: &[&str] = &[
    "In the Microsoft Entra admin center open App registrations and create (or select) an application.",
    "Add a Web redirect URI for this workspace's callback URL under Authentication.",
    "Create a client secret, then paste the application (client) ID and secret here.",
    "Under API permissions add the delegated Microsoft Graph scopes needed by the enabled actions and grant consent for the tenant.",
];

pub(crate) const INSTAGRAM_OAUTH2_STEPS: &[&str] = &[
    "Create a Meta app at developers.facebook.com and add the Instagram Graph API product.",
    "Link a Business or Creator Instagram account to a Facebook Page and grant the app access to that Page.",
    "Add this workspace's callback URL, then paste the Meta app ID and secret here and authorize the Page.",
    "Request only instagram_basic, instagram_content_publish, pages_show_list and pages_read_engagement.",
];

pub(crate) const THREADS_STEPS: &[&str] = &[
    "Create a Meta app at developers.facebook.com, add the Threads API use case and register this workspace's callback URL.",
    "Paste the Meta app ID and secret in App configuration, then authorize with the Threads account to publish from.",
    "Grant only threads_basic and threads_content_publish; the resolved Threads user id and username stay in non-secret configuration while the token stays in the secrets vault.",
    "Use the long-lived token until it expires, refresh it before expiry, and disconnect or revoke access in Threads settings when access changes.",
];

pub(crate) const API_KEY_STEPS: &[&str] = &[
    "Open the credential page with the Get credentials button above and sign in to the workspace that owns this integration.",
    "Create a dedicated API key with the narrowest scope required by the actions you enable.",
    "Paste the key here; it is stored in the secrets vault and is never sent to the language model.",
    "Record the key's expiry and rotation policy, then rotate it before it expires.",
];

pub(crate) const KEYLESS_STEPS: &[&str] = &[
    "No API key is required: this provider is served through a free gateway.",
    "Select the provider and save the connection; requests use the shared free-tier endpoint.",
    "If the free tier is rate limited, create a paid key from the vendor's documentation page and switch to that provider.",
];

pub(crate) const BLUESKY_STEPS: &[&str] = &[
    "Sign in to Bluesky, open Settings then App Passwords, and create a dedicated app password for this workspace.",
    "Enter the full handle (for example alice.bsky.social) as the identifier so AT Protocol sessions resolve the correct repository.",
    "Paste the app password here; both the handle and app password are stored in the secrets vault and never in bot configuration.",
    "Revoke the app password in Bluesky settings if it leaks; media publishing uses the same session plus short-lived video service tokens.",
];

pub(crate) const DISCORD_STEPS: &[&str] = &[
    "Create a webhook for the target Discord text or announcement channel (Channel settings then Integrations then Webhooks), or create a bot in the Discord Developer Portal.",
    "For bot publishing, invite the bot to the server with View Channels, Send Messages and Attach Files, then copy the guild and channel IDs.",
    "Paste either the webhook URL or the bot token here; both are stored only in the secrets vault and are never written to bot configuration.",
    "After connecting, select an authorized guild and channel in the Integrations picker; rotate the credential when access changes.",
];

pub(crate) const MASTODON_STEPS: &[&str] = &[
    "Sign in to your Mastodon instance, open Preferences then Development, and create a new application for this workspace.",
    "Grant only read:accounts, read:statuses, write:media and write:statuses, then submit and copy the generated access token.",
    "Paste the instance base URL (a public HTTPS origin such as https://mastodon.example) and the access token here; the token stays in the secrets vault and is bound to that host.",
    "Test the connection to verify the authenticated account, then rotate the token or disconnect and reconnect when access changes.",
];

pub(crate) const LINKEDIN_ORGANIC_STEPS: &[&str] = &[
    "Create a LinkedIn app in the LinkedIn Developer Portal with the Community Management API and Share on LinkedIn products, then add this workspace's callback URL.",
    "Authorize with scopes openid, profile, email, w_member_social, r_organization_social, w_organization_social and r_organization_admin as needed for member or page publishing.",
    "Paste the OAuth 2.0 access token (and optional refresh token) here; tokens stay in the secrets vault and are never written to bot configuration.",
    "Optionally enter a member id and/or organization id as non-secret target selectors, then use authors.list to confirm the member or page before publishing.",
];

pub(crate) const TOKEN_STEPS: &[&str] = &[
    "Open the credential page with the Get credentials button above and sign in to the account that owns this integration.",
    "Create a dedicated access token with only the scopes required by the enabled actions.",
    "Set an expiry when the vendor supports one, then paste the token here; it is stored in the secrets vault.",
    "Rotate the token before it expires and revoke it immediately if it leaks.",
];

pub(crate) const BANKING_READ_STEPS: &[&str] = &[
    "Open the vendor credential page and create a token restricted to read-only account, balance and statement access.",
    "Confirm the token profile or region can read statements; balance-only access reports missing permission instead of inventing history.",
    "Select the profile and balance IDs to import, then paste the token here; it is stored in the secrets vault and never shown again.",
    "Never enable transfer, payment or profile-write permissions on a bank-feed credential; rotate or revoke the token from the provider when access changes.",
];

pub(crate) const BANKING_CONSENT_STEPS: &[&str] = &[
    "Open the provider console and create or select an application with the banking data product enabled for your workspace and environment.",
    "Add this workspace's callback URL to the provider's allowed redirect URIs and keep the environment (sandbox or live) explicit.",
    "Start hosted consent from the provider detail; the bank approves sign-in and the selected accounts on its own screen.",
    "Select only the business accounts to share, grant read-only account, balance and transaction access, and never request payment initiation or transfers.",
];

pub(crate) const PLUGGY_CONSENT_STEPS: &[&str] = &[
    "In the Pluggy dashboard create or select an application and copy its client ID and client secret from the Pluggy API credentials page.",
    "Use the sandbox environment for the pilot; production stays disabled until the contracted Pluggy permissions are confirmed for the workspace.",
    "Enter the client ID and secret here; they are stored only in the secrets vault and exchanged for short-lived read-only API keys.",
    "Discover eligible Brazilian business institutions, complete the provider-managed approval for selected business accounts, and never enable transfers, payments or Pix initiation.",
];

pub(crate) const BASIC_STEPS: &[&str] = &[
    "Open the credential page with the Get credentials button above, then create a dedicated integration or API user.",
    "Grant that user only the permissions required by the enabled actions.",
    "Enter the username and password or API secret here; the credentials stay in the secrets vault.",
];

pub(crate) const IMAP_STEPS: &[&str] = &[
    "Confirm the mail provider's IMAP host and port (993 with TLS) from its help pages.",
    "Enable IMAP access and create an app password or OAuth credential for this mailbox.",
    "Enter the host, port and mailbox username, then paste the password or token here.",
    "Prefer a dedicated or read-only mailbox unless message mutation is explicitly enabled.",
];

pub(crate) const AWS_STEPS: &[&str] = &[
    "Prefer workload identity or an assumed STS role. Use an IAM user only when workload identity or an STS role is unavailable.",
    "Create or select an IAM principal and attach a minimum custom IAM policy scoped to the exact actions and resource ARNs required.",
    "Never use root or AdministratorAccess. Generate an access key (and optional session token) only for that least-privilege principal.",
    "Paste the access key ID and secret access key here; credentials stay in the secrets vault and never enter LLM context.",
];

pub(crate) const TELEGRAM_STEPS: &[&str] = &[
    "Open Telegram, message @BotFather and run /newbot to create a dedicated bot.",
    "Copy the bot token that @BotFather returns and paste it here; it is stored in the secrets vault.",
    "Add the bot to the target channel or group (administrator with posting rights for channels), then select that chat in the Integrations picker.",
    "Optionally set a webhook secret so unsigned webhook deliveries are rejected; disable unused commands and inline keyboards before going live.",
];

pub(crate) const WHATSAPP_STEPS: &[&str] = &[
    "Create a Meta app at developers.facebook.com and add the WhatsApp Business product.",
    "Register a WhatsApp Business phone number and copy its Phone Number ID and WABA ID.",
    "Create a permanent System User access token scoped to that phone number and paste it here.",
    "Set a webhook verify token, subscribe the callback URL and enable only the webhook fields you need.",
    "WhatsApp Channels publishing is unsupported by the official WhatsApp Business Cloud API (verified 2026-12-27); this connection messages contacts and campaign list recipients, never Channel posts.",
];

pub(crate) const ZENDESK_TOKEN_STEPS: &[&str] = &[
    "In Zendesk Admin Center open Apps and integrations, then APIs, and create a Zendesk API token.",
    "Copy the tenant subdomain (acme from acme.zendesk.com) and the account email that owns the token.",
    "Paste the subdomain, email and token here; they are used for Basic {email}/token authentication over TLS.",
    "Use a dedicated agent account whose role covers only the ticket operations you enable.",
];

pub(crate) const TRELLO_KEY_TOKEN_STEPS: &[&str] = &[
    "Open trello.com/power-ups/admin, create or select a Power-Up and generate its API key.",
    "Use the token link next to the key to generate a member token for that key.",
    "Paste both the key and the token here; the token is scoped to the boards used by the enabled actions.",
];

pub(crate) const OPENAI_COMPATIBLE_STEPS: &[&str] = &[
    "Read your provider's API documentation for its chat-completions URL, model name and authentication scheme.",
    "Enter the full endpoint URL (ending in /v1/chat/completions) and the exact model identifier.",
    "Add the API key if the endpoint requires one; leave it empty for keyless local or self-hosted endpoints.",
    "Save the connection and send a test prompt to confirm the endpoint supports tool calling.",
];

pub(crate) const UNKNOWN_STEPS: &[&str] = &[
    "This catalog entry has no verified authentication flow yet.",
    "Read the vendor documentation link below before collecting any credentials.",
    "Do not paste secrets until the supported auth method and minimum scopes are confirmed.",
];

pub(crate) const UNSUPPORTED_STEPS: &[&str] = &[
    "The vendor does not publish a supported public API for this integration.",
    "Use the documentation link below to check whether an official API or partner program has become available.",
    "Do not collect or store credentials for this provider.",
];

pub(crate) const SENDPULSE_STEPS: &[&str] = &[
    "Open the SendPulse account Settings > API section and create or copy the OAuth 2.0 client ID and client secret.",
    "Save the client ID and secret as the app configuration or paste both into the manual credential form; they are stored only in the connection Vault.",
    "Connect the provider; the adapter exchanges the client credentials for a short-lived SendPulse access token at action time and never stores that token in chat or logs.",
    "Verify the sender domain or address in SendPulse before messages.send; rotate or revoke the client secret from SendPulse Settings > API when access changes.",
];
