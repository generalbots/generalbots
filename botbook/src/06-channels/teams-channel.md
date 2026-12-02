# Teams Channel 🟡 BETA

Microsoft Teams delivers messages as Bot Framework activities: the platform
posts each activity to `/api/msteams/messages`, the bot resolves the
conversation, routes it through the normal pipeline and answers with an
activity posted back to the service URL.

## Configuration

The adapter reads six keys through `ConfigManager::get_config`
(`botmsteams/src/adapter.rs`, `botmsteams/src/auth/mod.rs`). Two of them are
sensitive — the client secret and the outgoing-webhook token — so they live in
the bot's Vault path; the Drive monitor drops sensitive keys from `config.csv`,
which is only the home of the non-sensitive four.

| Key | Required | Where | Purpose |
|-----|----------|-------|---------|
| `teams-app-id` | yes | `config.csv` | Azure Bot registration (Microsoft App ID); also the `aud` every inbound Bot Framework token must carry |
| `teams-app-password` | yes | Vault | Client secret for that registration |
| `teams-tenant-id` | no | `config.csv` | Single-tenant registrations; empty for multi-tenant |
| `teams-bot-id` | no | `config.csv` | Bot identity as Teams sees it; defaults to `teams-app-id` |
| `teams-service-url` | no | `config.csv` | Bot Framework endpoint; defaults to `https://smba.trafficmanager.net` (`TeamsAdapter::new`) |
| `teams-security-token` | no | Vault | Base64 security token of an **outgoing webhook**; only needed for that integration |

```csv
name,value
teams-app-id,00000000-0000-0000-0000-000000000000
teams-tenant-id,<tenant-guid>
```

When `teams-app-id` or `teams-app-password` is absent the adapter refuses to
send (`Teams adapter not configured`) and reports it in the log rather than
posting an unauthenticated call.

## Register the bot in Azure

The bot needs an Azure Bot registration that points back at this server. These
steps are Microsoft's, not General Bots'; the only deployment-specific value is
the messaging endpoint.

1. In the Azure portal, create an **Azure Bot** resource (F0 for testing, S1 for
   production).
2. Under **Configuration**, copy the **Microsoft App ID** into `teams-app-id`.
3. Next to the App ID, open **Manage** → **Certificates & secrets** → **New
   client secret**, and store the value as `teams-app-password` in the bot's
   Vault path.
4. Set the **Messaging endpoint** to
   `https://<your-host>/api/msteams/messages` — this is the route the router
   mounts (`botmsteams/src/webhook.rs`); `/api/messages/teams` does not exist.
5. Under **Channels**, enable **Microsoft Teams** and apply.

For a single-tenant registration, set `teams-tenant-id` to the tenant GUID; for
a multi-tenant one, leave it empty.

## Teams app manifest

To make the bot installable in Teams, package a manifest with the same App ID.
The fields below are the ones that matter for a bot; the remaining required
fields (icons, developer block) follow the Teams schema.

```json
{
  "$schema": "https://developer.microsoft.com/json-schemas/teams/v1.16/MicrosoftTeams.schema.json",
  "manifestVersion": "1.16",
  "version": "1.0.0",
  "id": "<teams-app-id>",
  "developer": {
    "name": "<company>",
    "websiteUrl": "https://<your-host>",
    "privacyUrl": "https://<your-host>/privacy",
    "termsOfUseUrl": "https://<your-host>/terms"
  },
  "name": { "short": "<bot name>", "full": "<bot name>" },
  "description": { "short": "<short>", "full": "<full>" },
  "icons": { "color": "color.png", "outline": "outline.png" },
  "accentColor": "#1565C0",
  "bots": [
    {
      "botId": "<teams-app-id>",
      "scopes": ["personal", "team", "groupchat"],
      "supportsFiles": true,
      "isNotificationOnly": false
    }
  ],
  "permissions": ["identity", "messageTeamMembers"],
  "validDomains": ["<your-host>"]
}
```

Zip `manifest.json` with `color.png` (192×192) and `outline.png` (32×32,
transparent), then upload it in Teams (**Apps → Manage your apps → Upload a
custom app**) for testing, or through the Teams Admin Center for organisation
deployment. `validDomains` must contain the host of the messaging endpoint.

## Inbound authentication

