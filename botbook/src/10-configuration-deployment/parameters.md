# Configuration Parameters 🟡 BETA

The keys on this page are the ones the retired `config.csv` carried. That file is
no longer a configuration surface: it is imported once per bot and then ignored.
The owner of every key — a Settings screen, an integration with the secret in
Vault, a `.gbot` prompt file, the bot record or the installer — is listed in
[Where Each Setting Lives Now](./config-csv.md) and in the full
[key table](../02-architecture-packages/gbot.md#where-each-setting-lives-now).

The sections below are kept for audit: they record what each key meant and its
default. Every provider credential on this page now names the **Integrations →
provider → field** that owns it: the form renders the provider's `auth.fields`,
saves through `PUT /api/bots/:id/integration-connections`, and stores the
secret-shaped fields in that connection's Vault entry
(`botintegrations/src/runtime_credentials.rs`).

The `csv` blocks below reproduce the retired file's syntax so an old file can be
read, not so a value can be set: the importer ran once per bot and nothing
re-reads the file afterwards (epic #3233).

## Table of Contents

- [Server Parameters](#server-parameters)
  - [Web Server](#web-server)
  - [MCP Server](#mcp-server)
- [LLM Parameters](#llm-parameters)
  - [Core LLM Settings](#core-llm-settings)
  - [LLM Cache](#llm-cache)
  - [Embedded LLM Server](#embedded-llm-server)
  - [Hardware-Specific LLM Tuning](#hardware-specific-llm-tuning)
- [Embedding Parameters](#embedding-parameters)
- [Email Parameters](#email-parameters)
  - [Email Read Tracking](#email-read-tracking)
- [Theme Parameters](#theme-parameters)
- [Custom Database Parameters](#custom-database-parameters)
- [Website Crawling Parameters](#website-crawling-parameters)
- [Image Generator Parameters](#image-generator-parameters)
- [Video Generator Parameters](#video-generator-parameters)
- [BotModels Service Parameters](#botmodels-service-parameters)
- [Generator Parameters](#generator-parameters)
- [Teams Channel Parameters](#teams-channel-parameters)
- [SMS Parameters](#sms-parameters)
  - [Twilio Parameters](#twilio-parameters)
  - [AWS SNS Parameters](#aws-sns-parameters)
  - [Vonage (Nexmo) Parameters](#vonage-nexmo-parameters)
  - [MessageBird Parameters](#messagebird-parameters)
  - [Custom Provider Parameters](#custom-provider-parameters)
  - [Example: Twilio Configuration](#example-twilio-configuration)
  - [Example: AWS SNS Configuration](#example-aws-sns-configuration)
- [WhatsApp Parameters](#whatsapp-parameters)
  - [Example: WhatsApp Configuration](#example-whatsapp-configuration)
- [Multi-Agent Parameters](#multi-agent-parameters)
  - [Agent-to-Agent (A2A) Communication](#agent-to-agent-a2a-communication)
  - [Bot Reflection](#bot-reflection)
- [Memory Parameters](#memory-parameters)
  - [User Memory (Cross-Bot)](#user-memory-cross-bot)
  - [Episodic Memory (Context Compaction)](#episodic-memory-context-compaction)
- [Model Routing Parameters](#model-routing-parameters)
  - [Multi-Model Example](#multi-model-example)
- [Retrieval Parameters](#retrieval-parameters)
  - [Retrieval keys that have no effect](#retrieval-keys-that-have-no-effect)
  - [Selecting a mode](#selecting-a-mode)
- [Code Sandbox Parameters](#code-sandbox-parameters)
  - [Example: Python Sandbox (Vault fields)](#example-python-sandbox-vault-fields)
- [SSE Streaming Parameters](#sse-streaming-parameters)
- [Parameter Types](#parameter-types)
  - [Boolean](#boolean)
  - [Number](#number)
  - [Float](#float)
  - [Path](#path)
  - [URL](#url)
  - [String](#string)
  - [Email](#email)
  - [Hex Color](#hex-color)
  - [Semicolon-separated](#semicolon-separated)
  - [Comma-separated](#comma-separated)
- [Required vs Optional](#required-vs-optional)
  - [Always Required](#always-required)
  - [Required for Features](#required-for-features)
- [Configuration Precedence](#configuration-precedence)
- [Special Values](#special-values)
- [Performance Tuning](#performance-tuning)
  - [For Local Models](#for-local-models)
  - [For Production](#for-production)
  - [For Low Memory](#for-low-memory)
  - [For Multi-Agent Systems](#for-multi-agent-systems)
  - [For Retrieval Quality](#for-retrieval-quality)
  - [For Lower Retrieval Latency](#for-lower-retrieval-latency)
  - [For Code Execution](#for-code-execution)
- [Validation Rules](#validation-rules)

## Server Parameters

### Web Server
| Parameter | Description | Default | Type |
|-----------|-------------|---------|------|
| `server-host` | Server bind address | `0.0.0.0` | IP address |
| `server-port` | Server listen port | `8080` | Number (1-65535) |
| `sites-root` | Generated sites directory | `/tmp` | Path |

### MCP Server
| Parameter | Description | Default | Type |
|-----------|-------------|---------|------|
| `mcp-server` | Enable MCP protocol server | `false` | Boolean |

## LLM Parameters

### Core LLM Settings
| Parameter | Description | Default | Type |
|-----------|-------------|---------|------|
| `llm-key` | API key for LLM service | `none` | String |
| `llm-url` | LLM service endpoint | `http://localhost:8081` | URL |
| `llm-model` | Model path or identifier | Required | Path/String |
| `llm-models` | Available model aliases for routing | `default` | Semicolon-separated |

### LLM Cache
| Parameter | Description | Default | Type |
|-----------|-------------|---------|------|
| `llm-cache` | Enable response caching | `false` | Boolean |
| `llm-cache-ttl` | Cache time-to-live | `3600` | Seconds |
| `llm-cache-semantic` | Semantic similarity cache | `false` | Boolean |
| `llm-cache-threshold` | Similarity threshold | `0.85` | Float (0-1) |

### Embedded LLM Server
| Parameter | Description | Default | Type |
|-----------|-------------|---------|------|
| `llm-server` | Run embedded server | `false` | Boolean |
| `llm-server-path` | Server binary path | `botserver-stack/bin/llm/build/bin` | Path |
| `llm-server-path` | Server binary directory | `botserver-stack/bin/llm/build/bin` | Path |
| `llm-server-gpu-layers` | GPU offload layers | `0` | Number |
| `llm-server-n-moe` | MoE experts count | `0` | Number |
| `llm-server-ctx-size` | Context size | `4096` | Tokens |
| `llm-server-n-predict` | Max predictions | `1024` | Tokens |
| `llm-server-parallel` | Parallel requests | `6` | Number |
| `llm-server-cont-batching` | Continuous batching | `true` | Boolean |
| `llm-server-mlock` | Lock in memory | `false` | Boolean |
| `llm-server-no-mmap` | Disable mmap | `false` | Boolean |
| `llm-server-reasoning-format` | Reasoning output format for llama.cpp | `none` | String |

### Hardware-Specific LLM Tuning

#### For RTX 3090 (24GB VRAM)
You can run impressive models with proper configuration:
- **DeepSeek-R3-Distill-Qwen-7B**: Set `llm-server-gpu-layers` to 35-40
- **Qwen2.5-32B-Instruct (Q4_K_M)**: Fits with `llm-server-gpu-layers` to 40-45
- **DeepSeek-V3 (with MoE)**: Set `llm-server-n-moe` to 2-4 to run even 120B models! MoE only loads active experts
- **Optimization**: Use `llm-server-ctx-size` of 8192 for longer contexts

#### For RTX 4070/4070Ti (12-16GB VRAM)  
Mid-range cards work great with quantized models:
- **Qwen2.5-14B (Q4_K_M)**: Set `llm-server-gpu-layers` to 25-30
- **DeepSeek-R3-Distill-Llama-8B**: Fully fits with layers at 32
- **Tips**: Keep `llm-server-ctx-size` at 4096 to save VRAM

#### For CPU-Only (No GPU)
Modern CPUs can still run capable models:
- **DeepSeek-R3-Distill-Qwen-1.5B**: Fast on CPU, great for testing
- **Phi-3-mini (3.8B)**: Excellent CPU performance
- **Settings**: Set `llm-server-mlock` to `true` to prevent swapping
- **Parallel**: Increase `llm-server-parallel` to CPU cores -2

#### Recommended Models (GGUF Format)
- **Best Overall**: DeepSeek-R3-Distill series (1.5B to 70B)
- **Best Small**: Qwen2.5-3B-Instruct-Q5_K_M
- **Best Medium**: DeepSeek-R3-Distill-Qwen-14B-Q4_K_M  
- **Best Large**: DeepSeek-V3, Qwen2.5-32B, or GPT2-120B-GGUF (with MoE enabled)

**Pro Tip**: The `llm-server-n-moe` parameter is magic for large models - it enables Mixture of Experts, letting you run 120B+ models on consumer hardware by only loading the experts needed for each token!

#### Local vs Cloud: A Practical Note

General Bots excels at local deployment - you own your hardware, your data stays private, and there are no recurring costs. However, if you need cloud inference:

**Groq is the speed champion** - They use custom LPU (Language Processing Unit) chips instead of GPUs, delivering 10x faster inference than traditional cloud providers. Their hardware is purpose-built for transformers, avoiding the general-purpose overhead of NVIDIA GPUs.

This isn't about market competition - it's about architecture. NVIDIA GPUs are designed for many tasks, while Groq's chips do one thing incredibly well: transformer inference. If speed matters and you're using cloud, Groq is currently the fastest option available.

For local deployment, stick with General Bots and the configurations above. For cloud bursts or when you need extreme speed, consider Groq's API with these settings:
```csv
llm-url,https://api.groq.com/openai/v1
llm-key,your-groq-api-key
llm-model,mixtral-8x7b-32768
```

## Embedding Parameters

| Parameter | Description | Default | Type |
|-----------|-------------|---------|------|
| `embedding-url` | Embedding service endpoint | `http://localhost:8082` | URL |
| `embedding-model` | Embedding model path | Required for KB | Path |

## Email Parameters

There are **no `email-*` delivery settings**. Outbound mail is handed to the
bundled mail server, which owns the relay configuration; the platform does not
read SMTP host, port, user or password from bot configuration. An earlier
revision of this page listed `email-from`, `email-server`, `email-port`,
`email-user`, `email-pass`, `email-username` and `email-password` — none of them
are read by the server, and setting them has no effect. SMTP credentials belong to
the mail server's own configuration, and secrets live in Vault.

| Parameter | Description | Default | Type |
|-----------|-------------|---------|------|
| `email-read-pixel` | Enable read tracking pixel in HTML emails | `false` | Boolean |

### Email Read Tracking

When `email-read-pixel` is enabled, a 1x1 transparent tracking pixel is automatically injected into HTML emails sent via the API. This allows you to:

- Track when emails are opened
- See how many times an email was opened
- Get the approximate location (IP) and device (user agent) of the reader

**API Endpoints for tracking:**

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/email/tracking/pixel/{tracking_id}` | GET | Serves the tracking pixel (called by email client) |
| `/api/email/tracking/status/{tracking_id}` | GET | Get read status for a specific email |
| `/api/email/tracking/list` | GET | List all sent emails with tracking status |
| `/api/email/tracking/stats` | GET | Get overall tracking statistics |

**Example configuration:**
```csv
email-read-pixel,true
server-url,https://yourdomain.com
```

**Note:** The `server-url` parameter is used to generate the tracking pixel URL. Make sure it's accessible from the recipient's email client.

**Privacy considerations:** Email tracking should be used responsibly. Consider disclosing tracking in your email footer for transparency.

## Theme Parameters

| Parameter | Description | Default | Type |
|-----------|-------------|---------|------|
| `theme-color1` | Primary color | Not set | Hex color |
| `theme-color2` | Secondary color | Not set | Hex color |
| `theme-logo` | Logo URL | Not set | URL |
| `theme-title` | Bot display title | Not set | String |
| `bot-name` | Bot display name | Not set | String |
| `welcome-message` | Initial greeting message | Not set | String |

## Custom Database Parameters

These parameters configure external database connections for use with BASIC keywords like MariaDB/MySQL connections.

| Parameter | Description | Default | Type |
|-----------|-------------|---------|------|
| `custom-server` | Database server hostname | `localhost` | Hostname |
| `custom-port` | Database port | `5432` | Number |
| `custom-database` | Database name | Not set | String |
| `custom-username` | Database user | Not set | String |
| `custom-password` | Database password | Not set | String |

## Website Crawling Parameters

| Parameter | Description | Default | Type |
|-----------|-------------|---------|------|
| `website-expires` | Cache expiration for crawled content | `1d` | Duration |
| `website-max-depth` | Maximum crawl depth | `3` | Number |
| `website-max-pages` | Maximum pages to crawl | `100` | Number |

## Image Generator Parameters

| Parameter | Description | Default | Type |
|-----------|-------------|---------|------|
| `image-generator-model` | Diffusion model path | Not set | Path |
| `image-generator-steps` | Inference steps | `4` | Number |
| `image-generator-width` | Output width | `512` | Pixels |
| `image-generator-height` | Output height | `512` | Pixels |
| `image-generator-gpu-layers` | GPU offload layers | `20` | Number |
| `image-generator-batch-size` | Batch size | `1` | Number |

## Video Generator Parameters

| Parameter | Description | Default | Type |
|-----------|-------------|---------|------|
| `video-generator-model` | Video model path | Not set | Path |
| `video-generator-frames` | Frames to generate | `24` | Number |
| `video-generator-fps` | Frames per second | `8` | Number |
| `video-generator-width` | Output width | `320` | Pixels |
| `video-generator-height` | Output height | `576` | Pixels |
| `video-generator-gpu-layers` | GPU offload layers | `15` | Number |
| `video-generator-batch-size` | Batch size | `1` | Number |

## BotModels Service Parameters

| Parameter | Description | Default | Type |
|-----------|-------------|---------|------|
| `botmodels-enabled` | Enable BotModels service | `true` | Boolean |
| `botmodels-host` | BotModels bind address | `127.0.0.1` | IP address |
| `botmodels-port` | BotModels port | `8085` | Number |

## Generator Parameters

| Parameter | Description | Default | Type |
|-----------|-------------|---------|------|
| `default-generator` | Default content generator | `all` | String |

## Teams Channel Parameters

The five values the Teams adapter reads are the fields of the Microsoft Teams
connection in the Integrations app
(`botserver/src/apps/integration_catalog/auth_channels.rs:161-203`):

| Integrations field | Purpose | Required |
|---|---|---|
| **Microsoft App ID** (`app_id`) | Azure Bot registration; also the `aud` of every inbound Bot Framework token | yes |
| **App Client Secret** (`app_password`) | Client secret of that registration — stored in Vault | yes |
| **Tenant ID** (`tenant_id`) | Single-tenant registrations; empty means multi-tenant | no |
| **Bot ID** (`bot_id`) | Bot identity in activity payloads; defaults to the app id | no |
| **Bot Service URL** (`service_url`) | Bot Framework endpoint; defaults to `https://smba.trafficmanager.net` | no |

The connection row keeps `app_id`, `tenant_id`, `bot_id` and `service_url`; the
client secret is written to the connection's Vault entry
(`botintegrations/src/runtime_credentials.rs:97-101`). The outgoing-webhook token
`teams-security-token` is not one of these fields — see
[Teams Channel](../06-channels/teams-channel.md#configuration).

## SMS Parameters

| Parameter | Description | Default | Type |
|-----------|-------------|---------|------|
| `sms-provider` | Active SMS provider, read by `SEND SMS` from the bot's configuration row; no Settings screen writes it | `twilio` when unset | String |
| `sms-default-priority` | Priority applied to an outbound message that names none | `normal` when unset | String |

There is no fallback-provider setting: a failed send fails, and it is not retried
against a second provider (`botbasic_comms/src/keywords/sms/register_send_sms_full_keyword.rs:190-250`).

Each provider's credentials are the fields of its own Integrations connection.
The connection row keeps the ids and sender numbers; the secret-shaped fields
live in its Vault entry.

### Twilio Parameters

| Integrations field | Purpose | Required |
|---|---|---|
| **Account SID** (`account_sid`) | `AC…` identifier from the Twilio console | yes |
| **Auth Token** (`auth_token`) | Signs every REST call — stored in Vault | yes |
| **From Number** (`from_number`) | Verified sender number in E.164 format | yes |

No other `twilio-*` key is read: the send posts to `…/Accounts/{sid}/Messages.json`
with `To`, `From` and `Body` only, so a Messaging Service SID and a status
callback URL are not settings (`botbasic_comms/src/keywords/sms/send_via_twilio.rs:38-68`).

### AWS SNS Parameters

| Integrations field | Purpose | Required |
|---|---|---|
| **Access Key ID** (`access_key_id`) | IAM key that signs the SNS request — stored in Vault | yes |
| **Secret Access Key** (`secret_access_key`) | Matching secret — stored in Vault | yes |
| **Region** (`region`) | SNS region, for example `us-east-1` | no (`us-east-1`) |

There is no sender-id or message-type key: `AWS.SNS.SMS.SMSType` is derived from
the message priority — `high` and `urgent` send `Transactional`, everything else
`Promotional` (`send_via_twilio.rs:95-103`).

### Vonage (Nexmo) Parameters

| Integrations field | Purpose | Required |
|---|---|---|
| **API Key** (`api_key`) | Vonage API key — stored in Vault | yes |
| **API Secret** (`api_secret`) | Matching secret — stored in Vault | yes |
| **From Number** (`from_number`) | Sender number or alphanumeric id | yes |

A delivery-receipt URL and a client reference are not configuration keys; the
send posts `api_key`, `api_secret`, `to`, `from` and `text` only
(`send_via_twilio.rs:141-175`).

### MessageBird Parameters

| Integrations field | Purpose | Required |
|---|---|---|
| **API Key** (`api_key`) | Restricted access key — stored in Vault | yes |
| **Originator** (`originator`) | Sender name or number (max 11 alphanumeric characters) | yes |

No status-report URL, validity or gateway key is read
(`send_via_twilio.rs:190-225`).

### Custom Provider Parameters

**Not implemented as documented.** The `sms-custom-*` keys (`sms-custom-url`,
`sms-custom-method`, `sms-custom-body-template`, `sms-custom-auth-header`,
`sms-custom-from`) do not exist in the code. An unrecognised provider name is
instead treated as a webhook name and reads `{name}-webhook-url` and
`{name}-api-key` from the bot's configuration row
(`botbasic_comms/src/keywords/sms/send_via_twilio.rs:226-260`); no form writes
those keys. Use one of the supported providers above.

### Example: Twilio Configuration

1. Open **Integrations**, choose **Twilio**, and fill **Account SID**, **Auth
   Token** and **From Number** in the connect form.
2. Save with **Connect securely** — the Auth Token goes to the connection's Vault
   entry, the SID and the number to the connection row.
3. Set `sms-provider` to `twilio` in the bot's configuration row (it is the
   default when unset).

### Example: AWS SNS Configuration

1. Open **Integrations**, choose **AWS**, and fill **Access Key ID**, **Secret
   Access Key** and **Region**.
2. Save with **Connect securely**.
3. Set `sms-provider` to `aws` (or `aws_sns`/`sns`) in the bot's configuration
   row.

See [SMS Provider Configuration](./sms-providers.md) for detailed setup instructions.

## WhatsApp Parameters

The six values are the fields of the WhatsApp Business connection in the
Integrations app (`botserver/src/apps/integration_catalog/auth_channels.rs:92-143`).
The adapter still asks for the legacy key names, which
`runtime_credentials::read_legacy_key` translates to these fields.

| Integrations field | Description | Default |
|-----------|-------------|---------|
| **Access Token** (`api_key`, legacy `whatsapp_api_key`/`whatsapp-api-key`) | Bearer token from a Meta System User — stored in Vault | not set |
| **Webhook Verify Token** (`verify_token`, legacy `whatsapp_verify_token`) | Expected `hub.verify_token` on the handshake — stored in Vault | not set |
| **App Secret** (`app_secret`, legacy `whatsapp_app_secret`) | HMAC key for `X-Hub-Signature-256` — stored in Vault | not set |
| **Phone Number ID** (`phone_number_id`, legacy `whatsapp_phone_number_id`) | Phone number id used in the Graph URL; also binds a delivery to a bot | not set |
| **WABA ID** (`business_account_id`, legacy `whatsapp_business_account_id`) | WhatsApp Business Account id | not set |
| **Graph API Base URL** (`api_url`, legacy `whatsapp_api_url`) | Graph base URL, which carries the API version | `https://graph.facebook.com/v21.0` |

The three secret-shaped fields are written to the connection's Vault entry; the
two ids and the base URL go to the connection row's `configuration` object
(`botintegrations/src/runtime_credentials.rs:168-213`). No WhatsApp value is read
from `bot_configuration`, the environment or the retired file.

### Example: WhatsApp Configuration

1. Open **Integrations**, choose **WhatsApp Business**, and fill **Access Token**,
   **Webhook Verify Token**, **Phone Number ID**, **WABA ID** and **App Secret**.
2. Leave **Graph API Base URL** empty to use `https://graph.facebook.com/v21.0`.
3. Save with **Connect securely**, then restart botserver: the WhatsApp router
   reads the six values once when it is built (`botserver/src/whatsapp/mod.rs:130-160`).

See [WhatsApp Channel](../06-channels/whatsapp-channel.md) for detailed setup instructions.

## Multi-Agent Parameters

### Agent-to-Agent (A2A) Communication

The A2A keywords exist (`botbasic_system/src/keywords/a2a_protocol.rs`), but
**there are no `a2a-*` configuration keys.** Hop limits, timeouts, retry counts,
queue sizes, protocol version and message persistence are not settings; an
earlier revision of this page listed seven of them, and none are read by the
server. See [Multi-Agent Keywords](../04-basic-scripting/keywords-multi-agent.md)
for what the protocol does and how delegation depth is actually bounded.

### Bot Reflection
| Parameter | Description | Default | Type |
|-----------|-------------|---------|------|
| `bot-reflection-enabled` | Enable bot self-analysis | `true` | Boolean |
| `bot-reflection-interval` | Messages between reflections | `10` | Number |
| `bot-reflection-prompt` | Custom reflection prompt | (none) | String |
| `bot-reflection-types` | Reflection types to perform | `ConversationQuality` | Semicolon-separated |
| `bot-improvement-auto-apply` | Auto-apply suggested improvements | `false` | Boolean |
| `bot-improvement-threshold` | Score threshold for improvements (0-10) | `6.0` | Float |

#### Reflection Types
Available values for `bot-reflection-types`:
- `ConversationQuality` - Analyze conversation quality and user satisfaction
- `ResponseAccuracy` - Analyze response accuracy and relevance
- `ToolUsage` - Analyze tool usage effectiveness
- `KnowledgeRetrieval` - Analyze knowledge retrieval performance
- `Performance` - Analyze overall bot performance

Example:
```csv
bot-reflection-enabled,true
bot-reflection-interval,10
bot-reflection-types,ConversationQuality;ResponseAccuracy;ToolUsage
bot-improvement-auto-apply,false
bot-improvement-threshold,7.0
```

## Memory Parameters

### User Memory (Cross-Bot)

`SET USER MEMORY` / `GET USER MEMORY` are implemented
(`botbasic_data/src/keywords/user_memory.rs`), but **there are no
`user-memory-*` configuration keys.** Memory is not enabled or sized by a bot
setting: entries are written as they are set and have no configurable expiry. The
`user-memory-enabled`, `user-memory-max-keys` and `user-memory-default-ttl` keys
listed here previously are not read by the server.

### Episodic Memory (Context Compaction)
| Parameter | Description | Default | Type |
|-----------|-------------|---------|------|
| `episodic-memory-enabled` | Enable episodic memory system | `true` | Boolean |
| `episodic-memory-threshold` | Exchanges before compaction triggers | `4` | Number |
| `episodic-memory-history` | Recent exchanges to keep in full | `2` | Number |
| `episodic-memory-model` | Model for summarization | `fast` | String |
| `episodic-memory-max-episodes` | Maximum episodes per user | `100` | Number |
| `episodic-memory-retention-days` | Days to retain episodes | `365` | Number |
| `episodic-memory-auto-summarize` | Enable automatic summarization | `true` | Boolean |

Episodic memory automatically manages conversation context to stay within LLM token limits. When conversation exchanges exceed `episodic-memory-threshold`, older messages are summarized and only the last `episodic-memory-history` exchanges are kept in full. See [Chapter 03 - Episodic Memory](../03-knowledge-ai/episodic-memory.md) for details.

## Model Routing Parameters

These parameters configure multi-model routing for different task types. Requires multiple llama.cpp server instances.

| Parameter | Description | Default | Type |
|-----------|-------------|---------|------|
| `llm-models` | Available model aliases | `default` | Semicolon-separated |
| `model-routing-strategy` | Routing strategy (manual/auto/load-balanced/fallback) | `auto` | String |
| `model-default` | Default model alias | `default` | String |
| `model-fast` | Model for fast/simple tasks | (configured) | Path/String |
| `model-quality` | Model for quality/complex tasks | (configured) | Path/String |
| `model-code` | Model for code generation | (configured) | Path/String |
| `model-fallback-enabled` | Enable automatic fallback | `true` | Boolean |
| `model-fallback-order` | Order to try on failure | `quality,fast,local` | Comma-separated |

### Multi-Model Example
```csv
llm-models,default;fast;quality;code
llm-url,http://localhost:8081
model-routing-strategy,auto
model-default,fast
model-fallback-enabled,true
model-fallback-order,quality,fast
```

## Retrieval Parameters

Retrieval is selected per bot with one setting, `rag-mode`, which chooses among six
implemented strategies. [Retrieval and RAG](../03-knowledge-ai/hybrid-search.md)
describes what each mode actually does, and what retrieval does not yet do.

| Parameter | Description | Default | Type |
|-----------|-------------|---------|------|
| `rag-mode` | Retrieval strategy: `standard`, `hybrid`, `corrective`, `graph`, `agentic`, `multimodal` | `standard` | String |

`rag-mode` is stored per bot by **Settings → Knowledge** (`botsettings/src/knowledge/`,
`botcore/src/kb/settings.rs:39`); the one-shot import seeded that row once and
editing a CSV no longer changes it. It is not part of the Vault LLM secret block.

### Retrieval keys that have no effect

The keys below are read only by `botqdrant/src/hybrid_search.rs` and
`botqdrant/src/bm25_config.rs` — a retrieval implementation that nothing in the
server constructs. Setting them changes nothing about how documents are
retrieved. They are listed so that existing configuration is not mistaken for
working settings:

| Parameter | Would do | Status |
|-----------|----------|--------|
| `rag-hybrid-enabled` | Toggle dense + sparse fusion | Inert |
| `rag-dense-weight`, `rag-sparse-weight` | Fusion weights | Inert — fusion is fixed-weight RRF at `k = 60` |
| `rag-reranker-enabled`, `rag-reranker-model`, `rag-reranker-top-n` | Cross-encoder re-ranking | Inert — no re-ranker runs in the retrieval path |
| `rag-rrf-k` | RRF smoothing constant | Inert |
| `rag-cache-enabled`, `rag-cache-ttl` | Search-result caching | Inert |
| `bm25-enabled`, `bm25-k1`, `bm25-b`, `bm25-stemming`, `bm25-stopwords` | A BM25 sparse index | Inert — there is no BM25 index, and no Tantivy dependency anywhere in the build |

Keyword matching in the live path is a term search over the vector store
(`search_keyword_only`), not BM25.

### Selecting a mode

```csv
rag-mode,hybrid
```

| Mode | Use when |
|------|----------|
| `standard` | General questions over a clean knowledge base — the default |
| `hybrid` | Documents full of exact terms: part numbers, codes, names |
| `corrective` | Users ask vague or badly-phrased questions; costs one LLM call per candidate chunk |
| `graph` | Questions naming several things at once (entity expansion, not a graph index) |
| `agentic` | Complex questions spanning several documents (single decomposition step) |
| `multimodal` | Knowledge base with diagrams and screenshots (visual-term expansion) |

## Code Sandbox Parameters

These keys are **not** `config.csv` keys and have no row in the importer's table.
They are fields of the bot's Vault secret `gbo/{org}/{branch}/{bot}`, read by the
code sandbox when the Python keyword runs
(`botserver/crates/botbasic_ai/src/keywords/code_sandbox/read_bot_config_from_vault.rs`,
`from_bot_config.rs:22`). The defaults below are the code defaults of
`SandboxConfig::default()`.

| Key | Description | Default | Type |
|-----------|-------------|---------|------|
| `sandbox-enabled` | Enable code sandbox (per-bot opt-in) | `false` | Boolean |
| `sandbox-runtime` | Isolation backend — see the next table | `firecracker` | String |
| `sandbox-timeout` | Maximum execution time | `30` | Seconds |
| `sandbox-memory-mb` (alias `sandbox-memory-limit`) | Memory limit in megabytes | `256` | MB |
| `sandbox-cpu-percent` (alias `sandbox-cpu-limit`) | CPU usage limit | `50` | Percent |
| `sandbox-network` (alias `sandbox-network-enabled`) | Allow network access | `false` | Boolean |
| `sandbox-python-packages` | Pre-installed Python packages | (none) | Comma-separated |
| `sandbox-allowed-paths` | Accessible filesystem paths | `/data` plus the temp directory | Comma-separated |

### Which `sandbox-runtime` values do something

`SandboxRuntime::from` accepts four names and maps anything else to `Unknown`,
which refuses to run (`sandbox_runtime.rs`, `mod.rs:104`):

| Value | What executes | Status |
|---|---|---|
| `firecracker` | nothing — the backend is not available in the build | default; execution fails closed instead of falling back to the host |
| `docker` | `docker run` on the host, image per language | implemented, but outside the platform's container layer (Incus) |
| `lxc` | `lxc-execute` | **not a supported backend**: the container layer is Incus, and this spawn is recorded debt in `scripts/container_runtime_allowlist.txt` |
| `process` | the botserver host process | unsafe; refused unless `GB_SANDBOX_ALLOW_UNISOLATED_PROCESS=true` |
| anything else | nothing | `Unknown`, refused |

### Example: Python Sandbox (Vault fields)

```text
sandbox-enabled=true
sandbox-runtime=docker
sandbox-timeout=60
sandbox-memory-mb=512
sandbox-cpu-percent=75
sandbox-network=false
sandbox-python-packages=numpy,pandas,requests,matplotlib
sandbox-allowed-paths=/data,/tmp,/uploads
```

Changing these means writing the bot's Vault secret; a `config.csv` row with the
same name is reported at import and read by nothing.

## SSE Streaming Parameters

| Parameter | Description | Default | Type |
|-----------|-------------|---------|------|
| `sse-enabled` | Enable Server-Sent Events | `true` | Boolean |
| `sse-heartbeat` | Heartbeat interval | `30` | Seconds |
| `sse-max-connections` | Maximum concurrent connections | `1000` | Number |

## Parameter Types

### Boolean
Values: `true` or `false` (case-sensitive)

### Number
Integer values, must be within valid ranges:
- Ports: 1-65535
- Tokens: Positive integers
- Percentages: 0-100

### Float
Decimal values:
- Thresholds: 0.0 to 1.0
- Weights: 0.0 to 1.0

### Path
File system paths:
- Relative: `../../../../data/model.gguf`
- Absolute: `/opt/models/model.gguf`

### URL
Valid URLs:
- HTTP: `http://localhost:8081`
- HTTPS: `https://api.example.com`

### String
Any text value (no quotes needed in CSV)

### Email
Valid email format: `user@domain.com`

### Hex Color
HTML color codes: `#RRGGBB` format

### Semicolon-separated
Multiple values separated by semicolons: `value1;value2;value3`

### Comma-separated
Multiple values separated by commas: `value1,value2,value3`

## Required vs Optional

### Always Required
- None - all parameters have defaults or are optional

### Required for Features
- **LLM**: `llm-model` must be set
- **Email**: no bot-level settings — the bundled mail server owns delivery
- **Embeddings**: `embedding-model` for knowledge base
- **Custom DB**: `custom-database` if using external database

## Configuration Precedence

1. **Built-in defaults** (hardcoded)
2. **Per-bot settings** — the Settings apps, or a provider's Integrations
   connection; the one-shot `config.csv` import seeded these rows once and is
   retired
3. **Installer-written stack values** for the endpoints and engine parameters
   only, as listed in [Environment Variables](./environment-variables.md)

No provider credential on this page is read from the environment: those keys live
on the bot's Integrations connection, with the secret in its Vault entry.

## Special Values

- `none` - Explicitly no value (for `llm-key`)
- Empty string - Unset/use default
- `false` - Feature disabled
- `true` - Feature enabled

## Performance Tuning

### For Local Models
```csv
llm-server-ctx-size,8192
llm-server-n-predict,2048
llm-server-parallel,4
llm-cache,true
llm-cache-ttl,7200
```

### For Production
```csv
llm-server-cont-batching,true
llm-cache-semantic,false
llm-cache-threshold,0.85
llm-server-parallel,8
sse-max-connections,5000
```

### For Low Memory
```csv
llm-server-ctx-size,2048
llm-server-n-predict,512
llm-server-mlock,false
llm-server-no-mmap,false
llm-cache,false
sandbox-memory-mb,128
```

### For Multi-Agent Systems
```csv
bot-reflection-enabled,true
bot-reflection-interval,10
bot-reflection-enabled,true
bot-reflection-interval,10
user-memory-enabled,true
```

### For Retrieval Quality
```csv
rag-mode,hybrid
```

`hybrid` adds keyword matching to the dense search. For vague questions,
`corrective` grade-filters chunks, at the cost of one LLM call per candidate.

### For Lower Retrieval Latency
```csv
rag-mode,standard
```

`standard` makes a single embedding call and no LLM calls. The `corrective`,
`agentic` and `graph` modes each add one or more LLM calls per question.

### For Code Execution

These are fields of the bot's Vault config secret, not `config.csv` rows:

```text
sandbox-enabled=true
sandbox-runtime=docker
sandbox-timeout=30
sandbox-memory-mb=512
sandbox-network=false
sandbox-python-packages=numpy,pandas,requests
```

`docker` is the only backend that both runs and isolates without an unsafe
override on a stock host; it needs a docker daemon. `firecracker` (the default)
is not available in the build and refuses to execute, and `lxc` spawns
`lxc-execute`, which the container policy forbids
(`scripts/container_runtime_allowlist.txt`). No Incus-backed sandbox runtime
exists today.

## Validation Rules

1. **Paths**: Model files must exist
2. **URLs**: Must be valid format
3. **Ports**: Must be 1-65535
4. **Emails**: Must contain @ and domain
5. **Colors**: Must be valid hex format
6. **Booleans**: Exactly `true` or `false`
7. **Mode**: `rag-mode` must be one of the six listed values; an unrecognised value is treated as `standard`
