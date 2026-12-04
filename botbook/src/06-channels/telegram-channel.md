# Telegram Channel 🟡 BETA

Telegram sends messages to the bot through a webhook: the platform posts each
update to `/webhook/telegram`, the bot resolves the conversation, stores any
attachment in Drive and routes the content through the normal bot pipeline.

## Configuration

Both keys are **secrets** (the key name contains `token`/`secret`), so they are
stored in **Vault** — never in `config.csv` (the drive monitor skips sensitive
keys found there) and never in a script:

| Key | Required | Purpose |
|-----|----------|---------|
| `telegram-bot-token` | yes | Bot token issued by [@BotFather](https://t.me/BotFather). Used for `getFile`, downloads and all outbound calls. |
| `telegram-webhook-secret` | yes | Secret token that Telegram echoes in the `X-Telegram-Bot-Api-Secret-Token` header. Without it every delivery is refused with `503` (#2142) — the endpoint never accepts unsigned updates. |

Write them to the bot's Vault path `secret/gbo/{org_id}/{branch_id}/{bot_id}`:

```bash
vault kv put secret/gbo/<org_id>/<branch_id>/<bot_id> \
  telegram-bot-token=123456:ABC-DEF... \
  telegram-webhook-secret=a-long-random-string
```

Resolve `org_id`/`branch_id`/`bot_id` from `SELECT id, org_id, branch_id FROM
bots WHERE name = '<bot>';`. The value is read per bot at request time
(`ConfigManager::get_config`: Vault → DB fallback → env), so a shared
deployment keeps one token per bot.

Missing `telegram-bot-token` is reported as
`Telegram bot token not configured` in the log, and outbound calls fail.

## Registering the webhook

Point Telegram at the bot server and **always** include `secret_token`: a bot
without `telegram-webhook-secret` refuses every delivery (`503`), so a webhook
registered without the secret receives nothing (#2142). Two URL shapes are
served:

| URL | Bot used |
|-----|----------|
| `/webhook/telegram` | the workspace default bot (`bots.is_default_for_branch`) |
| `/webhook/telegram/{bot_name}` | the bot named in the path (name or slug) |

Prefer the per-bot URL on shared deployments: every bot gets its own webhook,
so deliveries always land on the right conversation instead of the single
default bot. An unknown bot name in the path is rejected with `404`.

```bash
curl -X POST "https://api.telegram.org/bot<TOKEN>/setWebhook" \
  -H "Content-Type: application/json" \
  -d '{"url": "https://your-host/webhook/telegram/<bot_name>", "secret_token": "<SECRET>"}'
```

Verify and inspect:

```bash
curl -s "https://api.telegram.org/bot<TOKEN>/getWebhookInfo" | python3 -m json.tool
curl -s "https://api.telegram.org/bot<TOKEN>/deleteWebhook"
```

The endpoint accepts the Bot API update payload directly (`message`,
`edited_message` and `callback_query`) and always answers `200` once the
delivery is accepted, so Telegram does not retry.

## Endpoints

| Method | Path | Auth | Purpose |
|--------|------|------|---------|
| `POST` | `/webhook/telegram` | anonymous + mandatory secret token | Inbound updates for the default bot |
| `POST` | `/webhook/telegram/{bot_name}` | anonymous + mandatory secret token | Inbound updates for the named bot |
| `POST` | `/api/telegram/send` | authenticated (`/api/telegram/**` permission) | Send a message from a script or integration |

The inbound paths are anonymous because Telegram holds no token — it is a
transport gate, and the authenticity check happens in the handler. Each
inbound route is also exempt from CSRF for the same reason; the outbound
`/api/telegram/send` route keeps its RBAC permission.

## Media ingestion (#1329)

Photos, documents, voice notes, audio tracks and videos are downloaded through
the Bot API and stored in the bot's Drive before the bot sees the message:

```
{bot}.gbai/{bot}.gbdrive/inbox/{generated-name}.{ext}
```

The conversation then carries a marker instead of a placeholder, so a BASIC
script can act on the real path:

| Update type | Marker |
|-------------|--------|
| `photo` | `[image] inbox/9f3c...jpg` |
| `document` | `[document] inbox/report.pdf` |
| `voice` | `[voice] inbox/4a1d...ogg` |
| `audio` | `[audio] inbox/song.mp3` |
| `video` | `[video] inbox/clip.mp4` |

A caption is appended on the following lines. When the download or the Drive
write fails, the marker is still produced with the reason, so the conversation
never becomes empty without explanation:

```
[image] (not stored: getFile failed: Telegram bot token not configured)
```

Storage rules:

- Telegram refuses `getFile` above 20 MB; such a file is skipped with an
  explicit reason.
- Image names are opaque (no user-controlled file name); document names keep
  their original stem with a sanitized name, and a traversing name is rejected.
- Media lands in `inbox/` first — a filing tool (for example the
  `classify_media` template) decides the final folder.

Because the bot receives a Drive path, `CLASSIFY IMAGE "inbox/9f3c.jpg"`,
`GET "inbox/report.pdf"` and any filing keyword work without extra glue. See
[Multimodal](../10-configuration-deployment/multimodal.md) for the classification keywords.

## Sessions and routing

Each Telegram `chat_id` maps to one session (`telegram:{chat_id}`), created on
first contact and reused afterwards. While a session has an `assigned_to`
value, messages go to the attendant queue instead of the bot; otherwise they
run through the normal pipeline — suggestions, tools and knowledge base
included. Inline keyboard callbacks are routed back to the bot as message text.

## Troubleshooting

| Symptom | Cause | Fix |
|---------|-------|-----|
| Telegram reports `401` / delivery failing | `telegram-webhook-secret` is set but the webhook was registered without `secret_token`, or the values differ | Re-run `setWebhook` with the same secret, or clear the key |
| `Telegram bot token not configured` | `telegram-bot-token` missing for that bot | Write it to the bot's Vault path (`secret/gbo/{org_id}/{branch_id}/{bot_id}`) |
| Outbound messages fail | revoke/reissued token, or the bot was not started with the `telegram` feature | Update `telegram-bot-token`; confirm the build enables `telegram` (it is part of the default feature set) |
| `[image] (not stored: ...)` in the conversation | download from Telegram failed (token, size limit, network) | Read the reason in the marker; check `getWebhookInfo` and the bot token |
| Attachment missing from Drive | the `inbox/` write failed | Confirm the bot's Drive workspace is mounted for the bot id resolved by the channel |

## See Also

- [Channels](./channels.md) — messaging platform setup
- [Multimodal](../10-configuration-deployment/multimodal.md) — image/audio/video classification keywords
- [Teams Channel](./teams-channel.md) — the other BETA chat channel
- [Permissions Reference](../09-security/permissions-reference.md) — RBAC route permissions

## Related

- [Sessions and channels](../01-getting-started/sessions.md) — how a channel maps to a session
- [Configuration and deployment](../10-configuration-deployment/) — channel configuration
- [Channels](./) — the shared webhook and routing layer
