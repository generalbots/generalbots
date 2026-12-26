# Configuration sources

Find where to read or update a setting for an existing bot.

| Owner | What it holds | Where |
|---|---|---|
| **Settings** | Per-bot model, knowledge, limits, language, media generators, agent switches | the Settings app, stored per bot |
| **Integrations** | Provider credentials and the non-secret connection fields (ids, numbers, regions, base URLs) | the Integrations app; secrets in Vault |
| **`.gbot` prompt files** | The bot's answer text — `PROMPT.md`, `PROMPT-{CHANNEL}.md` | the bot's repository, pulled into `{bot}.gbot/` |
| **Bot record** | `bots.name`, `bots.description` | the bot editor |
| **Installer and engine** | Service endpoints, engine context size, hardware-dependent values | written by the installer, derived at runtime |
| **Vault** | Database, cache, Drive, mail, directory, vector DB, ALM credentials | `secret/gbo/*` |
| **Environment** | Startup variables read before Vault is available | the service unit, see [Environment Variables](./environment-variables.md) |

The old `config.csv` key/value file is **retired**: it is imported once per bot
and then ignored. [Where Each Setting Lives Now](./config-csv.md) is the map,
including which key belongs to which Settings screen.

## Settings and deployment

- [Where Each Setting Lives Now](./config-csv.md) — the five owners and the retired CSV
- [LLM Configuration](./llm-config.md) — model, endpoint and cache settings
- [Context Configuration](./context-config.md) — history, retrieval and context window
- [Secrets Management](./secrets-management.md) — what lives in Vault and how it is fetched
- [Environment Variables](./environment-variables.md) — the variables that are not settings
- [System Limits](./system-limits.md) — caps that cannot be changed at runtime

## Deployment resources

- [Multimodal Configuration](./multimodal.md)
- [Domains & Bot Subdomains](./domains-and-subdomains.md)
- [Integrations OAuth Administration Runbook](./integrations-oauth-admin.md)
- [OtterIO Storage](./otterio.md)
