# Chapter 6: Channels & Connectivity 🟡 BETA

This chapter catalogs all external services that General Bots integrates with.

## Overview

General Bots connects to external services for extended functionality. A
provider's credentials are set in the **Integrations** app, which saves them
through `PUT /api/bots/:id/integration-connections`; the secret-shaped fields go
to that connection's Vault entry and the ids/numbers/regions to the connection
record. Nothing here is a `config.csv` value: that file was imported once per bot
and is retired (epic #3233). Never hardcode a credential in a script.

Infrastructure services (database, storage, cache) take their credentials from
Vault; the Directory service (Zitadel) is identity only and does not provision
storage.

## Service Categories

| Category | Services | Where the operator sets it |
|----------|----------|----------------------|
| LLM Providers | OpenAI, Groq, Anthropic, Azure OpenAI | Settings → Model (key in Vault) |
| Weather | OpenWeatherMap | Integrations → Weather |
| Messaging Channels | WhatsApp, Teams, Instagram, Telegram | Integrations → the provider |
| Storage | S3-Compatible (OtterIO, etc.) | Vault (automatic) |
| Directory | Zitadel | `VAULT_*` environment variables |
| Email | Stalwart / IMAP/SMTP | Vault (automatic) |
| Calendar | CalDAV endpoint served by the bot server at `/caldav` | no credential setting |
| Database | PostgreSQL | Vault (automatic) |
| Cache | Redis-compatible | Vault (automatic) |

## Quick Reference

### BASIC Keywords That Call External Services

| Keyword | Service | Credential owner |
|---------|---------|-----------|
| `LLM` | LLM Provider | `llm-provider`, `llm-key` (Vault) |
| `WEATHER` | OpenWeatherMap | Integrations → Weather → **API Key** |
| `SEND MAIL` | SMTP Server | Managed by Directory service |
| `TALK` (channel reply), `POST /api/whatsapp/send` | WhatsApp Cloud API | Integrations → WhatsApp Business (six fields) |
| `SEND TEAMS` | Microsoft Teams | Integrations → Microsoft Teams |
| `SEND INSTAGRAM` | Instagram Graph API | Integrations → Instagram |
| `SEND SMS` | Twilio / AWS / Vonage / MessageBird | Integrations → the selected carrier |
| `GET` (with http/https URL) | Any HTTP endpoint | N/A |
| `IMAGE` | BotModels (local) | `botmodels-enabled` in Settings → Media |
| `VIDEO` | BotModels (local) | `botmodels-enabled` in Settings → Media |
| `AUDIO` | BotModels (local) | `botmodels-enabled` in Settings → Media |
| `SEE` | BotModels (local) | `botmodels-enabled` in Settings → Media |
| `FIND` | Qdrant (local) | Internal service |
| `USE WEBSITE` | Web crawling | N/A |

## Service Configuration Template

Each provider is connected in the Integrations app; the form renders exactly the
fields that provider declares. For example:

1. **OpenAI or Anthropic** — Settings → Model names the provider, and its key is
   stored in Vault; the Integrations app connects `OpenAI` and `Claude`
   separately when a workspace wants a per-bot key.
2. **Weather** — Integrations → Weather, field **API Key**.
3. **WhatsApp Business** — Integrations → WhatsApp Business, fields **Access
   Token**, **Webhook Verify Token**, **Phone Number ID**, **WABA ID**,
   **Graph API Base URL**, **App Secret**.
4. **Microsoft Teams** — Integrations → Microsoft Teams, fields **Microsoft App
   ID**, **App Client Secret**, **Tenant ID**, **Bot ID**, **Bot Service URL**.
5. **Instagram** — Integrations → Instagram, fields **Access Token**, **Facebook
   Page ID**, **Instagram Account ID**, **App Secret**, **Webhook Verify Token**.
6. **BotModels** — Settings → Media enables it; the endpoint is derived by the
   installer.

A bot's assistant and CRM toggles (for example `crm-enabled`, the
`attendant-*` switches) live in Settings → Agent, not in this file.

## Auto-Managed Services

The following services take their credentials from Vault at boot; the Directory
service (Zitadel) is identity only.

| Service | Managed by |
|---------|------------|
| PostgreSQL | `secret/gbo/tables` in Vault |
| S3-Compatible Storage | `secret/gbo/drive` in Vault ([backends](../02-architecture-packages/gbdrive.md#backends-and-credentials)) |
| Cache | `secret/gbo/cache` in Vault |
| Stalwart Email | `secret/gbo/email` in Vault; user accounts in Zitadel |

You do **not** need to configure these services manually; the installer writes
the secrets and botserver reads them at boot.

## Security Notes

1. **Never hardcode credentials** — connect the provider in the Integrations app; the secret is written to that connection's Vault entry
2. **Rotate keys regularly** — save the new value in Integrations; a channel that reads at request time (Telegram, Teams, Instagram) picks it up on the next delivery, and the WhatsApp router needs a restart
3. **Use least privilege** — only grant permissions needed by the bot
4. **Audit access** — Monitor external API usage through logs
5. **Infrastructure credentials** — Managed automatically by Directory service

## Inbound Channel Webhooks

Chat platforms deliver messages by posting to the bot server from their own
infrastructure, with no token of ours to present. Three registrations are
required for every such route, and missing any one of them makes the channel
silently unreachable:

1. an **anonymous auth path** (the middleware otherwise answers `401`),
2. a **CSRF exemption** (external POSTs cannot carry a CSRF token),
3. an **anonymous RBAC route permission** (an unmatched `/api/...` path is
   denied outright).

The routes, their handlers and the documented credential resolution are:

| Channel | Inbound route | Handler auth |
|---------|---------------|--------------|
| Telegram | `POST /webhook/telegram` | the connection's **Webhook Secret** (`X-Telegram-Bot-Api-Secret-Token`) |
| Teams | `POST /api/msteams/messages` | Bot Framework JWT (`Authorization: Bearer`) or outgoing-webhook `HMAC` |
| Instagram | `GET/POST /api/instagram/webhook` | verification token (`hub.verify_token`) + payload signature |
| WhatsApp | `GET/POST /api/whatsapp/webhook` | Meta verify token (`hub.verify_token`) on GET, `X-Hub-Signature-256` on POST |

Channels addressed directly (outside `/api`) also need a proxy route in the UI
server, which is what `/webhook/*path` provides.

## See Also

- [Telegram Channel](./telegram-channel.md) - Setup, media ingestion, troubleshooting
- [Teams Channel](./teams-channel.md) - Teams app credentials and activities
- [Service Catalog](./catalog.md) - Detailed service documentation
- [LLM Providers](./llm-providers.md) - AI model configuration
- [Weather API](./weather.md) - Weather service setup
- [Channel Integrations](./channels.md) - Messaging platform setup
- [Storage Services](../02-architecture-packages/gbdrive.md) - S3-compatible storage
- [Directory Services](./directory.md) - User authentication

## More pages in this chapter

- [Console Module (XtreeUI)](./console.md)
- [Attendance Queue Module](./attendance-queue.md)
- [Hosting, DNS, and MDA Integration](./hosting-dns.md)
## Related

- [Sessions and channels](../01-getting-started/sessions.md) — how a conversation is bound to a channel
- [Environment variables](../10-configuration-deployment/environment-variables.md) — why channel credentials live in Vault, not `.env`
- [LLM providers](./llm-providers.md) — the model host behind each channel
