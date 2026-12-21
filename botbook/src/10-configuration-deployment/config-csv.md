# Where Each Setting Lives Now 🟢 GA

`config.csv` is **not** a configuration surface any more. Every value it used to
carry has one owner: a **Settings** screen, an **integration** (with the secret in
**Vault**), the **`.gbot`** prompt file, the **bot record**, or the **installer and
engine** that derive it. This page is the map; the key-by-key table is in
[.gbot Bot Configuration](../02-architecture-packages/gbot.md#where-each-setting-lives-now).

The authority for every sentence here is the importer's key table,
`botserver/crates/botdrive/src/drive_monitor/types/config_import/mapping_rows.rs`.

## The one-time import

`config.csv` is still read **once per bot** so an existing installation keeps
working. The reader is the Drive monitor
(`botserver/crates/botdrive/src/drive_monitor/types/config_import/`); it
classifies `{bot}.gbai/{bot}.gbot/config.csv` as a `config` object, imports it,
records that it did, and from then on the file is inert — editing it changes
nothing.

Each row is classified against the key table before anything is written:

| Row | What happens |
|---|---|
| A key a Settings screen owns (50 keys) | The value is copied into the per-bot settings store (`bot_configuration`) **under the same key**, which is what the screen reads. |
| A credential (20 keys) | Not copied. The Integrations page writes it to Vault; a git-tracked CSV must never be the source of a secret. |
| A security policy / authentication / encryption / retention / consent flag (aliases included) | Not copied (#4556). Authorized Security settings or deployment policy remain authoritative; a package file can never disable or override enforcement. |
| A provider/connection setting the integration record owns (15 keys) | Not copied. The connection row owns it (#3235), so a settings row would be a value no runtime reads. |
| A value the installer, engine or hardware derives (18 keys) | Not copied. Importing it would pin a stale value and hide the real source. |
| Bot identity (3 bot-record keys, 2 prompt-file keys) | Not copied. `bots.name`/`bots.description` and the `.gbot` prompt files own identity (#3239). |
| A key with no row in the table | Not guessed at: reported as unknown. |
| A row with an empty value | Reported; nothing to import. |

A key that looks sensitive but has no pinned rule is reported, never stored
(#3234). Nothing is dropped in silence. Shipped `.gbot/config.csv` templates
contain ordinary preferences only: credentials and security-policy entries were
removed, while the runtime still enforces authentication, encryption, retention,
consent and provider secrets from their trusted owners (#4556).

The run is recorded with three settings keys, so a later boot knows the work is
done:

| Key | Holds |
|---|---|
| `config-csv-imported-at` | RFC 3339 timestamp of the import |
| `config-csv-imported-digest` | SHA-256 of the document that was imported |
| `config-csv-imported-summary` | the one-line summary printed in the log |

### Reading the log

```
config.csv import for bot <name> (#3240): <n> key(s) imported to Settings, <m> reported, digest <sha>
config.csv '<key>' -> <Settings screen> — <reason>
config.csv '<key>' not imported: <reason> — set it in <owner>
config.csv import for bot <name> done: <w> written, <u> already equal, <f> failed
```

A second boot prints one line per bot and writes nothing:

```
config.csv import for bot <name>: already imported at <timestamp>, nothing changed — set the value in its new owner (#3240)
```

An import that failed for some keys leaves the marker unset on purpose: the next
scan retries those keys instead of pretending the file was handled.

## The owners

| Owner | Holds | Where the operator changes it | Stored in |
|---|---|---|---|
| **Settings** | Model, knowledge/retrieval, limits, language, media generators, agent switches, SMS routing | the Settings app, per bot | `bot_configuration`, per bot |
| **Integrations** | Provider credentials and the non-secret connection fields (ids, numbers, regions, base URLs) | the Integrations app | Vault path `secret/gbo/{org}/{branch}/{bot}`; connection record |
| **`.gbot` prompt files** | The bot's answer text: `PROMPT.md`, `PROMPT-{CHANNEL}.md` | the bot editor / the bot's git repository | `{bot}.gbot/` in the bot's ALM repository |
| **Bot record** | `bots.name`, `bots.description` | the bot editor | the `bots` table |
| **Installer / engine** | Service endpoints, engine context size, hardware-dependent values | nobody — they are derived | the stack the installer wrote, or the running engine |

### Which Settings screen owns which keys

The 50 imported keys keep their own names, so the screen that read
`llm-model` from the CSV reads `llm-model` from the settings store.

| Settings screen | Keys | Examples |
|---|---:|---|
| Model | 16 | `llm-model`, `llm-url`, `embedding-model`, `llm-cache-ttl` |
| Media | 14 | `image-generator-model`, `video-generator-fps`, `botmodels-enabled` |
| Knowledge | 9 | `rag-mode`, `mention-class`, `episodic-memory-threshold`, `website-max-pages` |
| Agent | 6 | `attendant-llm-tips`, `attendant-smart-replies`, `bot-reflection-enabled` |
| Limits | 2 | `run-max-seconds`, `run-max-tokens` |
| Integrations | 2 | `sms-provider`, `sms-default-priority` |
| Language | 1 | `locale` |

### Keys the import never copies

| Reason | Keys | Examples | Owner |
|---|---:|---|---|
| credential | 20 | `anthropic-key`, `aws-secret-key`, `openai-key` | the provider's Integrations page, stored in Vault |
| integration connection | 15 | `aws-region`, `twilio-from-number`, `whatsapp-phone-number-id` | the provider connection record |
| derived by the stack | 18 | `llm-server-ctx-size`, `botmodels-host`, `vectordb-url` | installer / engine |
| bot record | 3 | `bot-name`, `bot-description`, `bot_description` | the bot editor |
| `.gbot` prompt files | 2 | `system-prompt`, `bot-system-prompt` | `PROMPT.md` |

## Operating an existing bot

1. Start the server and read the import lines for the bot.
2. Confirm `config-csv-imported-at` exists in that bot's settings.
3. Deleting `config.csv` afterwards changes nothing — and is the recommended end
   state. Keep it only if you are still reading it for an audit.
4. To change a value, use its owner. Editing the CSV has no effect, and there is
   no restart that makes it take effect: the monitor no longer reloads it.

## Guards

The mapping cannot drift from what is documented or read:

- `botserver/crates/botdrive/src/drive_monitor/types/config_import/guard_tests.rs`
  — a new source file that mentions `config.csv` outside the importer fails, the
  retired `sync_bot_config` entry point cannot come back, and every key in the
  BotBook table must have an owner row.
- `scripts/check_config_csv_retired.py` — the same rules as a repository check,
  plus the reverse direction: a key in the owner table that the BotBook never
  advertises fails too, so no setting can hide from the operator.

## Related

- [.gbot Bot Configuration](../02-architecture-packages/gbot.md) — the `.gbot` directory and the full 109-key table
- [Settings - User Preferences](../07-user-interface/apps/settings.md) — the per-bot Settings screens
- [Integrations - Connector Platform](../07-user-interface/apps/integrations.md) — provider credentials and connection fields
- [Secrets Management](./secrets-management.md) — what lives in Vault and how it is fetched
- [Environment Variables](./environment-variables.md) — the twelve variables that are not settings
- [LLM Configuration](./llm-config.md) — the model settings in detail
