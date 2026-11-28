# Desktop & Workstation Hardware Guide 🟡 BETA

Size a workstation from the pinned model bundles and the installer's requirements, then verify the machine before promising local inference.

*Admin guide · hardware selection runbook*

| When to use | Before you start | Steps | Verify | Roll back |
|---|---|---|---|---|
| Choosing a desktop for local models | Manifest and intended model known | Read pins, check memory, test one model | Model loads and completes a turn | Use the previous machine or the hosted provider |

## When to use

Use this runbook when a desktop must run a local model offline, or when a local model fails to load.

## Before you start

- Model downloads and llama.cpp builds are pinned in `botserver/3rdparty.toml`, with a SHA-256 digest for each archive. Read the manifest for current releases; do not trust a version badge in artwork or prose.
- The Linux x86_64 llama.cpp builds and the arm64 build are pinned separately: the arm64 asset uses a different release than the x86_64 asset. Windows builds are pinned to a different revision because older builds cannot open newer model families.
- Checksums are verified from the local installer cache; an offline install refuses a missing or mismatched archive.
- A model that does not fit memory does not "run slowly" — it does not load. Size by the model file and available memory, not by a marketing label.

## Steps

```bash
# 1. Read the pinned model and llama.cpp entries from the manifest.
sed -n '287,345p' botserver/3rdparty.toml

# 2. Check the machine's real resources.
uname -m
free -h
df -h /

# 3. Verify a cached archive's digest before provisioning.
sha256sum botserver-installers/<filename>

# 4. Start one local model and complete a single turn; read the timing from
#    the service log, not from a benchmark table in a document.
```

## AI Model Scaling for Local Hardware

### Recommended Models (GGUF Links & File Sizes)

Read the model names, URLs and digests from `botserver/3rdparty.toml`. A GGUF file's size is the first-order memory requirement; the manifest is the authority for which files are shipped.

## Compatibility Matrix (GPU x Model x Quantization)

Do not copy a compatibility matrix from an older page. Check the pinned llama.cpp build for the host architecture and confirm the model loads on the target machine.

## Market Pricing & Minimum Specs

Prices change and are not part of this repository. Record only the observed machine specifications and whether the pinned model loaded.

## Technical Analysis & DeepSeek Support

### GGUF File Sizes vs VRAM Requirements

The model file plus runtime overhead must fit in memory. Verify by loading it; an estimate is not evidence.

### Reality Check: DeepSeek-V3 Needs Serious Hardware

A large model is not a workstation target. Use the pinned small model entries for desktop work and the hosted provider for anything larger.

### DeepSeek & MoE (Mixture of Experts) in General Bots

Model families are resolved by the LLM configuration, not by the hardware page. See [LLM configuration](../10-configuration-deployment/llm-config.md).

### Recommended Configurations by Budget

Start from the smallest pinned model that completes a turn acceptably, then add memory only when a measured breach justifies it.

## Verify

| Check | Command / surface | Pass condition |
|---|---|---|
| Architecture | `uname -m` | matches a pinned llama.cpp asset |
| Memory | `free -h` | fits the chosen model |
| Checksum | `sha256sum` | matches `3rdparty.toml` |
| Load | one local turn | model loads and responds |
| Budget | [SLOs](./slo.md) | first-token time inside budget |

## Roll back

🔴 Fall back to the hosted provider by restoring the previous LLM configuration, as described in [LLM configuration](../10-configuration-deployment/llm-config.md), and re-run the verification table. Keep the local model files for later diagnosis.

## Related

- [Local LLM](./local-llm.md)
- [Supported platforms](./hardware.md)
- [Buying guide](./buying-guide.md)
- [SLOs](./slo.md)
