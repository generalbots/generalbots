# Chapter 6: Channels & Connectivity 🟡 BETA

This chapter catalogs all external services that General Bots integrates with.

## Overview

General Bots connects to external services for extended functionality. All service credentials should be stored in `config.csv` within the bot's `.gbot` folder - never hardcoded in scripts.

Infrastructure services (database, storage, cache) take their credentials from
Vault; the Directory service (Zitadel) is identity only and does not provision
storage.

## Service Categories

| Category | Services | Configuration Location |
|----------|----------|----------------------|
| LLM Providers | OpenAI, Groq, Anthropic, Azure OpenAI | `config.csv` |
| Weather | OpenWeatherMap | `config.csv` |
| Messaging Channels | WhatsApp, Teams, Instagram, Telegram | `config.csv` |
| Storage | S3-Compatible (OtterIO, etc.) | Vault (automatic) |
| Directory | Zitadel | `VAULT_*` environment variables |
| Email | Stalwart / IMAP/SMTP | Vault (automatic) |
| Calendar | CalDAV servers | `config.csv` |
| Database | PostgreSQL | Vault (automatic) |
| Cache | Redis-compatible | Vault (automatic) |

## Quick Reference

### BASIC Keywords That Call External Services

| Keyword | Service | Config Key |
|---------|---------|-----------|
| `LLM` | LLM Provider | `llm-provider`, `llm-key` |
| `WEATHER` | OpenWeatherMap | `weather-api-key` |
| `SEND MAIL` | SMTP Server | Managed by Directory service |
| `TALK` (channel reply), `POST /api/whatsapp/send` | WhatsApp Cloud API | Vault `whatsapp_api_key`, `config.csv` `whatsapp-phone-number-id` |
| `SEND TEAMS` | Microsoft Teams | `teams-app-id`, `teams-app-password` |
| `SEND INSTAGRAM` | Instagram Graph API | `instagram-access-token`, `instagram-page-id` |
| `GET` (with http/https URL) | Any HTTP endpoint | N/A |
| `IMAGE` | BotModels (local) | `botmodels-enabled`, `botmodels-url` |
| `VIDEO` | BotModels (local) | `botmodels-enabled`, `botmodels-url` |
| `AUDIO` | BotModels (local) | `botmodels-enabled`, `botmodels-url` |
| `SEE` | BotModels (local) | `botmodels-enabled`, `botmodels-url` |
| `FIND` | Qdrant (local) | Internal service |
| `USE WEBSITE` | Web crawling | N/A |

## Service Configuration Template

Add these to your `config.csv`:

```csv
key,value
llm-provider,openai
llm-api-key,YOUR_API_KEY
llm-model,claude-sonnet-4.5
weather-api-key,YOUR_OPENWEATHERMAP_KEY
whatsapp-phone-number-id,YOUR_PHONE_ID
teams-app-id,YOUR_TEAMS_APP_ID
teams-app-password,YOUR_TEAMS_PASSWORD
instagram-access-token,YOUR_INSTAGRAM_TOKEN
instagram-page-id,YOUR_PAGE_ID
botmodels-enabled,true
botmodels-url,http://localhost:5000

# Human Handoff / CRM Features
crm-enabled,true
attendant-llm-tips,true
attendant-polish-message,true
attendant-smart-replies,true
attendant-auto-summary,true
attendant-sentiment-analysis,true
```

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

1. **Never hardcode credentials** - Always use `config.csv` or `GET BOT MEMORY`
2. **Rotate keys regularly** - Update `config.csv` and restart the bot
3. **Use least privilege** - Only grant permissions needed by the bot
4. **Audit access** - Monitor external API usage through logs
5. **Infrastructure credentials** - Managed automatically by Directory service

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
| Telegram | `POST /webhook/telegram` | optional `telegram-webhook-secret` (`X-Telegram-Bot-Api-Secret-Token`) |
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
