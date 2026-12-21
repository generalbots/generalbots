# .gbot Bot Configuration 🟡 BETA

The `.gbot` directory holds a bot's configuration and its authored prompts. The
old `config.csv` key/value file is **retired**: every key it carried now belongs
to a Settings screen, to an integration (with the secret in Vault) or to a
`.gbot` prompt file. The file is still read **once per bot** so an existing bot
keeps working, and after that it is inert — editing it changes nothing.

## What happened to `config.csv`

The import runs in `botdrive` (`drive_monitor/types/config_import/`) the first
time the monitor sees a bot's `{bot}.gbot/config.csv`:

1. Every key a Settings screen owns is copied into the per-bot settings store
   (`bot_configuration`) under the same key, so the screen that reads it keeps
   working.
2. Every other key is **reported**, with its owner and a typed reason — a
   credential, a security-policy/authentication/encryption/retention/consent
   flag, a value the installer derives, a `.gbot` prompt key or a key the table
   does not know. Nothing is dropped silently, and a key that matches the
   sensitive-key rule without a pinned reason is reported too — never stored.
   Shipped `.gbot` templates keep ordinary preferences only; credentials and
   security policy live in Vault, Security settings and deployment policy.
3. The run is recorded with three settings keys:
   `config-csv-imported-at`, `config-csv-imported-digest` (SHA-256 of the file)
   and `config-csv-imported-summary`.

The next scan reads `config-csv-imported-at` and returns without reading the
file, so a second run writes nothing and a later edit to the CSV has no effect.
Set the value in its new owner instead.

The log line to look for:

```
config.csv import for bot <name> (#3240): <n> key(s) imported to Settings, <m> reported, digest <sha>
```

Each imported row logs `config.csv '<key>' -> <owner> — <reason>`, and each
reported row logs `config.csv '<key>' not imported: <reason> — set it in <owner>`.

## Where each setting lives now

The table is generated from the importer's key table
(`botserver/crates/botdrive/src/drive_monitor/types/config_import/mapping_rows.rs`).
A key marked **yes** is copied into Settings by the one-time import. A key marked
**no** is not imported, and the column says where the value belongs instead.

