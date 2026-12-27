# Integrations 🟡 PREVIEW - Connector Platform

> **Connect external services**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/integrations-screen.svg" alt="Integrations Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Integrations is the connector platform of General Bots Suite. Browse available connectors, manage active integrations, create ETL jobs, and monitor data synchronization across all your connected services.

---

## Features

### Available Connectors

Browse and activate connectors for external services:

- **Catalog** — Browse all available connectors by category
- **Search** — Find connectors by name or service type
- **Details** — View connector documentation and requirements
- **Activate** — Enable a connector with your credentials

**Connector Categories:**

| Category | Examples |
|----------|----------|
| **CRM** | Salesforce, HubSpot, Dynamics 365 |
| **Communication** | Slack, Microsoft Teams, Twilio |
| **Email** | Gmail, Outlook, SendGrid |
| **Storage** | Google Drive, Dropbox, OneDrive, OtterIO |
| **Finance** | Stripe, PayPal, QuickBooks |
| **Marketing** | Mailchimp, Sendinblue, ActiveCampaign |
| **Databases** | PostgreSQL, MySQL, MongoDB |
| **Social** | Instagram, Facebook, Twitter |

Every catalog entry ships a vendor help link ("Open official documentation")
and a numbered credential setup guide that walks through where to create the
key or OAuth app, which scope to grant, where to paste it, and when to rotate
it. Providers that issue credentials also show a direct "Open credential page"
button that opens the exact vendor screen where the token, key or OAuth app is
created. The guide is read-only: secrets are submitted through the connect form
and stored in the vault, never shown back in the detail panel.

The connect form is offered for every provider the control plane actually wires
up: one with a live adapter, or one consumed by a channel or carrier module
(`botwhatsapp`, `botmsteams`, `botbasic_comms`). A provider with neither keeps
the read-only *Configuration requires adapter* badge, because asking for a
secret that nothing reads would be misleading
(`botui/ui/suite/integrations/modules/03_details_fields.js`,
`canStoreCredentials`). Storing a connection and serving it to the assistant are
separate questions: the WhatsApp, Microsoft Teams and SMS carrier seeds declare
no LLM action, yet their connection record is the only place the keys are read
from, so the same form is what stores them.

The same form is available without leaving the conversation. When the assistant
explains how to connect a provider it offers an `app://integrations?provider=…`
link, and the chat renders that provider's own fields as a card in the message,
next to the *Open in app* button. The card reads the same catalog entry
(`GET /api/apps/integrations/catalog/:provider`) and posts the same body to the
same route the app uses (`POST /api/bots/{bot_id}/integration-connections`,
resolved by `GET /api/apps/integrations/context`), so a provider with a
credential completes there and a provider without one links to its consent
screen. Secrets are typed into `type=password` inputs and go straight from the
browser to the control plane: they never enter the WebSocket frame, the stored
message, the prompt or a log, and the card reports the outcome in a live status
region.

### Brevo transactional email

Brevo (`brevo`) is a Developer-category connector authenticated with a single
API key stored in the Vault envelope and sent in the `api-key` header. The
connection test calls `GET /account` on the official API
(`https://api.brevo.com/v3`); connection creation, rotation and credential
checks reject credential-shaped fields in the non-secret configuration. The
five cataloged verbs are `brevo.messages.list`, `brevo.messages.get`,
`brevo.domains.list`, `brevo.messages.send` and `brevo.domains.delete`.
Message list pagination uses `limit` (1–100, default 50) and `offset` plus
optional recipient, message, template, date and sort filters; list and detail
outcomes are capped at 25 items and provider errors are returned as static
sentinels. `brevo.messages.send` requires `to`, `subject`, `body` and a
verified `sender` address and requires approval; `brevo.domains.delete`
requires approval and sends `DELETE /senders/domains/{domainName}`. Chat
mentions expose only the five safe action names and parameters — never the API
key or Vault path.

### Connect with OAuth

A packaged desktop ships a **managed public client** for Google and Microsoft,
so **Authorize Gmail/Drive/Outlook** works on a fresh install with no cloud
project of your own. The client is a public identifier, not a secret; the flow
uses PKCE and the exchanged token stays in the vault.

- **Desktop / loopback.** The sidecar listens on `127.0.0.1`, so the redirect
  URI is `http://127.0.0.1:<port>/api/integrations/oauth/<provider>/callback`
  — the plain-http loopback form providers accept for installed apps.
- **Self-hosted.** Register one app at the provider console, paste its client
  id under *App configuration* (no client secret is required with PKCE), and
  every user in that installation connects with their own account.
- **Precedence.** A client stored in the vault always wins over the managed
  one, so an operator can replace the shipped app without a rebuild.
- **Cancel and resume.** Dismissing the provider consent screen returns to the
  same catalog with nothing changed. Authorizing a provider that already has an
  active connection updates that grant instead of creating a second connection.

### Vault-owned credentials

Integration connections are consumers of Vault credentials, not owners. The
connect form loads the caller's visible Vault items from
`GET /api/vault/items?limit=200` and offers a **Credential source** selector:
pick an existing Vault credential (only items with `secret_present` and a
secret are offered) or create a new one from the inline provider fields. The
connection response exposes the canonical reference as `vault_ref`
(`vault_item:<uuid>`) and `vault_item_id`; the stored connection configuration
holds only the reference and non-secret settings, never plaintext credentials.

- **New credential.** The secret is written first through `botcoresecrets` to
  `gbo/credentials/<item_id>`, then a `vault_items` row is created and linked
  to the connection. If the connection insert fails, only that newly created
  item is rolled back; an existing Vault item is never deleted.
- **Existing credential.** The caller must own the Vault item, hold a share on
  it, or be an administrator. One Vault item can back more than one connection;
  connection rows reference the same item independently.
