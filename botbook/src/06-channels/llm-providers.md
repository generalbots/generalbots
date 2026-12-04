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
  - [`llm-provider` values that exist in code](#llm-provider-values-that-exist-in-code)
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
- [Hybrid Configuration](#hybrid-configuration)
- [Model Selection Guide](#model-selection-guide)
  - [By Use Case](#by-use-case)
  - [By Budget](#by-budget)
- [Configuration Reference](#configuration-reference)
  - [config.csv Parameters](#configcsv-parameters)
  - [API Keys](#api-keys)
- [Security Considerations](#security-considerations)
- [Performance Optimization](#performance-optimization)
  - [Caching](#caching)
  - [Batching](#batching)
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
- **Hybrid** — Use local for simple tasks, cloud for complex reasoning

## Cloud Providers

### OpenAI (GPT Series)

The most widely known LLM provider, offering the GPT-5 flagship model.

| Model | Context | Best For | Speed |
|-------|---------|----------|-------|
| GPT-5 | 1M | All-in-one advanced reasoning | Medium |
| GPT-oss 120B | 128K | Open-weight, agent workflows | Medium |
| GPT-oss 20B | 128K | Cost-effective open-weight | Fast |

**Configuration (config.csv):**

```csv
name,value
llm-provider,openai
llm-model,gpt-5
```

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

**Configuration (config.csv):**

```csv
name,value
llm-provider,anthropic
llm-model,claude-sonnet-4.5
```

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

```csv
name,value
llm-provider,google
llm-model,gemini-1.5-pro
llm-url,https://generativelanguage.googleapis.com
llm-key,AIza...
```

**Configuration for Vertex AI (Enterprise):**

```csv
name,value
llm-provider,vertex
llm-model,gemini-1.5-pro
llm-url,https://us-central1-aiplatform.googleapis.com
llm-key,~/.vertex.json
```
*Note: The bots will handle the Google OAuth2 JWT authentication internally if you provide the path or the raw JSON to a Service Account.*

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

**Configuration (config.csv):**

```csv
name,value
llm-provider,xai
llm-model,grok-4
```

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

**Configuration (config.csv):**

```csv
name,value
llm-provider,groq
llm-model,llama-4-scout
```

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

**Configuration (config.csv):**

```csv
name,value
llm-provider,mistral
llm-model,mixtral-8x22b
```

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

**Configuration (config.csv):**

```csv
name,value
llm-provider,deepseek
llm-model,deepseek-r3
llm-server-url,https://api.deepseek.com
```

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

**Configuration (config.csv):**

```csv
name,value
llm-provider,bedrock
llm-model,anthropic.claude-sonnet-4-5-20250929-v1:0
llm-url,https://bedrock-runtime.us-east-1.amazonaws.com/model/anthropic.claude-sonnet-4-5-20250929-v1:0/invoke
llm-key,YOUR_BEDROCK_API_KEY
```

**Strengths:**
- Native AWS integration
- Hosted through the Azure OpenAI-compatible endpoint (`azure-gpt5`)
- Multiple model families in one API

### Azure OpenAI

OpenAI models reached through Microsoft Azure (`azure-gpt5` in `botllm::provider_catalog`).

| Model | Best For |
|-------|----------|
| GPT-5 | Advanced reasoning, flagship |
| GPT-5 mini | Cost-effective general use |

**Configuration (config.csv):**

```csv
name,value
llm-provider,azureclaude
llm-model,gpt-5
llm-url,https://YOUR_RESOURCE.openai.azure.com/openai/deployments/YOUR_DEPLOYMENT/chat/completions?api-version=2024-02-15-preview
llm-key,YOUR_AZURE_API_KEY
```

**Strengths:**
- High enterprise compliance (HIPAA, SOC2)
- Azure VNet integration
- Guaranteed provisioned throughput available

### Cerebras

Ultra-fast inference powered by Wafer-Scale Engine hardware, specifically tuned for open-source models like Llama.

| Model | Context | Best For | Speed |
|-------|---------|----------|-------|
| Llama 3.1 70B | 8K | High-speed general tasks | Extremely Fast |

**Configuration (config.csv):**

```csv
name,value
llm-provider,cerebras
llm-model,llama3.1-8b
llm-url,https://api.cerebras.ai/v1/chat/completions
llm-key,YOUR_CEREBRAS_API_KEY
```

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

### `llm-provider` values that exist in code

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
NIM, Groq and any self-hosted server that speaks the shape. A value of `openai`
on a Groq URL still gets Groq's limits, because limits belong to the **host**.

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

**Configuration (config.csv):**

```csv
name,value
llm-provider,glm
llm-model,glm-4
llm-url,https://open.bigmodel.cn/api/paas/v4/chat/completions
llm-key,YOUR_ZHIPU_API_KEY
```

**Strengths:**
- Excellent bilingual performance
- Large context windows (up to 1M)

## Local Models

Run models on your own hardware for privacy, cost control, and offline operation.

### Setting Up Local LLM

General Bots uses **llama.cpp** server for local inference:

```csv
name,value
llm-provider,local
llm-server-url,http://localhost:8081
llm-model,DeepSeek-R3-Distill-Qwen-1.5B
```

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

Add models to `installer.rs` data_download_list:

```rust
// Qwen3 14B - Recommended for mid-range GPU
"https://huggingface.co/Qwen/Qwen3-14B-GGUF/resolve/main/qwen3-14b-q4_k_m.gguf"

// DeepSeek R1 Distill - For CPU or minimal GPU
"https://huggingface.co/unsloth/DeepSeek-R3-Distill-Qwen-1.5B-GGUF/resolve/main/DeepSeek-R3-Distill-Qwen-1.5B-Q4_K_M.gguf"

// GPT-oss 20B - Good balance for agents
"https://huggingface.co/openai/gpt-oss-20b-GGUF/resolve/main/gpt-oss-20b-q4_k_m.gguf"

// Gemma 3 27B - For quality local inference
"https://huggingface.co/google/gemma-3-27b-it-GGUF/resolve/main/gemma-3-27b-it-q4_k_m.gguf"
```

### Embedding Models

For vector search, you need an embedding model:

```csv
name,value
embedding-provider,local
embedding-server-url,http://localhost:8082
embedding-model,bge-small-en-v1.5
```

Recommended embedding models:

| Model | Dimensions | Size | Quality |
|-------|------------|------|---------|
| bge-small-en-v1.5 | 384 | 130MB | Good |
| bge-base-en-v1.5 | 768 | 440MB | Better |
| bge-large-en-v1.5 | 1024 | 1.3GB | Best |
| nomic-embed-text | 768 | 550MB | Good |

## Hybrid Configuration

Use different models for different tasks:

```csv
name,value
llm-provider,anthropic
llm-model,claude-sonnet-4.5
llm-fast-provider,groq
llm-fast-model,llama-3.3-70b
llm-fallback-provider,local
llm-fallback-model,DeepSeek-R3-Distill-Qwen-1.5B
embedding-provider,local
embedding-model,bge-small-en-v1.5
```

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

### config.csv Parameters

All LLM configuration belongs in `config.csv`, not environment variables:

| Parameter | Description | Example |
|-----------|-------------|---------|
| `llm-provider` | Provider name — see the table above | `openai`, `claude`, `vertex`, `glm`, `cerebras`, `local` |
| `llm-model` | Model identifier | `gpt-5` |
| `llm-url` | API endpoint | — |
| `llm-server-ctx-size` | Context window size | `128000` |
| `llm-temperature` | Response randomness (0-2) | `0.7` |
| `llm-cache` | Enable response caching | `false` |
| `llm-cache-ttl` | Cache time-to-live (seconds) | `3600` |

### API Keys

API keys are stored in **Vault**, not in config files or environment variables:

```bash
# Store API key in Vault
vault kv put gbo/llm/openai api_key="sk-..."
vault kv put gbo/llm/anthropic api_key="sk-ant-..."
vault kv put gbo/llm/google api_key="AIza..."
```

Reference in config.csv:

```csv
name,value
llm-provider,openai
llm-model,gpt-5
llm-api-key,vault:gbo/llm/openai/api_key
```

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

Enable semantic caching to reduce API calls:

```csv
name,value
llm-cache-enabled,true
llm-cache-ttl,3600
llm-cache-similarity-threshold,0.92
```

### Batching

For bulk operations, use batch APIs when available:

```csv
name,value
llm-batch-enabled,true
llm-batch-size,10
```

### Context Management

Optimize context window usage with episodic memory:

```csv
name,value
episodic-memory-enabled,true
episodic-memory-threshold,4
episodic-memory-history,2
episodic-memory-auto-summarize,true
```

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

Enable LLM logging for debugging:

```csv
name,value
llm-log-requests,true
llm-log-responses,false
llm-log-timing,true
```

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

- [config.csv Reference](../10-configuration-deployment/config-csv.md) — Complete configuration guide
- [Secrets Management](../10-configuration-deployment/secrets-management.md) — Vault integration
- [Semantic Caching](../03-knowledge-ai/caching.md) — Cache configuration
- [NVIDIA GPU Setup](nvidia.md) — GPU configuration for local models
