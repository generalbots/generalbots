# LLM Providers 🟡 BETA

General Bots supports multiple Large Language Model (LLM) providers, both cloud-based services and local deployments. This guide helps you choose the right provider for your use case.

## Table of Contents

- [Overview](#overview)
- [Cloud Providers](#cloud-providers)
  - [OpenAI (GPT Series)](#openai-gpt-series)
  - [Anthropic (Claude Series)](#anthropic-claude-series)
  - [Google (Gemini & Vertex AI)](#google-gemini--vertex-ai)
  - [xAI (Grok Series)](#xai-grok-series)
  - [Groq](#groq)
  - [Mistral AI](#mistral-ai)
  - [DeepSeek](#deepseek)
  - [Amazon Bedrock](#amazon-bedrock)
  - [Azure OpenAI](#azure-openai)
  - [Cerebras](#cerebras)
- [The OpenAI-Compatible Tier](#the-openai-compatible-tier)
  - [`llm-provider` values that select the OpenAI-compatible client](#llm-provider-values-that-select-the-openai-compatible-client)
  - [Reference pricing and behaviour](#reference-pricing-and-behaviour)
  - [Operating caps](#operating-caps)
  - [Token ceilings](#token-ceilings)
  - [Streaming](#streaming)
  - [Open-weight model handlers](#open-weight-model-handlers)
  - [Zhipu AI (GLM)](#zhipu-ai-glm)
- [Local Models](#local-models)
  - [Setting Up Local LLM](#setting-up-local-llm)
  - [Recommended Local Models](#recommended-local-models)
  - [Model Download URLs](#model-download-urls)
  - [Embedding Models](#embedding-models)
- [Model Selection Guide](#model-selection-guide)
  - [By Use Case](#by-use-case)
  - [By Budget](#by-budget)
- [Configuration Reference](#configuration-reference)
  - [Parameters and their owner](#parameters-and-their-owner)
  - [API Keys](#api-keys)
- [Security Considerations](#security-considerations)
- [Performance Optimization](#performance-optimization)
  - [Caching](#caching)
  - [Context Management](#context-management)
- [Troubleshooting](#troubleshooting)
  - [Common Issues](#common-issues)
  - [Logging](#logging)
- [Model Comparison](#model-comparison)
- [Next Steps](#next-steps)

## Overview

LLMs are the intelligence behind General Bots' conversational capabilities. You can configure:

- **Cloud Providers** — External APIs (OpenAI, Anthropic, Google, etc.)
- **Local Models** — Self-hosted models via llama.cpp

One screen owns the choice. **Settings → Model** writes the provider, endpoint,
model, temperature and cache values to the `gbo/llm` Vault secret, and
`botcore::config::settings_source` reads them back
(`botserver/crates/botcore/src/config/settings_source.rs`). The same secret
holds the provider key in its `openai_key` field, and every bot inherits it —
`ConfigManager::central_llm_field` maps `llm-url`/`llm-model`/`llm-provider`/
`llm-key` onto that one secret
(`botserver/crates/botcore/src/config/resolve_bot_identity.rs:33`).

`config.csv` is not a configuration surface: it is imported once per bot and
then ignored (#3240). No `LLM_URL`, `LLM_MODEL`, `LLM_KEY` or `LLM_PROVIDER`
variable is read either — `settings_source.rs:1-10` states the rule and the
process environment is never consulted. A bot is one model at a time: there is no
second "fast" or "fallback" model setting, and the only automatic substitution
is the free-model fallback
(`botserver/src/core/bot/pipeline/llm/free_model_fallback.rs`), which replaces a
free model the gateway stopped serving and persists the replacement.

## Cloud Providers

### OpenAI (GPT Series)

The most widely known LLM provider, offering the GPT-5 flagship model.

| Model | Context | Best For | Speed |
|-------|---------|----------|-------|
| GPT-5 | 1M | All-in-one advanced reasoning | Medium |
| GPT-oss 120B | 128K | Open-weight, agent workflows | Medium |
| GPT-oss 20B | 128K | Cost-effective open-weight | Fast |

**Configuration:** provider `openai`, model `gpt-5` — chosen in
**Settings → Model**.

**Strengths:**
- Most advanced all-in-one model
- Excellent general knowledge
- Strong code generation
- Good instruction following

**Considerations:**
- API costs can add up
- Data sent to external servers
- Rate limits apply

### Anthropic (Claude Series)

Known for safety, helpfulness, and extended thinking capabilities.

| Model | Context | Best For | Speed |
|-------|---------|----------|-------|
| Claude Opus 4.5 | 200K | Most capable, complex reasoning | Slow |
| Claude Sonnet 4.5 | 200K | Best balance of capability/speed | Fast |

**Configuration:** provider `anthropic`, model `claude-sonnet-4.5` — chosen in
**Settings → Model**.

**Strengths:**
- Extended thinking mode for multi-step tasks
- Excellent at following complex instructions
- Strong coding abilities
- Better at refusing harmful requests

**Considerations:**
- Premium pricing
- Newer provider, smaller ecosystem

### Google (Gemini & Vertex AI)

Google's multimodal AI models with strong reasoning capabilities. General Bots natively supports both the public AI Studio API and Enterprise Vertex AI.

| Model | Context | Best For | Speed |
|-------|---------|----------|-------|
| Gemini 1.5 Pro | 2M | Complex reasoning, benchmarks | Medium |
| Gemini 1.5 Flash | 1M | Fast multimodal tasks | Fast |

**Configuration for AI Studio (Public API):**

Model `gemini-1.5-pro` and endpoint
`https://generativelanguage.googleapis.com` in **Settings → Model**; the key is
the secret's `openai_key`. The names `google` and `gemini` both resolve to the
Vertex client, which serves the AI Studio endpoint
(`botllm::provider_resolve::provider_type_from_name`).

**Configuration for Vertex AI (Enterprise):**

The same screen: provider `vertex`, endpoint
`https://us-central1-aiplatform.googleapis.com`, model `gemini-1.5-pro`. The key
field may hold a service-account file path or its raw JSON; the client builds the
OAuth2 JWT assertion itself (`botllm/src/vertex/get_access_token.rs`).

**Strengths:**
- Large context window (the exact size is model-dependent)
- Native multimodal (text, image, video, audio)
- Vertex AI support enables enterprise VPC/IAM integration

**Considerations:**
- Different endpoints for public vs enterprise deployments

### xAI (Grok Series)

Integration with real-time data from X platform.

| Model | Context | Best For | Speed |
|-------|---------|----------|-------|
| Grok 4 | 128K | Real-time research, analysis | Fast |

**Configuration:** model `grok-4` and the xAI chat-completions endpoint in
**Settings → Model**. `llm-provider` has no `xai` row in the catalog
(`botllm::provider_catalog`), so leave it empty and let the endpoint's host
decide, or set `openai` — the host speaks the OpenAI shape and runs on the
generic client with `openai_compatible_default` limits.

**Strengths:**
- Real-time data access from X
- Strong research and analysis
- Good for trend analysis

**Considerations:**
- Newer provider
- X platform integration focus

### Groq

Ultra-fast inference using custom LPU hardware. Offers open-source models at high speed.

| Model | Context | Best For | Speed |
|-------|---------|----------|-------|
| Llama 4 Scout | 10M | Long context, multimodal | Very Fast |
| Llama 4 Maverick | 1M | Complex tasks | Very Fast |
| Qwen3 | 128K | Efficient MoE architecture | Extremely Fast |

**Configuration:** provider `groq`, model `llama-4-scout` — chosen in
**Settings → Model**.

**Strengths:**
- Low-latency inference; the host's operating caps and per-request token ceiling live in `botllm::provider_catalog`
- Competitive pricing
- Open-source models
- Great for real-time applications

**Considerations:**
- Rate limits on free tier
- The reference model is `llama-4-scout`; the catalog row decides the token ceiling

### Mistral AI

European AI company offering efficient, open-weight models.

| Model | Context | Best For | Speed |
|-------|---------|----------|-------|
| Mixtral-8x22B | 64K | Multi-language, coding | Fast |

**Configuration:** model `mixtral-8x22b` against the Mistral endpoint in
**Settings → Model**. The catalog has no Mistral row, so leave `llm-provider`
empty (the endpoint decides) — the host then runs on the generic
OpenAI-compatible client.

**Strengths:**
- European data sovereignty (GDPR)
- Excellent code generation
- Open-weight models available
- Competitive pricing
- Proficient in multiple languages

**Considerations:**
- Smaller context than competitors
- Less brand recognition

### DeepSeek

Known for efficient, capable models with exceptional reasoning.

| Model | Context | Best For | Speed |
|-------|---------|----------|-------|
| DeepSeek-V3.1 | 128K | General purpose, optimized cost | Fast |
| DeepSeek-R3 | 128K | Reasoning, math, science | Medium |

**Configuration:** model `deepseek-r3` and the DeepSeek chat-completions
endpoint in **Settings → Model**. The endpoint is the `llm-url` field — there is
no `llm-server-url` setting in the code — and the catalog has no DeepSeek row, so
the host runs on the generic OpenAI-compatible client.

**Strengths:**
- Low list price per million tokens (see the reference pricing table)
- Strong reasoning (R1 model)
- Open-weight versions can be self-hosted
- Open-weight versions available (MIT/Apache 2.0)

**Considerations:**
- Data processed in China
- Newer provider

### Amazon Bedrock

AWS managed service for foundation models, supporting Claude, Llama, Nova, and others.

| Model | Best For |
|-------|----------|
| Claude Sonnet 4.5 | High capability tasks |
| Claude Opus 4.1 | Long-horizon reasoning |
| Llama 3.1 70B | Open-weight performance |
| Nova Pro | Cost-effective AWS-native |

**Configuration:** provider `bedrock`, the model id and the `bedrock-runtime`
invoke URL in **Settings → Model**; the key is the secret's `openai_key`. Region
and AWS credentials belong to **Integrations → AWS** (see the key table), not to
the model screen.

**Strengths:**
- Native AWS integration
- Own client (`LLMProviderType::Bedrock`), not the Azure path
- Multiple model families in one API

### Azure OpenAI

OpenAI models reached through Microsoft Azure (`azure-gpt5` in `botllm::provider_catalog`).

| Model | Best For |
|-------|----------|
| GPT-5 | Advanced reasoning, flagship |
| GPT-5 mini | Cost-effective general use |

**Configuration:** provider `azure-gpt5`, model `gpt-5`, and the deployment's
chat-completions URL in **Settings → Model**; the key is the secret's
`openai_key`. The `azure-claude` variant exists for Anthropic models on Azure.

**Strengths:**
- High enterprise compliance (HIPAA, SOC2)
- Azure VNet integration
- Guaranteed provisioned throughput available

### Cerebras

Ultra-fast inference powered by Wafer-Scale Engine hardware, specifically tuned for open-source models like Llama.

| Model | Context | Best For | Speed |
|-------|---------|----------|-------|
| Llama 3.1 70B | 8K | High-speed general tasks | Extremely Fast |

**Configuration:** provider `cerebras`, model `llama3.1-8b`, and the
chat-completions URL in **Settings → Model**; the key is the secret's
`openai_key`.

**Strengths:**
- Highest tokens-per-second available
- Excellent for real-time agent loops

---

## The OpenAI-Compatible Tier

Every host below speaks the OpenAI chat-completions wire shape. Before issue
#1467 they were reachable only by accident — `llm-provider` had no variant for
them, the rate limiter recognised exactly two hostnames, and the output-token
ceiling was an inline `if base_url.contains("groq")`. They are now a
**configured** provider set: `botllm::provider_catalog` holds one row per host
carrying its detection patterns, operating caps, token ceiling and reference
pricing.

### `llm-provider` values that select the OpenAI-compatible client

| Value | Host | Notes |
|---|---|---|
| `openai` | `api.openai.com` | the generic OpenAI-compatible client |
| `deepinfra` | `api.deepinfra.com` | cheapest of the tier |
| `cerebras` | `api.cerebras.ai` | lowest operating caps in the tier |
| `fireworks` | `api.fireworks.ai` | reference pricing, 16 384-token output ceiling |
| `together` | `api.together.xyz` | flat per-token pricing |
| `openrouter` | `openrouter.ai` | gateway, carries a routing fee |
| `requesty` | `router.requesty.ai` | gateway, BYOK included |

`LLMProviderType::OpenAI` is URL-polymorphic: it serves all seven, plus NVIDIA
NIM, Groq, xAI, Mistral, DeepSeek and any self-hosted server that speaks the
shape. A value of `openai` on a Groq URL still gets Groq's limits, because limits
belong to the **host**. The providers with a different wire format have their own
values — `claude`, `azure-claude`, `azure-gpt5`, `glm`, `bedrock`, `vertex`,
`kiro` (`LLMProviderType::config_name`). An empty or unrecognised name falls back
to host detection (`provider_type_from_name`).

### Reference pricing and behaviour

USD per million tokens, public list rates, mid-2026:

| Provider | Reference model | In | Out | Measured latency |
|---|---|---|---|---|
| DeepInfra | DeepSeek V3 | $0.14 | $0.28 | 310 ms P50 TTFT |
| OpenRouter | Llama 4 Scout | $0.08 | $0.30 | 245 ms |
| Groq | Llama 3.3 70B | $0.59 | $0.79 | 138 ms TTFT |
| Cerebras | Llama 3.3 70B | $0.60 | $0.60 | 112 ms TTFT, 485–920 tok/s |
| Together | Llama 3.3 70B | $0.88 | $0.88 | 210 ms |
| Fireworks | Llama 3.3 70B | $0.90 | $0.90 | 185 ms |
| Requesty | gateway | +5% | +5% | — |

Pricing is reference data for comparison, not a billing source: the platform
bills from the subscription, not per token.

### Operating caps

`RateLimits` are **conservative operating caps, not published quotas.** The
limiter's job is to keep a bot inside a provider's quota and keep the platform
responsive; a cap below the real quota is safe, one above it is not. A host with
no catalog row gets `openai_compatible_default` (120 rpm / 250k tpm) rather than
`unlimited`, so a mistyped URL cannot become an unbounded retry storm.

A **self-hosted or private-network host is never throttled** — `localhost`,
`127.0.0.1`, `host.docker.internal`, `10.*`, `192.168.*` and `.local` all resolve
to `unlimited`, because there is no quota to protect and a local llama.cpp
endpoint must not be rate-limited by the API limiter.

### Token ceilings

Each row carries a `max_tokens` serving cap for its reference model, applied per
request: Groq 4 096, Cerebras and DeepInfra and Together 8 192, Fireworks and
OpenRouter and Requesty 16 384, everything else 65 536.

These are request-shaping defaults, not hard model limits, and a host that raises
its cap needs a new catalog row rather than a code change.

### Streaming

Two hosts need special handling, both preserved from before the catalog existed:
gpt-oss weights on Cerebras and NVIDIA lose SSE frames to the streaming decoder and
are served non-streaming, and the tokenrouter free GLM tier intermittently fails
SSE decoding so its non-streaming path is used.

### Open-weight model handlers

Reasoning models emit markers that must be stripped before the text reaches a
user. `botllm::llm_models::get_handler` dispatches on the model name:

| Handler | Models | Marker |
|---|---|---|
| `deepseek_v4` | DeepSeek V3/V4 | `" reasoning"` / `" response"` framing |
| `qwen` | Qwen3 and the Qwen line | literal `<think>…</think>` |
| `gpt_oss_120b` | GPT-OSS 120B | `<thinking>` and `**start**` |
| `gpt_oss_20b` | GPT-OSS 20B | `analysis<|message|>` |
| `minimax` | MiniMax, Kimi | `<think>` and the CJK variants |
| `stepfun` | StepFun | passthrough |

Qwen deserves its own handler rather than sharing DeepSeek's: Qwen is the most
common open-weight model across every host in the tier, and it uses a different
marker, so the DeepSeek handler would pass a Qwen answer through with the model's
private reasoning intact. The Qwen handler also holds a marker back when one is
split across two SSE chunks, which otherwise puts `<thi` into the chat.

### Zhipu AI (GLM)

Bilingual (English/Chinese) models available through an OpenAI-compatible host.

| Model | Context | Best For | Speed |
|-------|---------|----------|-------|
| GLM-4 | 128K | General purpose | Medium |
| GLM-4-Long | 1M | Long document analysis | Medium |

**Configuration:** provider `glm`, model `glm-4`, and the Zhipu
chat-completions URL in **Settings → Model**; the key is the secret's
`openai_key`.

**Strengths:**
- Excellent bilingual performance
- Large context windows (up to 1M)

## Local Models

Run models on your own hardware for privacy, cost control, and offline operation.

### Setting Up Local LLM

General Bots uses **llama.cpp** server for local inference. The installer
provisions it; the operator only selects the mode:

- **Settings → Model** infers the **Local** mode from a loopback endpoint
  (`botsettings/src/model_config/mod.rs`, `ModelMode::Local`) — there is no
  `local` value for `llm-provider`.
- The installer registers the engine at `127.0.0.1:8081` (chat) and
  `127.0.0.1:8082` (embeddings) and starts both
  (`botcorepkg/src/installer_regs/register_drive.rs:209`).
- The model file names are staged in the installed stack; the embedding default
  is `bge-small-en-v1.5-f32.gguf`
  (`botcorepkg/src/installer_vault/seed_defaults.rs:119`).

### Recommended Local Models

#### For High-End GPU (24GB+ VRAM)

| Model | Size | VRAM | Quality |
|-------|------|------|---------|
| Llama 4 Scout 17B Q8 | 18GB | 24GB | Excellent |
| Qwen3 72B Q4 | 42GB | 48GB+ | Excellent |
| DeepSeek-R3 32B Q4 | 20GB | 24GB | Very Good |

#### For Mid-Range GPU (12-16GB VRAM)

| Model | Size | VRAM | Quality |
|-------|------|------|---------|
| Qwen3 14B Q8 | 15GB | 16GB | Very Good |
| GPT-oss 20B Q4 | 12GB | 16GB | Very Good |
| DeepSeek-R3-Distill 14B Q4 | 8GB | 12GB | Good |
| Gemma 3 27B Q4 | 16GB | 16GB | Good |

#### For Small GPU or CPU (8GB VRAM or less)

| Model | Size | VRAM | Quality |
|-------|------|------|---------|
| DeepSeek-R3-Distill 1.5B Q4 | 1GB | 4GB | Basic |
| Gemma 2 9B Q4 | 5GB | 8GB | Acceptable |
| Gemma 3 27B Q2 | 10GB | 8GB | Acceptable |

### Model Download URLs

The installer owns the download list. Models are declared once in
`botserver/3rdparty.toml` under `[models.deepseek_small]` and
`[models.bge_embedding]`, and the `llm` component registers them through
`get_model_url` in
`botcorepkg/src/installer_regs/register_drive.rs:209`
(`botcorepkg/src/installer/urls.rs:72`). Adding a model means adding a
`[models.*]` entry with its archive URL and checksum, not editing a source array.

### Embedding Models

For vector search the installer starts an embedding engine on
`127.0.0.1:8082` and **Settings → Model** points at it:

| Field | Key | Stored |
|---|---|---|
| endpoint | `embedding-url` | settings store |
| model | `embedding-model` | settings store |
| dimensions | `embedding-dimensions` | settings store |
| key | `embedding-key` | the `gbo/llm` Vault secret |

The same screen holds `embedding-batch-size`, `embedding-concurrent` and
`embedding-timeout` (all `settings`-owned keys); none of them is read from
`config.csv` (`mapping_rows.rs`, `Surface::Model`).

Recommended embedding models:

| Model | Dimensions | Size | Quality |
|-------|------------|------|---------|
| bge-small-en-v1.5 | 384 | 130MB | Good |
| bge-base-en-v1.5 | 768 | 440MB | Better |
| bge-large-en-v1.5 | 1024 | 1.3GB | Best |
| nomic-embed-text | 768 | 550MB | Good |

## Model Selection Guide

### By Use Case

| Use Case | Recommended | Why |
|----------|-------------|-----|
| Customer support | Claude Sonnet 4.5 | Best at following guidelines |
| Code generation | DeepSeek-R3, Claude Sonnet 4.5 | Specialized for code |
| Document analysis | Gemini Pro | 2M context window |
| Real-time chat | Groq Llama 3.3 | Low-latency host |
| Privacy-sensitive | Local DeepSeek-R3 | No external data transfer |
| Cost-sensitive | DeepSeek, Local models | Lowest cost per token |
| Complex reasoning | Claude Opus, Gemini Pro | Best reasoning ability |
| Real-time research | Grok | Live data access |
| Long context | Gemini Pro, Claude | Large context models |

### By Budget

| Budget | Recommended Setup |
|--------|-------------------|
| Free | Local models only |
| Low ($10-50/mo) | Groq + Local fallback |
| Medium ($50-200/mo) | DeepSeek-V3.1 + Claude Sonnet 4.5 |
| High ($200+/mo) | GPT-5 + Claude Opus 4.5 |
| Enterprise | Private deployment + premium APIs |

## Configuration Reference

### Parameters and their owner

**Settings → Model** is the only surface. It writes the model choice to the
`gbo/llm` Vault secret and the remaining values to the per-bot settings store;
the request reads them through `botcore::config::settings_source` and
`ConfigManager::central_llm_field`. `config.csv` is not a surface: the importer
copied these keys once per bot and the file is inert afterwards (#3240).

| Key | Owner | Meaning | Default |
|---|---|---|---|
| `llm-provider` | Settings → Model | provider name or brand; empty lets the endpoint's host decide | — |
| `llm-model` | Settings → Model | model identifier | — |
| `llm-url` | Settings → Model | chat-completions endpoint | — |
| `llm-key` | Settings → Model (Vault) | provider key, stored as `openai_key` in `gbo/llm` | — |
| `llm-temperature` | Settings → Model → Generation | sampling temperature, `0..=2` | `0.7` |
| `llm-cache` | Settings → Model → Response cache | exact-match answer cache | `true` |
| `llm-cache-semantic` | Settings → Model → Response cache | embedding-similarity cache | `false` |
| `llm-cache-threshold` | Settings → Model → Response cache | similarity needed to reuse an answer | `0.85` |
| `llm-cache-ttl` | Settings → Model → Response cache | seconds a cached answer stays valid | `3600` |
| `embedding-url`, `embedding-model` | Settings → Model | embedding endpoint and model | installer defaults |
| `embedding-key` | Settings → Model (Vault) | embedding endpoint key | — |
| `llm-server-*` | installed engine | engine flags, shown read-only under Model → Advanced — not stored, not settable | — |

The defaults are the constants in `botsettings::model_settings::panel`, which are
the same numbers the read path uses (`botserver/src/main_module/llm_setup.rs`,
`botllm/src/cache/with_db_pool.rs`). `llm-server-*` must not be set anywhere: the
panel shows what the engine actually started with, and a stored copy would pin a
stale value after the next engine update (`panel.rs:13-21`).

There is no `llm-server-url`, `llm-api-key`, `llm-cache-enabled`,
`llm-cache-similarity-threshold`, `llm-batch-enabled`, `llm-batch-size`,
`llm-fast-*`, `llm-fallback-*` or `llm-log-*` key in the code — those spellings
appear in no Rust file, so a configuration that uses them changes nothing.

### API Keys

Provider keys are Vault credentials. **Settings → Model** writes the key into the
`gbo/llm` secret as `openai_key`, beside `url`, `model`, `provider` and
`embedding_key` (`botserver/crates/botcore/src/config/settings_source.rs:19-21`).
A provider account that also drives non-LLM actions lives in **Integrations**,
which stores the secret in the connection's Vault entry and keeps only the
non-secret fields on the connection row
(`botintegrations/src/runtime_credentials.rs`; the key table gives
`anthropic-key` → Integrations → Anthropic and `aws-access-key` → Integrations →
AWS).

A `config.csv` row cannot carry a Vault reference: credential rows are reported,
never copied, because the file is imported once and never re-read
([Where Each Setting Lives Now](../10-configuration-deployment/config-csv.md)).

## Security Considerations

### Cloud Providers

- API keys stored in Vault, never in config files
- Consider data residency requirements (EU: Mistral)
- Review provider data retention policies
- Use separate keys for production/development

### Local Models

- All data stays on your infrastructure
- No internet required after model download
- Full control over model versions
- Consider GPU security for sensitive deployments

## Performance Optimization

### Caching

Response caching is a **Settings → Model → Response cache** setting; the read
path reads the same keys with the same defaults
(`botllm/src/cache/with_db_pool.rs`):

| Key | Meaning | Default |
|---|---|---|
| `llm-cache` | exact-match answer cache | `true` |
| `llm-cache-semantic` | cache on embedding similarity; needs the embedding engine | `false` |
| `llm-cache-threshold` | similarity a question needs to reuse an answer | `0.85` |
| `llm-cache-ttl` | lifetime of a cached answer, in seconds | `3600` |

### Context Management

Conversation memory is a **Settings → Knowledge** setting, not a model one:

| Key | Meaning |
|---|---|
| `episodic-memory-enabled` | toggle read by the memory keywords |
| `episodic-memory-threshold` | compaction threshold |
| `episodic-memory-history` | exchanges kept |
| `episodic-memory-model` | model that summarizes |

There is no `episodic-memory-auto-summarize` key: summarization follows
`episodic-memory-model`, and the four keys above are the whole family.

See [Episodic Memory](../03-knowledge-ai/episodic-memory.md) for details.

## Troubleshooting

### Common Issues

**API Key Invalid**
- Verify key is stored correctly in Vault
- Check if key has required permissions
- Ensure billing is active on provider account

**Model Not Found**
- Check model name spelling
- Verify model is available in your region
- Some models require waitlist access

**Rate Limits**
- Implement exponential backoff
- Use caching to reduce calls
- Consider upgrading API tier

**Local Model Slow**
- Check GPU memory usage
- Reduce context size
- Use quantized models (Q4 instead of F16)

### Logging

There is no per-request LLM logging switch. Provider traffic is logged through
the usual filter: set `RUST_LOG=info` in production (an allowlisted variable —
`scripts/env_allowlist.py`), and read `botserver.log`. The retired `llm-log-*`
keys exist in no Rust file.

## Model Comparison

> **Verified September 2026.** Model generations move faster than releases of this book: treat the specific versions below as examples of the landscape, and confirm the currently sold model names with each provider before committing a configuration. Model availability in General Bots is a matter of configuration only — the platform speaks any OpenAI-compatible chat-completions API.

| Model | Creator | Type | Strengths |
|-------|---------|------|-----------|
| GPT-5 | OpenAI | Proprietary | Most advanced all-in-one |
| Claude Opus/Sonnet 4.5 | Anthropic | Proprietary | Extended thinking, complex reasoning |
| Gemini 3 Pro | Google | Proprietary | Benchmarks, reasoning, long context |
| Grok 4 | xAI | Proprietary | Real-time X data |
| Claude / Llama | Amazon Bedrock | Managed API | Enterprise AWS integration |
| GPT-5 | Azure OpenAI | Managed API | Enterprise compliance, Azure VNet |
| Llama / Open Models | Cerebras | Hardware Cloud | Extreme inference speed |
| GLM-4.5 | Zhipu AI | Proprietary | English/Chinese bilingual, long context |
| DeepSeek-V3.1/R1 | DeepSeek | Open (MIT/Apache) | Cost-optimized, reasoning |
| Llama 4 | Meta | Open-weight | Multimodal, open weights |
| Qwen3 | Alibaba | Open (Apache) | Efficient MoE |
| Mixtral-8x22B | Mistral | Open (Apache) | Multi-language, coding |
| GPT-oss | OpenAI | Open (Apache) | Agent workflows |
| Gemma 2/3 | Google | Open-weight | Lightweight, efficient |

## Next Steps

- [Where Each Setting Lives Now](../10-configuration-deployment/config-csv.md) — the map of every retired `config.csv` key and its owner
- [Secrets Management](../10-configuration-deployment/secrets-management.md) — Vault integration
- [Semantic Caching](../03-knowledge-ai/caching.md) — Cache configuration
- [NVIDIA GPU Setup](nvidia.md) — GPU configuration for local models
