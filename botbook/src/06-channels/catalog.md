# Service Catalog 🟡 BETA

This page covers the **LLM, storage, directory and messaging services** General
Bots talks to. The provider integrations the Integrations app offers (auth
style, credential fields and the action each provider advertises) are generated
separately in the [connector catalog](./connectors/index.md) — do not duplicate
that list here.

## LLM Providers

### OpenAI

| Property | Value |
|----------|-------|
| **Service URL** | `https://api.openai.com/v1` |
| **Config Key** | `llm-provider=openai` |
| **API Key Config** | `llm-key` (stored in Vault) |
| **Documentation** | [platform.openai.com/docs](https://platform.openai.com/docs) |
| **BASIC Keywords** | `LLM` |
| **Supported Models** | `gpt-5`, `gpt-oss-120b`, `gpt-oss-20b` |

### Groq

| Property | Value |
|----------|-------|
| **Service URL** | `https://api.groq.com/openai/v1` |
| **Config Key** | `llm-provider=groq` |
| **API Key Config** | `llm-key` (stored in Vault) |
| **Documentation** | [console.groq.com/docs](https://console.groq.com/docs) |
| **BASIC Keywords** | `LLM` |
| **Supported Models** | `llama-4-scout`, `llama-4-maverick`, `qwen3`, `mixtral-8x22b` |

### Anthropic

| Property | Value |
|----------|-------|
| **Service URL** | `https://api.anthropic.com/v1` |
| **Config Key** | `llm-provider=anthropic` |
| **API Key Config** | `llm-key` (stored in Vault) |
| **Documentation** | [docs.anthropic.com](https://docs.anthropic.com) |
| **BASIC Keywords** | `LLM` |
| **Supported Models** | `claude-opus-4.5`, `claude-sonnet-4.5` |

### Azure OpenAI

| Property | Value |
|----------|-------|
| **Service URL** | `https://{resource}.openai.azure.com/` |
| **Config Key** | `llm-provider=azure` |
| **API Key Config** | `llm-key` (stored in Vault) |
| **Documentation** | [learn.microsoft.com/azure/ai-services/openai](https://learn.microsoft.com/azure/ai-services/openai) |
| **BASIC Keywords** | `LLM` |

### Google (Gemini)

| Property | Value |
|----------|-------|
| **Service URL** | `https://generativelanguage.googleapis.com/v1` |
| **Config Key** | `llm-provider=google` |
| **API Key Config** | `llm-key` (stored in Vault) |
| **Documentation** | [ai.google.dev/docs](https://ai.google.dev/docs) |
| **BASIC Keywords** | `LLM` |
| **Supported Models** | `gemini-3-pro`, `gemini-2.5-pro`, `gemini-2.5-flash` |

### xAI (Grok)

| Property | Value |
|----------|-------|
| **Service URL** | `https://api.x.ai/v1` |
| **Config Key** | `llm-provider=xai` |
| **API Key Config** | `llm-key` (stored in Vault) |
| **Documentation** | [docs.x.ai](https://docs.x.ai) |
| **BASIC Keywords** | `LLM` |
| **Supported Models** | `grok-4` |

### DeepSeek

| Property | Value |
|----------|-------|
| **Service URL** | `https://api.deepseek.com/v1` |
| **Config Key** | `llm-provider=deepseek` |
| **API Key Config** | `llm-key` (stored in Vault) |
| **Documentation** | [platform.deepseek.com/docs](https://platform.deepseek.com/docs) |
| **BASIC Keywords** | `LLM` |
| **Supported Models** | `deepseek-v3.1`, `deepseek-r3` |

### Mistral AI

| Property | Value |
|----------|-------|
| **Service URL** | `https://api.mistral.ai/v1` |
| **Config Key** | `llm-provider=mistral` |
| **API Key Config** | `llm-key` (stored in Vault) |
| **Documentation** | [docs.mistral.ai](https://docs.mistral.ai) |
| **BASIC Keywords** | `LLM` |
| **Supported Models** | `mixtral-8x22b` |

---

## Weather Services

### OpenWeatherMap

| Property | Value |
|----------|-------|
| **Service URL** | `https://api.openweathermap.org/data/2.5` |
| **Integrations field** | Weather → **API Key** (stored in the connection's Vault entry) |
| **Documentation** | [openweathermap.org/api](https://openweathermap.org/api) |
| **BASIC Keywords** | `WEATHER` |
| **Free Tier** | 1,000 calls/day |
| **Required Plan** | Free or higher |

**Example Usage:**
```basic
weather = WEATHER "Seattle"
TALK weather
```

---

## Messaging Channels

### WhatsApp Business API

| Property | Value |
|----------|-------|
| **Service URL** | `https://graph.facebook.com/v21.0` (override with the connection's **Graph API Base URL**) |
| **Integrations fields** | WhatsApp Business → **Access Token**, **Webhook Verify Token**, **App Secret** (Vault) and **Phone Number ID**, **WABA ID**, **Graph API Base URL** (connection row) |
| **Documentation** | [developers.facebook.com/docs/whatsapp](https://developers.facebook.com/docs/whatsapp) |
| **BASIC Keywords** | none for outbound; reply with `TALK` or call `POST /api/whatsapp/send` |
| **Webhook URL** | `/api/whatsapp/webhook` |

### Microsoft Teams

| Property | Value |
|----------|-------|
| **Service URL** | `https://smba.trafficmanager.net/apis` |
| **Integrations fields** | Microsoft Teams → **Microsoft App ID**, **App Client Secret** (Vault), **Tenant ID**, **Bot ID**, **Bot Service URL** |
| **Documentation** | [learn.microsoft.com/microsoftteams/platform](https://learn.microsoft.com/microsoftteams/platform) |
| **BASIC Keywords** | `SEND TEAMS`, `SEND FILE` (Teams) |
| **Webhook URL** | `/api/msteams/messages` (Bot Framework JWT or outgoing-webhook HMAC) |

### Instagram Messaging

| Property | Value |
|----------|-------|
| **Service URL** | `https://graph.facebook.com/v17.0` |
| **Integrations fields** | Instagram → **Access Token**, **App Secret** (POST HMAC), **Webhook Verify Token** (handshake) in Vault; **Facebook Page ID**, **Instagram Account ID** on the connection row |
| **Documentation** | [developers.facebook.com/docs/instagram-api](https://developers.facebook.com/docs/instagram-api) |
| **BASIC Keywords** | `SEND INSTAGRAM` |
| **Webhook URL** | `/api/instagram/webhook` (POST requires `X-Hub-Signature-256`; an empty **App Secret** refuses every delivery) |

### Telegram

| Property | Value |
|----------|-------|
| **Service URL** | `https://api.telegram.org/bot{token}` |
| **Integrations fields** | Telegram → **Bot Token**, **Webhook Secret** (both stored in Vault) |
| **Documentation** | [core.telegram.org/bots/api](https://core.telegram.org/bots/api) |
| **BASIC Keywords** | `SEND TELEGRAM` |
| **Webhook URL** | `/webhook/telegram`, `/webhook/telegram/{bot_name}` (secret token mandatory; an empty **Webhook Secret** refuses every delivery) |

---

## Storage Services

### S3-Compatible Storage

General Bots uses S3-compatible object storage. Configuration is **automatically managed** by the Directory service (Zitadel).

| Property | Value |
|----------|-------|
| **Local Default** | OtterIO on port 9000 |
| **Management** | Directory service (automatic) |
| **Console Port** | 9001 (when using OtterIO) |
| **BASIC Keywords** | `GET` (file retrieval) |

**Compatible Services:**
- OtterIO (default local installation)
- Backblaze B2
- Wasabi
- DigitalOcean Spaces
- Cloudflare R2
- Any S3-compatible provider

Storage credentials are provisioned and rotated automatically by the Directory service. No manual configuration required.

---

## Directory Services

### Zitadel (Identity Provider)

| Property | Value |
|----------|-------|
| **Local Default** | Port 8080 |
| **Environment Variables** | `DIRECTORY_URL`, `DIRECTORY_CLIENT_ID`, `DIRECTORY_CLIENT_SECRET` |
| **Documentation** | [zitadel.com/docs](https://zitadel.com/docs) |
| **Purpose** | User authentication, SSO, OAuth2/OIDC, service credential management |

The Directory service manages:
- User authentication
- Service credentials (database, storage, cache)
- OAuth applications
- Role-based access control

---

## Email Services

### Stalwart Mail Server

| Property | Value |
|----------|-------|
| **Ports** | 25 (SMTP), 993 (IMAPS), 587 (Submission) |
| **Management** | Directory service (automatic) |
| **Documentation** | [stalw.art/docs](https://stalw.art/docs) |
| **BASIC Keywords** | `SEND MAIL` |

Email accounts are created and managed through the Directory service.

### External IMAP/SMTP

| Property | Value |
|----------|-------|
| **Config Keys** | none — the bundled mail server owns relay configuration |
| **BASIC Keywords** | `SEND MAIL` |
| **Supported Providers** | Gmail, Outlook, custom SMTP/IMAP |

An earlier revision of this page showed a `smtp-server` / `imap-server` example;
those keys are not read by the server. Outbound mail is handed to the bundled mail
server, whose relay configuration is its own, and relay credentials live in
Vault.

---

## Local Services (BotModels)

### Image Generation

| Property | Value |
|----------|-------|
| **Service URL** | `http://localhost:5000` (default) |
| **Config Keys** | `botmodels-enabled`, `botmodels-url` |
| **BASIC Keywords** | `IMAGE` |
| **Requires** | BotModels service running |

### Video Generation

| Property | Value |
|----------|-------|
| **Service URL** | `http://localhost:5000` (default) |
| **Config Keys** | `botmodels-enabled`, `botmodels-url` |
| **BASIC Keywords** | `VIDEO` |
| **Requires** | BotModels service running, GPU recommended |

### Audio Generation (TTS)

| Property | Value |
|----------|-------|
| **Service URL** | `http://localhost:5000` (default) |
| **Config Keys** | `botmodels-enabled`, `botmodels-url` |
| **BASIC Keywords** | `AUDIO` |
| **Requires** | BotModels service running |

### Vision/Captioning

| Property | Value |
|----------|-------|
| **Service URL** | `http://localhost:5000` (default) |
| **Config Keys** | `botmodels-enabled`, `botmodels-url` |
| **BASIC Keywords** | `SEE` |
| **Requires** | BotModels service running |

---

## Internal Services

These services are deployed locally as part of the General Bots stack. All are managed by the Directory service:

| Service | Default Port | Purpose | Management |
|---------|-------------|---------|------------|
| PostgreSQL | 5432 | Primary database | Vault |
| Qdrant | 6333 | Vector storage for KB | Vault |
| Cache | 6379 | Caching | Vault |
| Stalwart | 25, 993 | Email server (optional) | Vault |
| BotModels | 5000 | AI model inference | Settings → Media (`botmodels-enabled`); endpoint derived by the installer |

---

## Service Health Checks

All services can be checked via the monitoring API:

```
GET /api/monitoring/services
```

Response includes status for all configured external services.

---

## Troubleshooting

### Common Issues

1. **API Key Invalid** - Verify the key on the provider's page in **Integrations**, ensure no trailing whitespace
2. **Rate Limited** - Check service quotas, implement caching with `SET BOT MEMORY`
3. **Connection Timeout** - Verify network access to external URLs
4. **Service Unavailable** - Check service status pages

### Debug Logging

Enable trace logging to see external API calls:

```bash
RUST_LOG=trace ./botserver
```