- **Revoke / delete.** `DELETE /api/bots/:bot_id/integration-connections/:connection_id`
  removes only the connection row and detaches the reference. The referenced
  `vault_items` row and its secret stay in Vault for reuse and rotation. A
  legacy per-connection secret is mapped to a `vault_items` row before its
  connection disappears so the secret also remains discoverable.
- **Rotation pickup.** Read paths resolve the connection reference to the
  Vault item's canonical path and version on every use, so rotating the Vault
  item or using the connection's **Rotate** action takes effect for every
  connected integration without recreating connections.
- **RBAC and audit.** Vault ownership and shares still gate use: a
  branch-shared connection falls back to its unset legacy path unless the
  caller owns the Vault item or has a share. Connection create/delete and
  Vault link/detach/access/rotate events are audited on both sides.
- **Vault item deletion.** Deleting a Vault item that is still referenced is
  refused with 409 `vault_item_in_use` and a `delete_denied` audit event. The
  Vault list and drawer show how many integration connections reference the
  item and warn before deletion.

Legacy per-connection secrets are migrated by
`botintegrations::credential_migration::import_legacy_credentials`: it produces
a dry-run report first, creates or links deterministic `vault_items` rows and
backfills `vault_ref` in connection configuration idempotently, and records
audit events. `rollback_legacy_import` detaches imported references and removes
only metadata rows created by the import, keeping the secret at its legacy
Vault KV path. The handler bodies live in
`botserver/crates/botintegrations/src/handlers_credential_migration.rs`; the
HTTP route registration is not yet mounted in `routes.rs`, so the migration
functions are exercised by offline tests until that shared route edit lands.

### Guided setup

Opening a provider shows a four-step setup pane: required permissions, target
location, credential test and first sync. The permission review is recorded as
an acknowledgement; the scopes themselves are not widened. The credential test
validates the stored envelope and is reported as *ready*, never as an import.

A dry run is a preview: it reports how many items the first import would touch
and writes nothing. After an import, the pane reports imported, skipped and
failed counts from the transfer job. A partial job keeps the successful items
and offers a retry that replays the same request; the import ledger skips what
was already written, so only unresolved items are attempted. A verified first
sync links to the destination view.

### Connected Services

Manage your active integrations:

- **Status** — Online, Offline, Error
- **Configuration** — Update credentials and settings
- **Disable** — Temporarily disable without deleting
- **Remove** — Disconnect and remove integration

Each connected row also offers **Sync**, which calls
`POST /api/bots/:bot_id/integration-connections/:connection_id/sync`. The
handler verifies that the stored Vault credential envelope and configuration
shape are still valid, records a `connection.synced` audit event and marks the
connection ready for its next sync; it does not import provider files. Import
progress remains in **Files** and **Jobs**.

### API keys, webhooks, connectors and ETL

Two tabs expose developer access and data-movement controls without leaving
Integrations:

- **API keys & webhooks** (`data-tab="access"`, `modules/13_access.js`).
  - API keys use `GET/POST /api/user/integrations/api-keys`,
    `POST /api/user/integrations/api-keys/:key_id/rotate` and
    `DELETE /api/user/integrations/api-keys/:key_id`. Tokens are generated with
    a `gb_` prefix, stored only as a SHA-256 hash through
    `botsettings::settings_credentials::hash_secret`, shown once at creation or
    rotation, and restricted to the `user` scope with an optional expiry clamped
    to 1–3650 days. Revoking sets `is_active = false` and `revoked_at`.
  - Webhooks use `GET/POST /api/user/integrations/webhooks`,
    `GET /api/user/integrations/webhooks/:webhook_id/deliveries` and
    `DELETE /api/user/integrations/webhooks/:webhook_id`. Endpoint URLs are
    validated by `botsettings::webhook_delivery::validate_webhook_url`; blank
    events become `["*"]`. The `whsec_` signing secret is written to Vault at
    the path from `botsettings::webhook_delivery::webhook_vault_path` and shown
    once. **Send test** calls the existing
    `POST /api/user/webhooks/:webhook_id/test` signed-delivery route, and the
    tab lists the latest 50 `webhook_deliveries` rows for the selected webhook.
- **ETL & connectors** (`data-tab="etl"`, `modules/14_etl.js`).
  - Connectors use `GET/POST /api/user/integrations/connectors`,
    `POST /api/user/integrations/connectors/:connector_id/test` and
    `POST /api/user/integrations/connectors/:connector_id/sync`. Rows are scoped
    by the resolved bot and branch; credential-like keys in `auth_config` are
    stripped recursively with `botintegrations::request::key_is_secretish`
    before storage. Test and sync record local outcomes on
    `connectors.last_test_at/last_test_status` and
    `last_sync_at/last_sync_status` without contacting a browser-supplied
    target.
  - ETL jobs use `GET/POST /api/user/integrations/etl`,
    `POST /api/user/integrations/etl/:job_id/run` and
    `DELETE /api/user/integrations/etl/:job_id`. Creation requires distinct
    source and destination connectors that both belong to the workspace and
    accepts an optional JSON object transform. **Run now** increments
    `run_count` and marks the job completed with zero delivered rows; no
    external transfer is claimed.
  - Connector and job requests accept `bot_id` in the JSON body (POST) or query
    string (GET/DELETE). `modules/14_etl.js` waits for
    `GET /api/apps/integrations/context` so the workspace bot id is attached.

The tabs can be deep-linked with `?tab=access` or `?tab=etl`
(`modules/04_events_a.js`). State-changing requests send the `csrf_token`
cookie value in `X-CSRF-Token`; `modules/01_state.js` falls back to the cookie
when `GBSecurity.getCsrfToken()` is unavailable.

#### Deterministic sample fixture

The header **Load sample data** button (`data-integrations-fixture`) and the
`?fixture=1` deep link call `POST /api/user/integrations/fixture` with an
optional `{ "bot_id": "..." }` body (`modules/15_fixture.js`). The endpoint
requires an administrator role claim or an admin `users`/`user_organizations`
row, and resolves the org/branch/bot/owner scope from the selected bot.

