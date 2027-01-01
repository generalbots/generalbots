# Integrations

Search **Explore** by provider or action. Open a card to inspect permissions,
authentication fields and available actions. Viewing a profile does not connect
the account.

## Shared credentials

When connecting a provider, choose an existing Vault credential you can
access or enter new values to create one. Connections that share an item
use its current version after rotation. Revoking a connection keeps the
credential available for other connections. Vault refuses to delete an item
while any integration still references it.

## Access and data scope

**API keys & webhooks** lists the signed-in user's keys and endpoints. Copy
each new secret when it appears. Only the key prefix and metadata remain
visible after reload. Registering a webhook requires an HTTPS endpoint and
available Vault storage. If Vault is unavailable, the form reports the storage
failure and leaves the webhook unsaved. Revoking an API key disables it
and retains its metadata in the list. **Send test** queues an external delivery for an
active endpoint. **Webhook deliveries** reads the existing log, including
response codes and retry counts, without sending anything.

**ETL & connectors** lists connectors and jobs for the selected bot and
branch. Test checks the saved connector locally. Sync and Run now record
local previews. A successful preview does not verify provider credentials or
indicate delivery to an external system. For manually created connectors,
a preview records status and time without copying rows. Only the sample
pair below supports a local row copy.

## Publishing destinations

Integrations exposes the shared publishing contract (contract version 1) to
Campaigns, Social and Video through
`GET /api/apps/integrations/publishing/capabilities` and the workspace-scoped
`/api/bots/<bot>/publishing/connections`, `outbox` and `outbox/<receipt>/retry`
routes. A connection view never returns tokens or Vault paths. Every publish
request is validated against the destination capabilities before enqueueing,
is deduplicated by its client-generated idempotency key scoped to source,
destination and content fingerprint, and gets its own receipt. Retrying a
failed receipt requeues only that destination; published siblings keep their
receipt and attempt count. Connection expiry is checked again when a retry is
requested.

### Implemented destinations and local verification

All eight implemented destinations have a Vault-backed connection, a transport
seam and deterministic provider-double coverage for connect metadata, publish,
per-destination receipt, retry-only-failed, idempotency replay/conflict,
unsupported media rejection, credential redaction and workspace isolation.
These tests make no external calls and use only synthetic credentials. They are
**not live UAT**; each live row still needs a real provider account and
credentials before the child issue can be closed as live-verified.

| Destination | Media | Explicit unsupported decision | Live UAT blocker |
|---|---|---|---|
| **LinkedIn Organic** (`linkedin_organic`) | Text, link, PNG/JPEG/GIF image, MP4 video | Ads-only `linkedin_ads` stays separate | Needs a LinkedIn developer app and member or organization-administrator OAuth consent with `openid`, `profile`, `email`, `w_member_social`, `r_organization_social`, `w_organization_social` and `r_organization_admin`; no live credentials exist in CI |
| **Threads** (`threads`) | Text, link, JPEG/PNG image, MP4/MOV video | — | Needs a Meta app with the Threads API use case, `threads_basic` and `threads_content_publish`, and an approved test account; no live credentials exist in CI |
| **Bluesky** (`bluesky`) | Text, link with facets, image, MP4 video | — | Needs a real handle and dedicated app password; none are provisioned for CI |
| **Telegram** (`telegram`) | Text, link, PNG/JPEG photo, MP4 video | — | Needs a BotFather token and admin posting rights in a channel or group; no live bot token exists in CI |
| **Google Business Profile** (`google_business_profile`) | Text, link, JPEG/PNG photo | Video local posts are rejected explicitly | Needs Google OAuth with the dedicated `business.manage` scope and a verified Business Profile account/location; no live Google grant exists in CI |
| **Mastodon** (`mastodon`) | Text, link, image, MP4/WebM/QuickTime video | One attachment per status | Needs a public HTTPS instance and a token with `read:accounts`, `read:statuses`, `write:media` and `write:statuses`; no live instance token exists in CI |
| **Reddit** (`reddit`) | Text/self, link, PNG/JPEG/GIF image | Video is rejected because Reddit publishes no official public video-upload API | Needs a Reddit OAuth app (`identity`, `read`, `submit`, `mysubreddits`) and subreddit posting permission; no live Reddit app exists in CI |
| **Discord** (`discord`) | Text, link, PNG/JPEG/GIF/WebP image, MP4/WebM video | One attachment per message; webhook connections stay bound to the webhook's fixed channel | Needs a bot token with a writable text/announcement channel or a webhook URL; no live Discord credentials exist in CI |

### Blocked and unsupported destinations

- **Pinterest** has a catalog seed, OAuth provider config and generic action
  spec, and its capability row is declared, but no shared `PublishAdapter` is registered in the publishing worker. Do not treat it as an implemented
  publishing destination: a queued Pinterest receipt is not dispatched and
  live UAT is blocked on a dedicated adapter plus a Pinterest developer app
  with `boards:read`/`pins:write` board access. Keep it out of the verified
  destination list until both exist.
- **Instagram, Facebook Pages, TikTok and YouTube** similarly declare
  capability rows for future shared adapters but have no shared publishing
  worker adapter in this tree; their receipts stay queued and they are not
  live-verifiable destinations yet.
- **WhatsApp Channels** publishing remains unsupported (verified 2026-12-27);
  WhatsApp Business campaign delivery is recipient messaging, not channel
  posting. See [WhatsApp Business](whatsapp-business.md).
- **Snapchat** has no organic publishing destination; only the Marketing/Ads
  client exists. See [Snapchat](snapchat.md).
- The `deterministic` and `deterministic-flaky` offline doubles are local test
  destinations only. They never contact a public platform and are never live
  UAT evidence.

### Provider-double verification commands

Run the shared Rust contract tests (when a Rust toolchain is available):

```bash
cargo test -p botintegrations --test publishing_contract
cargo test -p botintegrations --test social_broadcast_destination_doubles
cargo test -p botintegrations publishing::tests
```

Run the offline browser/state tests with Node:

```bash
node botui/ui/suite/tests/issue_4576_social_broadcast_destinations_offline.js
node botui/ui/suite/tests/issue_4577_publishing_surfaces_offline.js
node botui/ui/suite/integrations/tests/issue_4578_linkedin_organic_integrations_offline.js
node botui/ui/suite/integrations/tests/issue_4583_google_business_profile_integrations_offline.js
node botui/ui/suite/integrations/tests/issue_4588_reddit_integrations_offline.js
```

## Sample data

A local debug build with sample data enabled loads these examples at startup
for the dedicated sample organization, branch and bot. Select that workspace
to inspect them. To reload, a sample administrator can choose **Load sample data** or open
`/suite/integrations/integrations.html?fixture=1`. Repeating the load preserves
existing rows. The fixture creates no usable credentials.

The sample REST source and CSV destination are disabled and use manual
schedules. Syncing the sample source or running **Sample ETL sync** only
updates local status and copies the fixed example row from the source record
to the destination record. No provider request or external file write occurs.
The initial job row is seeded with a completed status and one run; later local
runs update its last-run status and increment its run count. These previews do
not validate external credentials or delivery.
The disabled sample webhook has two example deliveries, with HTTP 200 and
502 responses. Its history remains available without a send action.

The connector pair and job are shared within the sample bot. The revoked
provider records, inactive key metadata, disabled webhook and delivery log
belong to the primary sample user on startup. A manual load uses the signed-in
administrator as the owner. Keys and webhooks are personal
resources and remain visible to their owner when switching bots.