`POST /api/msteams/messages` is anonymous (Teams posts from its own
infrastructure), so the handler proves the caller before it parses the body
(`botmsteams/src/auth/`):

| Header | Used by | Check |
|---|---|---|
| `Authorization: Bearer <jwt>` | Bot Framework channel | RS256 signature against the Bot Framework OpenID key set, `iss` = `https://api.botframework.com`, `aud` = `teams-app-id`, `exp`/`nbf` with 300 s skew |
| `Authorization: HMAC <sig>` | outgoing webhook | `base64(HMAC-SHA256(base64decode(teams-security-token), raw_body))` |

Anything else — no header, another scheme, a token for a different app id or
issuer, an expired token, a signature that does not cover the body — answers
`401` and never reaches a session. With neither `teams-app-id` nor
`teams-security-token` configured the route refuses every POST: it fails closed
rather than trusting the network path (#2113).

The signing keys are cached for 24 h and refreshed once when an unknown `kid`
arrives, which is how a Microsoft key rollover is absorbed without a restart.

## Endpoints

| Method | Path | Auth | Purpose |
|--------|------|------|---------|
| `POST` | `/api/msteams/messages` | Bot Framework JWT or outgoing-webhook HMAC | Inbound Bot Framework activities |
| `POST` | `/api/msteams/send` | authenticated (`/api/msteams/**` permission) | Send an activity from a script or integration |

The inbound route is anonymous at the RBAC layer because Teams posts without a
user session; it is exempt from CSRF and registered as an anonymous RBAC route
for the same reason. Without those three registrations the activity never
reaches the handler — the same defect that made the Telegram channel
unreachable (#1327, #1330). The credential check happens inside the handler, not
in the RBAC layer.

## How the credentials are resolved

All three channel adapters (Telegram, Teams, Instagram) read their credentials
through one shared reader, `channel_support::make_channel_config_reader`, which
goes through `ConfigManager::get_config`:

1. the bot's own scope (per-bot Vault path),
2. the workspace scope,
3. the global fallback (`secret/gbo/llm` and friends).

A value that is genuinely absent resolves to *empty*, and the adapter reports
the missing key by name (for example
`Telegram adapter not configured. Please write telegram-bot-token to the
bot's Vault path`). The reader never substitutes a placeholder — a
placeholder token would reach the provider and come back as an opaque
`Unauthorized`, which is exactly the failure mode of the former stub reader.
Instagram addresses the bot by string handle, so it uses
`make_channel_config_reader_by_handle`, which resolves a UUID directly and any
other handle by bot name.

## Attachments

Inbound activities carrying attachments are described to the bot; text
activities route as normal messages. Conversation state is keyed by the Teams
conversation id, mirroring the Telegram `chat_id` behaviour, and messages for a
session with an attendant assigned go to the attendant queue.

## Troubleshooting

| Symptom | Cause | Fix |
|---------|-------|-----|
| `Teams adapter not configured` | `teams-app-id` / `teams-app-password` missing for that bot | Add both to the bot's `config.csv` |
| Activities never arrive | the inbound route is not reachable (registration missing after an upgrade) | `curl -i -X POST https://<host>/api/msteams/messages -H 'Content-Type: application/json' -d '{}'` must answer `422` (body validation) — `401` means the credential check ran and rejected the request, so check `teams-app-id` / `teams-security-token` and the sender |
| `401` on every activity | no credential configured, or the token `aud`/`iss` does not match | Set `teams-app-id` (Bot Framework) or `teams-security-token` (outgoing webhook); the log names the rejection reason |
| `401 Unauthorized` from the Bot Framework | wrong/rotated client secret, or a single-tenant registration without `teams-tenant-id` | Reissue the secret, set the tenant id |
| Bot answers nothing in Teams | outbound call rejected (service URL or app id mismatch) | Check `teams-bot-id` / `teams-service-url` and the Bot Framework channel registration |

## See Also

- [Channels](./channels.md) — messaging platform setup
- [Telegram Channel](./telegram-channel.md) — the other BETA chat channel, with the same inbound-webhook requirements
- [Secrets Management](../10-configuration-deployment/secrets-management.md) — where the client secret and webhook token are stored
- [Network Contract](../02-architecture-packages/network-contract.md) — the route table and the public/anonymous exceptions
- [Permissions Reference](../09-security/permissions-reference.md) — RBAC route permissions