Seeded rows use UUID v5 ids derived from that scope and stable keys, with
`ON CONFLICT (id) DO NOTHING`, so reruns are idempotent and never overwrite
operator edits:

| Surface | Seeded sample rows |
|---|---|
| `integration_connections` | 2 active connections (`weather`, `github`) with synthetic Vault credentials |
| `connectors` | 2 connectors (`rest_api` source, `csv` sink) |
| `etl_jobs` | 1 completed job linking the sample connectors |
| `api_keys` | 1 active `user`-scoped key (hash only, per-scope fixture secret) |
| `webhooks` + `webhook_deliveries` | 1 webhook with Vault signing secret and 2 deliveries (success, failed) |

The response reports per-surface insert counts and `total_inserted`. Synthetic
fixture secrets are only written when Vault is enabled and the key is absent,
so they are safe for offline demos and never represent live credentials.

### Publishing Destinations

Integrations exposes the shared publishing contract used by publishing surfaces
such as Campaigns. The **Publishing capabilities and connections** panel loads
`GET /api/apps/integrations/publishing/capabilities` and the workspace's
sanitized connections from `GET /api/bots/:bot_id/publishing/connections`.
Provider details add a **Publishing contract** section with the same media
limits, auth kind, target selectors, scopes and connection health. Sanitized
connection records omit Vault paths, credentials and unrelated configuration;
health is one of `healthy`, `expiring_soon`, `unverified`, `error`, `expired`,
`needs_reauth` or `revoked`, and only healthy or expiring-soon connections are
publishable. **Connect**, **Reconnect** and **Disconnect** act on the underlying
integration connection.

#### Shared publishing contract and outbox

One typed contract covers every destination. A publish request names its
`source_id`, `source_kind`, `destination`, `media_kind` (`text`, `image`,
`video` or `link`), optional asset URL/bytes, caption, link, schedule, target
account/page/channel, non-secret metadata and a client-generated
`idempotency_key`. Validation rejects empty or overlong keys, non-http(s)
asset/link URLs, control characters, missing assets/captions and metadata keys
that look like credentials (`token`, `secret`, `password`, `credential`,
`apikey`, `api_key`, `authorization`, `cookie`, `session`).

- `GET /api/bots/:bot_id/publishing/outbox` lists per-destination receipts,
  optionally filtered by `source_id` and `source_kind`; `POST` enqueues.
- Idempotency is scoped to `source_id + destination + idempotency_key` and
  bound to a SHA-256 content fingerprint. Replaying the same key with the same
  content returns the stored receipt (`deduped: true`); reusing it for different
  content returns 409 `idempotency_conflict`.
- Receipt statuses are `queued`, `in_progress`, `published`, `failed` and
  `skipped`; each receipt records destination, media kind, target, connection
  id, attempts, remote id, permalink and error.
- `POST /api/bots/:bot_id/publishing/outbox/:receipt_id/retry` requeues only a
  failed receipt; any other status returns 409 `receipt_not_failed` and
  published destinations are never resent. Campaign publishing displays these
  per-destination receipts and offers Retry only for failed rows.
- `POST /api/bots/:bot_id/publishing/outbox/process` processes due queued
  Discord, Bluesky, Threads, Mastodon, LinkedIn Organic, Google Business Profile,
  Telegram and Reddit receipts: it loads each active connection's Vault
  envelope, runs the shared worker and records each terminal receipt.
- Validation and unsupported-media errors return 422; a missing active
  connection returns 422 `connection_required`; an expired connection returns
  409 `connection_expired`; a provider failure returns 502; unavailable
  publishing storage returns 503 `storage_unavailable`.

| Destination | Media | Limits | Auth and targets |
|-------------|-------|--------|------------------|
| **Bluesky** | text, image, video, link | Text 300 characters and 3,000 bytes; images PNG/JPEG/GIF/WebP up to 1,000,000 bytes; video MP4 up to 300,000,000 bytes and 180 seconds; aspect ratio 0.05–20 | Protocol auth (`protocol`): handle/identifier and app password stored in Vault; connection required; target `account`; async upload and polling; no token refresh |
| **Discord** | text, image, video, link | Message 2,000 characters; images PNG/JPEG/GIF/WebP and video MP4/WebM up to 10 MiB each; one attachment per post | Token auth (`token`): webhook URL or bot token stored in Vault; connection required; targets `channel`, `guild`; synchronous publish; no token refresh |
| **Google Business Profile** | text, image, link | Summary 1,500 characters; one public HTTPS JPEG/PNG photo up to 5 MiB; call-to-action URL up to 2,048 characters; video local posts are rejected explicitly | OAuth 2.0 with the dedicated `https://www.googleapis.com/auth/business.manage` scope; tokens in Vault with refresh; connection required; targets `account`, `location`; synchronous publish |
| **LinkedIn Organic** | text, image, video, link | Commentary up to 3,000 characters; PNG/JPEG/GIF images up to 10 MiB; MP4 video up to 5 GiB and 15 minutes; one media attachment per post | OAuth 2.0 (`oauth2`): access token (and optional refresh token) in Vault; member/organization ids are non-secret target selectors; connection required; targets `member`, `page`; `LinkedIn-Version` header on REST calls; async upload via `initializeUpload`; token refresh supported |
| **Mastodon** | text, image, video, link | Status up to 500 characters and spoiler text; one PNG/JPEG/GIF/WebP image or MP4/WebM/QuickTime video up to 16 MiB; visibility `public`, `unlisted`, `private` or `direct` | Token auth (`token`): public HTTPS instance origin and access token tied to that host; token in Vault; connection required; target `account`; async media upload with processing-poll before status creation; no token refresh |
| **Threads** | text, image, video, link | Text up to 500 characters; JPEG/PNG images up to 8 MiB (320x320 minimum to 1440x1800 maximum, aspect ratio 0.177–4.5); MP4/MOV video up to 1 GiB and 300 seconds; one media asset per post | OAuth 2.0 (`oauth2`) through a Meta app with scopes `threads_basic` and `threads_content_publish`; long-lived token in Vault, resolved Threads user id/username in non-secret configuration; connection required; target `account`; async container status polling before publish; token refresh supported |
| **Telegram** | text, image, video, link | Text up to 4,096 characters; photo/video captions up to 1,024 characters; PNG/JPEG photos up to 10 MiB; MP4 video up to 50 MiB; one attachment per post | Token auth (`token`): bot token (and optional webhook secret) in Vault; selected `chat_id` is non-secret connection configuration; connection required; targets `channel`, `group`; synchronous publish; no token refresh |
| **Reddit** | text, image, link (video rejected explicitly) | Title up to 300 characters; self-post body up to 40,000 characters; one PNG/JPEG/GIF image up to 20 MiB; link URL up to 2,048 characters | OAuth 2.0 (`oauth2`) through a Reddit app with scopes `identity`, `read`, `submit` and `mysubreddits`; access/refresh tokens and client secret in Vault; selected subreddit is non-secret target `channel`; connection required; synchronous publish; descriptive User-Agent; token refresh supported |

