# .gbot Bot Configuration 🟡 BETA

The `.gbot` prefix holds a bot's channel prompts and its `config.csv` key/value settings.

## What it contains

| Item | Purpose |
|---|---|
| `PROMPT-{CHANNEL}.md` | Per-channel system prompt. Without it the bot answers with the generic fallback prompt and tools stop being called. |
| `config.csv` | Two-column key/value settings; edits are auto-reloaded by DriveMonitor on ETag change. |
| Runtime state | Bot-owned configuration recovered on boot by `git_config` when a Drive copy is orphaned. |

LLM values (`llm-url`, `llm-server`, `llm-key`, `llm-model`, `llm-provider`, `system-prompt`, `history-limit`) are read from Vault at `secret/gbo/{org_id}/{branch_id}/{bot_id}`, with a global fallback at `secret/gbo/llm`. Environment variables are used only when Vault has no value. The provider is built at boot, so an LLM change requires a restart; a `config.csv` change does not. The authority is the root `AGENTS.md`.

## Change flow

```
edit in ALM repo → git_bot_monitor pulls within 15 s → Drive materializes .gbot → runtime loads prompt/config
```

Never fix a git-owned `.gbot` by writing straight into Drive: the repository is the source of truth and the Drive copy is archived on the next pass.

## Limits

| Claim | Status |
|---|---|
| Model names such as GPT-5 or Claude Sonnet 4.5 | Removed; model identifiers are configuration, not documentation. |
| A fixed precedence chain of env, database and runtime overrides | Not asserted; only the Vault-first rule above is documented. |
| Exact `config.csv` keys | Read the settings authority; do not copy a key from prose. |

## Related

- [.gbai Architecture](./gbai.md) — the package layout.
- [AI and LLM](../03-knowledge-ai/ai-llm.md) — the generation surface.