<!-- config-keys:begin -->
| Key | New owner | Imported | Why |
|---|---|---|---|
| `anthropic-key` | Integrations > Anthropic | no — Vault | Anthropic API key: the provider connection stores it in Vault. |
| `attendant-auto-summary` | Settings > Agent | yes | Attendant auto-summary toggle, read by the assistant configuration. |
| `attendant-llm-tips` | Settings > Agent | yes | Attendant tip generation toggle. |
| `attendant-polish-message` | Settings > Agent | yes | Attendant message polishing toggle. |
| `attendant-sentiment-analysis` | Settings > Agent | yes | Attendant sentiment analysis toggle. |
| `attendant-smart-replies` | Settings > Agent | yes | Attendant smart-reply toggle. |
| `autotask-llm-model` | Settings > Model | yes | Model that writes BASIC programs; the model picker owns it. |
| `aws-access-key` | Integrations > AWS | no — Vault | AWS access key id used to sign SNS requests: a Vault credential. |
| `aws-region` | Integrations | yes | Region of the AWS integration: a provider field, not a secret. |
| `aws-secret-key` | Integrations > AWS | no — Vault | AWS secret access key: a Vault credential. |
| `bot-description` | bot editor (`bots.description`) | no — bot record | The bot's one-line summary is `bots.description`, edited in the bot editor (#3239). |
| `bot-name` | bot editor (`bots.name`) | no — bot record | The bot's name is `bots.name`, edited in the bot editor (#3239). |
| `bot-reflection-enabled` | Settings > Agent | yes | Reflection keyword toggle stored per bot. |
| `bot-system-prompt` | .gbot prompt files | no — `.gbot` | The system prompt is PROMPT.md, edited in the bot editor (#3239). |
| `bot_description` | bot editor (`bots.description`) | no — bot record | Same value as `bot-description`; the underscore spelling a spreadsheet export produces. |
| `botmodels-api-key` | Settings > Model (Vault) | no — Vault | BotModels service token: a Vault credential. |
| `botmodels-enabled` | Settings > Media | yes | BotModels media service toggle: the media settings own it. |
| `botmodels-host` | installer / engine | no — derived | Loopback endpoint the installer provisions (#3238). |
| `botmodels-https` | installer / engine | no — derived | Transport of the provisioned BotModels endpoint (#3238). |
| `botmodels-port` | installer / engine | no — derived | Loopback port the installer provisions (#3238). |
| `cors-allowed-origins` | installer / engine | no — derived | Allowed origins follow the deployed domain (#3245). |
| `data-dir` | installer / engine | no — derived | Data directory comes from BOTSERVER_STACK_PATH. |
| `embedding-batch-size` | Settings > Model | yes | Embedding batch size of the selected engine (#3238). |
| `embedding-concurrent` | Settings > Model | yes | Concurrent embedding requests of the selected engine (#3238). |
| `embedding-dimensions` | Settings > Model | yes | Vector size of the selected embedding model (#3238). |
| `embedding-key` | Settings > Model (Vault) | no — Vault | API key of the embedding endpoint: a Vault credential. |
| `embedding-model` | Settings > Model | yes | Embedding model name; follows the selected engine (#3238). |
| `embedding-timeout` | Settings > Model | yes | Embedding request timeout (#3238). |
| `embedding-url` | Settings > Model | yes | Embedding endpoint of the selected engine (#3238). |
| `episodic-memory-enabled` | Settings > Knowledge | yes | Episodic memory toggle read by the memory keywords. |
| `episodic-memory-history` | Settings > Knowledge | yes | Number of exchanges kept in episodic memory. |
| `episodic-memory-model` | Settings > Knowledge | yes | Model that summarizes episodic memory. |
| `episodic-memory-threshold` | Settings > Knowledge | yes | Compaction threshold of the conversation memory. |
| `history-limit` | Settings > Knowledge | yes | Conversation turns sent to the model. |
| `image-generator-batch-size` | Settings > Media | yes | Image generator batch size (#3238). |
| `image-generator-gpu-layers` | Settings > Media | yes | Image generator GPU offload (#3238). |
| `image-generator-height` | Settings > Media | yes | Image generator output height (#3238). |
| `image-generator-model` | Settings > Media | yes | Image generator model (#3238). |
| `image-generator-steps` | Settings > Media | yes | Image generator sampling steps (#3238). |
| `image-generator-width` | Settings > Media | yes | Image generator output width (#3238). |
| `instagram-access-token` | Integrations > Instagram | no — Vault | Instagram Graph API token: a Vault credential. |
| `instagram-account-id` | Integrations | yes | Instagram business account id: a provider field. |
| `instagram-page-id` | Integrations | yes | Instagram page id: a provider field. |
| `llm-cache` | Settings > Model | yes | Exact-match response cache toggle. |
| `llm-cache-semantic` | Settings > Model | yes | Semantic response cache toggle (#3236). |
| `llm-cache-threshold` | Settings > Model | yes | Semantic cache similarity threshold (#3236). |
| `llm-cache-ttl` | Settings > Model | yes | Response cache lifetime (#3236). |
| `llm-endpoint-path` | Settings > Model | yes | Chat-completions path appended to the endpoint. |
| `llm-key` | Settings > Model (Vault) | no — Vault | Provider API key: a Vault credential. |
| `llm-model` | Settings > Model | yes | Selected model name (#3236). |
| `llm-provider` | Settings > Model | yes | Selected provider (#3236). |
| `llm-server` | engine defaults | no — derived | Local engine binary comes from the installed stack (#3236). |
| `llm-server-cont-batching` | engine defaults | no — derived | Continuous batching follows the installed engine (#3236). |
| `llm-server-ctx-size` | engine defaults | no — derived | Context size follows the installed engine and host memory (#3236). |
| `llm-server-gpu-layers` | engine defaults | no — derived | GPU offload is measured from the host at startup (#3236). |
| `llm-server-mlock` | engine defaults | no — derived | Memory locking follows the installed engine (#3236). |
| `llm-server-n-moe` | engine defaults | no — derived | MoE expert count is read from the model file (#3236). |
| `llm-server-n-predict` | engine defaults | no — derived | Prediction cap is a run limit, not an engine key (#3236). |
| `llm-server-no-mmap` | engine defaults | no — derived | Memory mapping follows the installed engine (#3236). |
| `llm-server-parallel` | engine defaults | no — derived | Parallel slots follow the installed engine (#3236). |
| `llm-server-path` | installer / engine | no — derived | Engine binary path is provisioned by the installer (#3236). |
| `llm-server-reasoning-format` | engine defaults | no — derived | Reasoning format follows the installed engine (#3236). |
| `llm-server-ubatch-size` | engine defaults | no — derived | Micro-batch size follows the installed engine (#3236). |
| `llm-temperature` | Settings > Model | yes | Sampling temperature of the selected model. |
| `llm-url` | Settings > Model | yes | Chat-completions endpoint (#3236). |
| `locale` | Settings > Language | yes | Response language, already persisted by Settings > Language. |
| `mention-class` | Settings > Knowledge | yes | Mention handling mode of the bot (#3237). |
| `messagebird-api-key` | Integrations > MessageBird | no — Vault | MessageBird API key: a Vault credential. |
| `messagebird-originator` | Integrations | yes | SMS originator of the MessageBird connection. |
| `openai-key` | Integrations > OpenAI | no — Vault | OpenAI API key: a Vault credential. |
| `rag-mode` | Settings > Knowledge | yes | Retrieval mode, one of the six implemented modes (#3237). |
| `run-max-seconds` | Settings > Limits | yes | Per-run time budget (#3237). |
| `run-max-tokens` | Settings > Limits | yes | Per-run token budget: a cap, not a credential (#3237). |
| `sms-default-priority` | Integrations | yes | Default SMS priority of the active provider. |
| `sms-provider` | Integrations | yes | Active SMS provider, chosen per bot. |
| `system-prompt` | .gbot prompt files | no — `.gbot` | The system prompt is PROMPT.md, edited in the bot editor (#3239). |
| `teams-app-id` | Integrations | yes | Microsoft Teams app id: a provider field. |
| `teams-app-password` | Integrations > Microsoft Teams | no — Vault | Teams app client secret: a Vault credential. |
| `teams-bot-id` | Integrations | yes | Teams bot id: a provider field. |
| `teams-service-url` | Integrations | yes | Teams service endpoint: a provider field. |
| `teams-tenant-id` | Integrations | yes | Teams tenant id: a provider field. |
| `telegram-bot-token` | Integrations > Telegram | no — Vault | Telegram bot token: a Vault credential. |
| `telegram-webhook-secret` | Integrations > Telegram | no — Vault | Webhook signature secret: a Vault credential. |
| `twilio-account-sid` | Integrations | yes | Twilio account sid: a provider field. |
| `twilio-auth-token` | Integrations > Twilio | no — Vault | Twilio auth token used to sign REST calls: a Vault credential. |
| `twilio-from-number` | Integrations | yes | Twilio sender number: a provider field. |
| `vectordb-url` | installer / engine | no — derived | Qdrant endpoint comes from the installer secret (#3238). |
| `video-generator-batch-size` | Settings > Media | yes | Video generator batch size (#3238). |
| `video-generator-fps` | Settings > Media | yes | Video generator frame rate (#3238). |
| `video-generator-frames` | Settings > Media | yes | Video generator frame count (#3238). |
| `video-generator-gpu-layers` | Settings > Media | yes | Video generator GPU offload (#3238). |
| `video-generator-height` | Settings > Media | yes | Video generator output height (#3238). |
| `video-generator-model` | Settings > Media | yes | Video generator model (#3238). |
| `video-generator-width` | Settings > Media | yes | Video generator output width (#3238). |
| `vonage-api-key` | Integrations > Vonage | no — Vault | Vonage API key: a Vault credential. |
| `vonage-api-secret` | Integrations > Vonage | no — Vault | Vonage API secret: a Vault credential. |
| `vonage-from-number` | Integrations | yes | Vonage sender number: a provider field. |
| `weather-api-key` | Integrations > Weather | no — Vault | Weather provider API key: a Vault credential. |
| `website-max-depth` | Settings > Knowledge | yes | Crawler depth limit (#3237). |
| `website-max-pages` | Settings > Knowledge | yes | Crawler page budget (#3237). |
| `whatsapp-api-key` | Integrations > WhatsApp | no — Vault | WhatsApp Cloud API token, hyphen spelling: a Vault credential. |
| `whatsapp-api-url` | Integrations | yes | WhatsApp Cloud API base URL: a provider field. |
| `whatsapp-business-account-id` | Integrations | yes | WhatsApp business account id: a provider field. |
| `whatsapp-phone-number-id` | Integrations | yes | WhatsApp phone number id: a provider field. |
| `whatsapp_api_key` | Integrations > WhatsApp | no — Vault | WhatsApp Cloud API token: a Vault credential. |
| `whatsapp_api_url` | Integrations | yes | WhatsApp Cloud API base URL: a provider field. |
| `whatsapp_app_secret` | Integrations > WhatsApp | no — Vault | App secret used to verify the webhook HMAC: a Vault credential. |
| `whatsapp_phone_number_id` | Integrations > WhatsApp | yes | WhatsApp phone number id, underscore spelling: a provider field. |
| `whatsapp_verify_token` | Integrations > WhatsApp | no — Vault | Webhook verification token: a Vault credential. |
<!-- config-keys:end -->

## The four owners

**Settings.** The Settings app writes the per-bot settings store
(`bot_configuration`): the Model page holds the provider, model and cache
choices, the Language page holds `locale`, the Limits page holds the run caps
and the Agent page holds the attendant and reflection toggles. The importer
writes a Settings-owned key into that same store under the key its reader
expects, so the screen that displays it keeps working.

**Integrations + Vault.** A provider credential never comes from a file that is
committed to git. The Integrations app writes it to the bot's Vault path and
keeps only non-secret fields in the connection record, so `config.csv` rows such
as `llm-key`, `openai-key`, `twilio-auth-token` or `whatsapp_app_secret` are
reported and skipped. The non-secret provider fields (account ids, sender
numbers, service URLs) are imported like a Settings value, and the integration
connection is the record that owns them from now on.

**`.gbot` prompt files.** Bot identity is the prompt the model reads:
`PROMPT.md` (or `PROMPT-{CHANNEL}.md` for one channel) in the bot's `.gbot`
directory, written by the bot editor and shipped with the bot's repository.
`system-prompt`, `bot-system-prompt`, `bot-description` and `bot_description` are
not settings and are not imported.

**Installer and engine.** Values the deployment provides — the local engine flags
(`llm-server-*`), the BotModels loopback endpoint, the Qdrant URL, the data
directory and the allowed origins — are derived from the installed stack and the
host hardware. Importing them would freeze a value that the next install has to
change.

## For bot authors

- Put behaviour in `PROMPT.md`/`PROMPT-{CHANNEL}.md`, tools in `.gbdialog/`, and
  documents in `.gbkb/`.
- Change a model, a limit or a retrieval mode in the Settings app; change a
  provider credential in Integrations.
- Do not add keys to `config.csv`: an unknown key is reported at import time and
  then ignored, because the file is no longer a source.

## Related

- [.gbai package format](./gbai.md) — where `.gbot` sits in the package
- [.gbdialog dialogs](./gbdialog.md) — the scripts next to the prompts
- [Templates overview](./templates.md) — the shipped bot templates