Telegram is exposed automatically in Campaign Studio, the Social composer and
Video review destination pickers through the same capability matrix and
per-destination receipt flow; no separate destination stack is added.

#### Bluesky publishing

Connecting Bluesky in Integrations asks for a handle or DID and a dedicated app
password. Both values stay in the Vault envelope and are stripped from the
non-secret connection configuration. Publishing validates media locally before
upload: text length/bytes, image size, type and aspect ratio, and MP4 video
size, duration and aspect ratio. Links and hashtags become AT Protocol
rich-text facets, images use `com.atproto.repo.uploadBlob`, and video jobs use
`app.bsky.video.uploadVideo` plus `app.bsky.video.getJobStatus` polling until
processing completes. Provider errors are redacted so handles and app passwords
never appear in receipts.

#### Discord publishing

Connecting Discord in Integrations accepts either a channel webhook URL or a
bot token (not both; one is required). The webhook URL or bot token stays in
the Vault envelope, while numeric `guild_id` and `channel_id` values are
non-secret connection configuration. Bot-token connections show a **Discord
channel** picker in the provider details: **Load guilds** discovers guilds,
then writable text or announcement channels for the selected guild, and **Save
channel** verifies the channel is writable and belongs to the selected guild
before persisting it. Webhook connections stay pinned to the webhook's fixed
channel and the picker says so; rotating the webhook URL changes the channel.

Discord publishes text, images, videos and links through the stored webhook or
bot token, validating character limits, attachment size, PNG/JPEG/GIF/WebP and
MP4/WebM types, declared-versus-detected MIME and the one-attachment limit
before calling Discord. Receipts record the Discord message id and channel
permalink. Permission, rate-limit, channel-type and file-size failures are
reported per receipt without falling back to another channel.

#### Reddit publishing

Connecting Reddit in Integrations uses Reddit OAuth 2.0
(`https://www.reddit.com/api/v1/authorize` with `duration=permanent` and
`https://www.reddit.com/api/v1/access_token` with Basic client
authentication) or accepts an existing OAuth token through the manual
Vault-backed form. The scopes are `identity`, `read`, `submit` and
`mysubreddits`; access and refresh tokens, the client secret and any custom
User-Agent stay only in the Vault envelope while the selected
`subreddit` is non-secret connection configuration. Every request sends a
descriptive User-Agent (default
`generalbots-reddit-publisher/1.0 (+https://general-bots.org)`), and token
refresh uses the same Basic-auth endpoint with that User-Agent.

The provider details expose a **Reddit subreddit** picker:
`GET /api/bots/:bot_id/integration-connections/:connection_id/reddit/subreddits`
lists subscribed subreddits ordered deterministically by name, and
`POST /api/bots/:bot_id/integration-connections/:connection_id/reddit/subreddit`
checks `/r/{subreddit}/about` before saving the selected subreddit. The
publishing adapter validates media locally before calling Reddit: title up to
300 characters (no control characters), self-post body up to 40,000
characters, link URLs absolute `http(s)` up to 2,048 characters, and one
PNG/JPEG/GIF image up to 20 MiB with detected-versus-declared MIME checks.

Text/self and link posts use `POST /api/submit` (`kind=self` or `kind=link`).
Image posts lease a media asset with `POST /api/media/asset.json`, upload the
file to the returned Reddit S3 action URL, and then submit `kind=image` with
the returned public image URL. Video is rejected explicitly because Reddit
publishes no official public API for native video uploads. Before submission
the adapter checks `/r/{subreddit}/about` for bans, `submission_type`
(`self`/`link`) and image allowance, and maps submission errors such as
`SUBREDDIT_NOEXIST`, `USER_NOT_ALLOWED`, `NO_SELFS`, `NO_LINKS`, `NO_IMAGES`,
`FORBIDDEN` and `RATELIMIT` to explicit per-receipt errors. Receipts record the
Reddit post id, comments permalink and post URL.

#### Threads publishing

Connecting Threads in Integrations uses the Meta/Threads OAuth entry
(`https://threads.net/oauth/authorize` and
`https://graph.threads.net/oauth/access_token`) with scopes `threads_basic` and
`threads_content_publish`, or a Vault-backed Threads access token entered by
hand. The callback upgrades the short-lived token with `th_exchange_token` and
resolves the connected Threads user id and username from `/me`; the token stays
only in the Vault envelope while `account_id` and `username` are non-secret
connection configuration used as the `account` target selector. Re-authorizing
updates the same connection, rotating the token preserves the stored envelope,
the background refresher uses the `th_refresh_token` grant, and disconnecting
deletes the Vault credential.

Threads publishes through the shared contract using the existing
`botchannels::threads` request path: text/link posts create a `TEXT` container,
images and videos create an `IMAGE` or `VIDEO` container with a public
`asset_url`, media containers are polled via `GET /{container_id}?fields=status,error_message`
until `FINISHED` (with explicit errors for `ERROR`, `EXPIRED`, timeout and
unknown states), then `POST /{user_id}/threads_publish` returns the post id and
`https://www.threads.net/@{username}/post/{post_id}` permalink. Validation happens
locally before any provider call: text length/control characters, JPEG/PNG image
type, byte size, dimensions and aspect ratio, MP4/MOV video type, byte size,
duration and dimensions, declared-versus-detected MIME, and explicit rejection
of GIF/WebP, WebM, raw `asset_bytes` without a public `asset_url` and unsupported
target selection. Provider errors are sanitized and recorded per destination
receipt; Threads is exposed automatically in Campaign Studio, the Social
composer and Video review destination pickers.

#### Mastodon publishing

Connecting Mastodon in Integrations asks for a public HTTPS instance origin
(such as `https://mastodon.example`) and an access token with `read:accounts`,
`read:statuses`, `write:media` and `write:statuses`. The connection validator
rejects non-HTTPS schemes, credentials in the URL, paths, queries/fragments,
blocked control-plane ports, local/private/reserved addresses, obfuscated IPv4
forms and internal host suffixes; the canonical origin is stored in connection
configuration and pinned in the Vault envelope alongside the access token.
`GET /api/bots/:bot_id/integration-connections/:connection_id/mastodon/account`
verifies the stored token against `/api/v1/accounts/verify_credentials` and
returns the sanitized account (`id`, `username`, `acct`, `display_name`, `url`,
`instance`); the Integrations detail panel displays the authenticated account
and supports disconnect and credential rotation.

Mastodon publishes statuses with `visibility` (`public`, `unlisted`, `private`
or `direct`), `spoiler_text`/`sensitive`, `language` and text or link content up
to 500 characters. Images (PNG/JPEG/GIF/WebP) and videos (MP4/WebM/QuickTime)
up to 16 MiB are validated locally for size, magic-byte type, declared MIME
match, alt text and aspect-free media rules, uploaded through
`POST /api/v2/media`, and polled via `GET /api/v1/media/:id` while the instance
returns `202`/`206` or no processed URL before `POST /api/v1/statuses` attaches
the returned `media_ids`. Every request targets the pinned instance origin,
re-checks the shared SSRF policy and DNS resolution, disables redirects and
rejects non-global peers; the bearer token is never sent to another host or
echoed in errors. Receipts record the remote status id and the same-origin
permalink (falling back to `{instance}/@{acct}/{id}` when a response omits or
mismatches the instance URL); character, visibility, spoiler, media type, size,
pending-processing and provider failures are explicit and retried only for the
failed destination. Mastodon is exposed automatically in Campaign Studio, the
Social composer and Video review destination pickers through the capability
matrix; no separate destination stack is added.

#### Telegram publishing

Connecting Telegram in Integrations asks for the bot token from @BotFather
(and optional inbound webhook secret); both stay in the Vault envelope, while
the selected `chat_id` is non-secret connection configuration. The **Telegram
channel** picker calls `getUpdates`, then verifies each candidate with
`getChat` and `getChatMember` to list only channels, groups and supergroups
where the bot can post. **Save chat** verifies the selected chat kind and
posting rights (creator/administrator or eligible member for groups) before
persisting it, and accepts a manual `@channel` or numeric chat id when the bot
has an active webhook (because Telegram rejects `getUpdates` in that mode).

Telegram publishes text, links, photos and videos through the official Bot
API: `sendMessage` for text/links up to 4,096 characters, `sendPhoto` for
PNG/JPEG photos up to 10 MiB with captions up to 1,024 characters, and
`sendVideo` for MP4 video up to 50 MiB with captions up to 1,024 characters.
Media assets are validated locally (size, magic-byte MIME, declared MIME and
caption length) before upload; URL assets are downloaded unauthenticated with
an SSRF guard and size cap. Receipts record the Telegram message id and
`https://t.me/c/...` or `https://t.me/{channel}/...` permalink. Permission,
rate-limit, chat-not-found and file-size failures are reported per receipt
without falling back to another chat, and bot tokens never appear in errors or
receipts.

#### LinkedIn Organic publishing

LinkedIn Organic (`linkedin_organic`) is a separate organic publishing
provider from the ads-only LinkedIn Ads (`linkedin_ads`) connector. Connecting
it stores the OAuth 2.0 `access_token` (and optional `refresh_token`) only in
the Vault envelope, while `member_id`, `organization_id` and the optional
default `author_type` remain non-secret target selectors in configuration
(mirrored to `account_id`/`page_id` for the publishing connection view).
`authors.list` discovers the connected member via `/v2/userinfo` and
administrator organizations via `/v2/organizationAcls?q=roleAssignee`.

LinkedIn Organic publishes text/link commentary up to 3,000 characters, one
PNG/JPEG/GIF image up to 10 MiB or one MP4 video up to 5 GiB and 15 minutes.
A publish request targets a member (`urn:li:person:...`, `target_account`) or
an organization page (`urn:li:organization:...`, `target_page`); when no
selector is configured the connected member is discovered from the token.
Images use `POST /rest/images?action=initializeUpload` followed by the upload
URL; videos use `POST /rest/videos?action=initializeUpload`, part upload and
`finalizeUpload`. The created post calls `POST /rest/posts` with the
`LinkedIn-Version` and `X-Restli-Protocol-Version` headers, and receipts record
the returned `x-restli-id` URN and LinkedIn feed permalink. Permission,
rate-limit, missing-author, media-type and size failures are reported per
receipt and retried only for the failed destination; tokens never appear in
errors or receipts.

#### Google Business Profile publishing

Connecting Google Business Profile in Integrations uses the dedicated
`https://www.googleapis.com/auth/business.manage` OAuth scope rather than
sharing a Gmail/Drive/Calendar connection. The callback stores only the access
and refresh tokens in the Vault envelope and requests offline consent. Account
and location discovery load the token strictly from Vault for the caller's
resolved tenant scope; **Save location** verifies that the chosen location
belongs to the chosen account before persisting the non-secret `account_id`,
`location_id` and `location_title` configuration used by publishing.

Google Business Profile publishes local posts through the shared contract:
text up to 1,500 characters, an optional call-to-action (`BOOK`, `ORDER`,
`SHOP`, `LEARN_MORE`, `SIGN_UP` or `CALL` with an http(s) URL up to 2,048
characters) and at most one public HTTPS JPEG/PNG photo up to 5 MiB supplied as
an `asset_url`. The Business Profile Local Posts API takes a public photo
`sourceUrl`, so raw `asset_bytes` without a public `asset_url` are rejected
explicitly. Video local posts are not supported and fail with
`unsupported_media` instead of being converted or dropped. Receipts record the
remote local post id and `searchUrl` permalink; quota, permission, missing
location/post and rejected-post failures are reported per receipt and retried
only for the failed destination.

#### Unsupported publishing destinations

A publishing destination is exposed only when the capability matrix registers a
provider adapter. The controls in Integrations and Campaigns render the rows
returned by `/api/apps/integrations/publishing/capabilities`; there is no
disabled placeholder for a provider without an adapter. **Kwai (Brazil)**,
**Snapchat organic publishing (Public Profiles, Spotlight and Stories)** and
**WhatsApp Channel publishing** are explicitly unsupported as of 2026-12-27
and have no connector seed, provider action, capability row or destination
picker entry. WhatsApp Business Cloud API contact messaging/broadcasts remain
available in Campaign Studio; see the
[WhatsApp Channel verification record](../../06-channels/whatsapp-channel.md).

#### Kwai (Brazil) — unsupported (verified 2026-12-27)

Official Kwai documentation exposes advertising and domestic Kuaishou
developer surfaces, not a self-serve Kwai Brazil organic publishing API:

| Official source (accessed 2026-12-27) | Documented access, media and requirements |
|---|---|
| [Kwai for Business Marketing API](https://developers.kwai.com/documentation) | Ads-only platform API for reporting, ad creation, asset management and business management. Roles are direct advertiser, agency, channel advertiser, MMP and third-party service provider. Direct advertisers/agencies authorize in the Business Center; channel advertisers, MMPs and third-party providers require offline email application, and ad creation/asset management also require offline configuration. Ad creation is limited to performance conversion ads for App/Web promotion, feed and reward placements (TC/LC/CC bidding); asset management can upload/query video assets, while audience/avatar/playable/interactive assets are query-only. No organic post publishing endpoint, post media limits or OAuth scope is documented. |
| [Kwai for Business Brazil](https://www.kwai.com/business) · [KCX](https://www.kwai.com/business/kcx) · [Content solutions](https://www.kwai.com/business/content-solutions) | Brazil advertising platform (60M+ unique users in Brazil). KCX is a managed brand-content program with media investment options (R$120K/R$150K), partner agencies and creator/UGC/asset video delivered as ads on Kwai only. Content solutions (KCM creator marketplace, Paid Task, Kwai Affiliate) are managed campaigns, including guaranteed creator-profile posts (KCM: 10–15 business days, up to 2 revisions/video) — not a developer publishing API. |
| [Kwai for Business Terms of Service](https://www.kwai.com/business/legal/terms-of-service) · [Advertising Policies](https://www.kwai.com/business/legal/ad-policies) | The ad platform is for licensed companies (or individuals above the legal minimum age) with an IO/agreement and company, payment and tax details; ads and branded content are reviewed before display. Commercial ad access does not grant organic profile publishing access. |
| [Kuaishou Open Platform — Android SDK](https://open.kuaishou.com/platformDocs/develop/mobile-app/android) (updated 2026-08-06) · [Server SDK](https://open.kuaishou.com/platformDocs/develop/serverSDK) (updated 2024-11-22) · [Publishing API](https://open.kuaishou.com/platform/openApi?menu=20) | This is the separate domestic Kuaishou platform (Kuaishou app / Kuaishou Lite), not Kwai Brazil. Server publishing uses OAuth 2.0 with scope `user_video_publish` and the `start_upload`/upload/`publish` flow (cover required, cover <10 MB, caption, MP4 video; uploads >10 MB chunked; documented limits include 1,000 publishes/day/user and 100,000/day/app). The mobile SDK launches the Kuaishou publish UI for JPG images and MP4 video. Single-video publishing and `user_video_publish` require an explicit permission application via the developer community; publishing extra fields such as hashtags is not available through the open SDK. |
| [Open Platform developer onboarding](https://open.kuaishou.com/platformDocs/newGuide/entry.html) (updated 2026-03-06) · [Developer agreement](https://open.kuaishou.com/platform/protocol) | Registration requires email activation and enterprise, legal-representative and administrator qualification review before an app can be created. The agreement requires the developer to own the app and forbids applying for services on behalf of a third-party app. This domestic qualification/application path is external to this installation and does not establish Kwai Brazil access. |

Because no official self-serve Kwai Brazil publishing API could be verified or
obtained here, Kwai is not offered as a connector or publishing destination.
Do not add a connector seed, provider action, capability row or picker control
until official Brazil publishing access is granted and an adapter is
implemented. Residual prerequisites remain external: Kwai for Business ad API
access requires a Business Center developer app with direct-advertiser/agency
authorization or offline approval for channel/advertiser, MMP or third-party
roles; domestic Kuaishou video publishing requires enterprise qualification
review plus explicit permission approval; brand/creator publishing access is
managed through Kwai for Business/KCX partnerships rather than self-service.

#### Snapchat — ads-only, organic publishing unsupported (verified 2026-12-27)

Official Snapchat developer documentation exposes the Marketing/Ads API and
client-side Snap Kit, not a general organic publishing API for Public Profiles,
Spotlight or Stories:

| Official source (accessed 2026-12-27) | Documented organic vs ads capabilities |
|---|---|
| [Snapchat Marketing API](https://developers.snap.com/api/marketing-api/) · [Snapchat for Business](https://forbusiness.snapchat.com/) | Ads-only Marketing API for Campaign Management, Ad Squads, Ads, Creatives, Audiences, Media and Reporting against `https://adsapi.snapchat.com/v1`. Authentication is OAuth 2.0 with scope `snapchat-marketing-api`; access requires a Snapchat Ads account and an approved Marketing API app. Supported post type is an ad creative (`SNAP_AD`) attached to an ad account, campaign and ad squad; no organic Public Profile, Spotlight or Story post endpoint, scope or media limit is documented. |
| [Snapchat Business Help Center](https://businesshelp.snapchat.com/) | Public Profiles, Stories and Spotlight content is created and published through the Snapchat app and Snapchat for Business/Ads Manager surfaces, with ad creative review and specification rules for advertising. No self-serve developer endpoint, OAuth scope, post type or review path for server-side organic publishing to Public Profiles, Spotlight or Stories is documented. |
| [Snap Kit](https://developers.snap.com/snap-kit) | Client-side kits (Login Kit, Creative Kit, Camera Kit, Bitmoji Kit, Story Kit). Creative Kit lets a user share media from an app into Snapchat's send/camera flow; Story Kit embeds public Stories. Neither publishes server-side to a Public Profile, Spotlight or Story. |

The existing client in `botserver/crates/botchannels/src/snapchat/` is
ads/campaign-oriented only: `snapchat_provider.rs:3-16` targets the Marketing
API host `https://adsapi.snapchat.com/v1`, and
`campaign_create_request.rs:9-131` requires `ad_account_id`, `campaign_id`,
`ad_squad_id` and `media_id`, creates a `SNAP_AD` creative with a 34-character
headline cap and then creates an ad inside the ad squad. Its exported
`SNAPCHAT_CAPABILITY` metadata records `ads_only: true` and explicit false
flags for Public Profiles, Spotlight and Stories; `snapchat-marketing-api` is
the only OAuth scope in `botchannels-core/src/oauth/display_name.rs:87`.

Integrations and Campaign Studio expose no Snapchat organic destination:
`built_in_publishing_matrix()` (`botserver/crates/botintegrations/src/publishing/capability.rs`)
has no Snapchat row and the connector catalog has no Snapchat seed, so no
destination picker control, capability row or receipt destination is rendered.
Do not add a Snapchat organic seed, provider action, capability row or picker
control, and do not reuse ads tokens for organic destinations. If a Snapchat
feature is exposed through Integrations later, label it **Snapchat Ads**, keep
it separate from organic destinations, and implement the organic provider only
after official Public Profile/Spotlight/Story publishing API, scopes and review
requirements are documented. The legacy Admin Accounts card and
`ChannelType::Snapchat` channel registration are existing ads/campaign channel
surfaces, not an Integrations organic destination.

#### Publishing API

| Endpoint | Method | Purpose |
|----------|--------|---------|
| `/api/apps/integrations/publishing/capabilities` | GET | Capability matrix, media kinds, receipt statuses and contract metadata |
| `/api/bots/:bot_id/publishing/connections` | GET | Sanitized publishing connection health and targets |
| `/api/bots/:bot_id/publishing/outbox` | GET, POST | List receipts or enqueue one destination |
| `/api/bots/:bot_id/publishing/outbox/:receipt_id/retry` | POST | Retry a failed receipt only |
| `/api/bots/:bot_id/publishing/outbox/process` | POST | Process due queued Discord, Bluesky, Threads, Mastodon, LinkedIn Organic, Google Business Profile, Telegram and Reddit receipts |
| `/api/bots/:bot_id/integration-connections/:connection_id/reddit/subreddits` | GET | Discover subscribed Reddit subreddits for the connected OAuth account |
| `/api/bots/:bot_id/integration-connections/:connection_id/reddit/subreddit` | POST | Validate and save the selected Reddit subreddit |
| `/api/bots/:bot_id/integration-connections/:connection_id/discord/guilds` | GET | Discover Discord guilds for a bot-token connection |
| `/api/bots/:bot_id/integration-connections/:connection_id/discord/guilds/:guild_id/channels` | GET | List writable channels in a guild |
| `/api/bots/:bot_id/integration-connections/:connection_id/discord/channel` | POST | Validate and save the selected Discord channel |
| `/api/bots/:bot_id/integration-connections/:connection_id/telegram/chats` | GET | Discover eligible Telegram channels/groups for a bot-token connection |
| `/api/bots/:bot_id/integration-connections/:connection_id/telegram/chat` | POST | Validate and save the selected Telegram channel/group chat |
| `/api/bots/:bot_id/integration-connections/:connection_id/google-business/accounts` | GET | Discover Google Business Profile accounts for a connection |
| `/api/bots/:bot_id/integration-connections/:connection_id/google-business/accounts/:account_id/locations` | GET | Discover locations for the selected account |
| `/api/bots/:bot_id/integration-connections/:connection_id/google-business/location` | POST | Validate and save the selected Google Business Profile location |
| `/api/bots/:bot_id/integration-connections/:connection_id/mastodon/account` | GET | Verify the stored Mastodon token and return the authenticated account |

### ETL Jobs

Create and schedule data transformation jobs:

- **Extract** — Pull data from source systems
- **Transform** — Apply mapping, filtering, and aggregation rules
- **Load** — Push transformed data to destination systems
- **Schedule** — Run jobs on a cron schedule or trigger

**ETL Job Statuses:**

| Status | Description |
|--------|-------------|
| **Draft** | Job configured but not scheduled |
| **Scheduled** | Waiting for next run time |
| **Running** | Currently executing |
| **Completed** | Finished successfully |
| **Failed** | Encountered an error |
| **Paused** | Temporarily suspended |

### Sync Monitoring

Track data synchronization status:

- **Sync Status** — Last sync result and duration
- **Sync History** — Log of all past sync operations
- **Conflict Resolution** — Handle data conflicts during sync
- **Error Log** — View and retry failed sync operations

### Data Sources

The **Data Sources** tab folds the former standalone Sources page into the
Integrations app, so outbound actions and inbound ingestion share one home.
It surfaces the same live `botsources` backend — no new endpoints:

| Section | Contents | Served by |
|---------|----------|-----------|
| **MCP Servers** | Registered Model Context Protocol servers, tool counts, enable/disable | `GET /api/sources/mcp`, `POST /api/sources/mcp/:name/enable\|disable` |
| **Repositories** | Git repositories available as task context | `GET /api/ui/sources/repositories` |
| **Models** | Language models and the active configuration | `GET /api/ui/sources/models` |
| **Accounts** | IMAP accounts connected as LLM context sources | `GET /api/ui/sources/accounts` |
| **API Keys** | BYOK keys for LLM providers | `GET /api/ui/sources/api-keys` |

The `/sources` URL resolves to the Integrations app (desktop alias), and the
legacy standalone `botui/ui/suite/sources/` page has been removed — this tab
is its replacement.

---

## Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `N` | New ETL job |
| `R` | Refresh sync status |
| `E` | Edit selected integration |
| `Escape` | Close modal |
| `/` | Focus search |
| `Ctrl+J` | Run selected ETL job |

---

## Integrations via Chat

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Show available integrations</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>Available connectors in the catalog:</p>
      <p>| Connector | Category | Status |</p>
      <p>| Salesforce | CRM | Available |</p>
      <p>| Slack | Communication | Connected |</p>
      <p>| Gmail | Email | Connected |</p>
      <p>| Stripe | Finance | Available |</p>
      <p>| PostgreSQL | Database | Connected |</p>
      <p>Showing 5 of 42 connectors. Would you like to filter by category?</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Create an ETL job</p>
      <div class="wa-time">10:31</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>Let's create an ETL job. What would you like to do?</p>
      <p>1. <strong>Extract</strong> — Pull data from a source</p>
      <p>2. <strong>Transform</strong> — Apply rules to existing data</p>
      <p>3. <strong>Load</strong> — Push data to a destination</p>
      <p>4. <strong>Full Pipeline</strong> — Extract, transform, and load</p>
      <p>Which option do you prefer?</p>
      <div class="wa-time">10:31</div>
    </div>
  </div>
</div>

---

## API Reference

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/integrations/connectors` | GET | List available connectors |
| `/api/integrations/connectors/:id` | GET | Get connector details |
| `/api/integrations/connected` | GET | List active integrations |
| `/api/integrations/connected` | POST | Activate a new integration |
| `/api/integrations/connected/:id` | PUT | Update integration configuration |
| `/api/integrations/connected/:id` | DELETE | Remove integration |
| `/api/integrations/connected/:id/toggle` | POST | Enable or disable integration |
| `/api/integrations/etl` | GET | List ETL jobs |
| `/api/integrations/etl` | POST | Create ETL job |
| `/api/integrations/etl/:id` | GET | Get ETL job details |
| `/api/integrations/etl/:id` | PUT | Update ETL job |
| `/api/integrations/etl/:id/run` | POST | Trigger ETL job immediately |
| `/api/integrations/etl/:id/pause` | POST | Pause ETL job |
| `/api/integrations/etl/:id/history` | GET | Get ETL job run history |
| `/api/integrations/sync/status` | GET | Get sync status for all integrations |
| `/api/integrations/sync/history` | GET | Get sync operation history |
| `/api/integrations/sync/retry` | POST | Retry a failed sync operation |
| `/api/bots/:bot_id/integration-connections/:connection_id/sync` | POST | Verify the credential envelope and record a sync-ready outcome |
| `/api/user/integrations/api-keys` | GET, POST | List or create personal API keys (secret shown once) |
| `/api/user/integrations/api-keys/:key_id` | DELETE | Revoke an API key |
| `/api/user/integrations/api-keys/:key_id/rotate` | POST | Rotate an API key and return the new secret once |
| `/api/user/integrations/webhooks` | GET, POST | List or register webhook endpoints with a Vault signing secret |
| `/api/user/integrations/webhooks/:webhook_id` | DELETE | Remove a webhook and its Vault signing secret |
| `/api/user/integrations/webhooks/:webhook_id/deliveries` | GET | List the latest 50 deliveries for a webhook |
| `/api/user/integrations/connectors` | GET, POST | List or create branch/bot-scoped connectors |
| `/api/user/integrations/connectors/:connector_id/test` | POST | Record a local connector test outcome |
| `/api/user/integrations/connectors/:connector_id/sync` | POST | Record a local connector sync outcome |
| `/api/user/integrations/etl` | GET, POST | List or create branch/bot-scoped ETL jobs |
| `/api/user/integrations/etl/:job_id/run` | POST | Mark an ETL job completed and increment its run count |
| `/api/user/integrations/etl/:job_id` | DELETE | Delete a workspace ETL job |
| `/api/user/integrations/fixture` | POST | Idempotently seed the admin-only deterministic sample fixture |

---

## Related Pages

- [Database](../../12-ecosystem-reference/dev-tools/database.md) — Direct database connections
- [Analytics](./analytics.md) — Visualize data from integrations
- [Admin](./admin.md) — Integration permissions and administration
- [Secrets Management](../../10-configuration-deployment/secrets-management.md) — Vault storage for connection credentials

> The standalone Sources app page was merged into this app's **Data Sources**
> tab. MCP server configuration (`mcp.csv`), @mention behavior and BYOK keys
> work exactly as described there — see the MCP section below.
