# WhatsApp Channel 🟡 BETA

General Bots talks to WhatsApp through Meta's Cloud API directly, without a
business-solution provider in between. Meta posts each delivery to
`/api/whatsapp/webhook`, the `botwhatsapp` crate normalises it, and the content
runs through the same bot pipeline as every other channel. Replies are buffered
for the turn and delivered as plain text messages.

This page documents what the channel does today and how to configure it. The
endpoint contract is in [WhatsApp API](../08-rest-api-tools/whatsapp-api.md).

## What the channel does

| Capability | Status | Evidence |
|---|---|---|
| Inbound text | ✅ | `webhooks::normalize_payload` → `process_incoming_message` (`botwhatsapp/src/webhooks.rs:164`) |
| Inbound button and list replies | ✅ | the reply *title* is used as the message text (`utils.rs:169-185`) |
| Inbound media (image, video, audio, document, sticker) | ✅ | downloaded with the bot's access token and stored in Drive `inbox/` (`media.rs:39-126`) |
| Outbound text | ✅ | one `type: "text"` message per 4096-byte part (`message_processing.rs:117`, `utils.rs:61`) |
| Outbound media, buttons, lists, templates | ❌ | the send path builds text bodies only (`botserver/src/whatsapp/mod.rs:203-208`) |
| Chat suggestions | ❌ | `supports_suggestions()` returns `false` (`botserver/src/whatsapp/mod.rs:113`) |
| Audio transcription | ❌ | `transcribe_audio` always returns an error (`botserver/src/whatsapp/mod.rs:281`) |
| Streaming | ❌ | `supports_streaming()` returns `false`; each turn is one delivery (`:112`) |

An inbound attachment reaches the model as a marker line, not as a file:
`[image] inbox/a1b2.jpg` followed by the caption when Meta sent one
(`botwhatsapp/src/media.rs:218`).

## Credentials

The adapter reads six values when the router is built
(`botserver/src/whatsapp/mod.rs:130-160`). All six are the fields of the bot's
**WhatsApp Business** connection in the Integrations app: saving the form calls
`PUT /api/bots/:id/integration-connections`, the secret-shaped fields go to that
connection's Vault entry and the phone/WABA ids and base URL to the connection
row (`botintegrations/src/runtime_credentials.rs:62-94,168-213`). The adapter
still asks for the legacy key names; `read_legacy_key` translates between the two
spellings.

| Integrations field | Legacy key | Required | Purpose |
|---|---|---|---|
| **Phone Number ID** | `whatsapp-phone-number-id` / `whatsapp_phone_number_id` | yes | Phone number id used in the Graph URL; also the value that binds an inbound delivery to a bot |
| **Access Token** | `whatsapp-api-key` / `whatsapp_api_key` | yes | Bearer token for Graph API calls, stored in Vault |
| **Webhook Verify Token** | `whatsapp-verify-token` / `whatsapp_verify_token` | yes | Expected `hub.verify_token` on the subscription handshake, stored in Vault; the handshake is refused without it |
| **App Secret** | `whatsapp-app-secret` / `whatsapp_app_secret` | yes | HMAC key for `X-Hub-Signature-256`, stored in Vault; without it every delivery is refused |
| **WABA ID** | `whatsapp-business-account-id` / `whatsapp_business_account_id` | no | WhatsApp Business Account id; read but not used by the send path |
| **Graph API Base URL** | `whatsapp-api-url` / `whatsapp_api_url` | no | Graph base URL; defaults to `https://graph.facebook.com/v21.0` |

The Access Token, Webhook Verify Token and App Secret are the only secret-shaped
fields of the six; the three non-secret values are stored on the connection row.
There is no second place to set them: `bot_configuration`, the environment and
the retired `config.csv` are never read for these keys
(`runtime_credentials.rs:11-18`).

The router captures the six values once, when it is built, so a credential change
made in Integrations needs a botserver restart before the WhatsApp routes use it.
`GET /api/whatsapp/status` is the check after the restart.

## Bind a phone number to a bot

An inbound delivery names its `phone_number_id`. The channel looks for a bot with
an active WhatsApp connection whose `configuration.phone_number_id` matches
(`find_bot_by_connection_field` in
`botintegrations/src/runtime_credentials.rs:220-245`, called from
`botserver/src/whatsapp/mod.rs:17-27`). When nothing matches it falls back to the
first active bot, preferring a bot literally named `cristo` (`:29`). A number that
no bot claims therefore answers as the wrong bot rather than failing, so connect
WhatsApp with that number's **Phone Number ID** on every bot that owns a number.

The outbound API names a bot with `bot_id`. Without it the call does **not**
look the recipient up: `get_bot_for_phone` ignores the number and returns the
same default bot (`botwhatsapp/src/session_management.rs:123-134`), so pass
`bot_id` whenever the workspace holds more than one WhatsApp number.

## Configure Meta

1. Create a Meta app at `developers.facebook.com` and add the WhatsApp product.
2. Register the business number and copy its **Phone Number ID** and **WABA ID**.
3. Create a permanent System User token scoped to that number and paste it into
   the connection's **Access Token** field.
4. Set the callback URL to `https://<your-host>/api/whatsapp/webhook`, enter the
   **Webhook Verify Token**, and subscribe to the `messages` field.
5. Paste the app secret into **App Secret**. Meta signs every POST with it, and
   the endpoint refuses unsigned deliveries.

The handshake is a `GET` on the same path: the handler requires
`hub.mode=subscribe`, compares `hub.verify_token` in constant time and echoes
`hub.challenge` verbatim (`botwhatsapp/src/webhooks.rs:100-123`). A wrong mode or
token answers `403`; a missing challenge answers `400`.

## Webhook security

Every `POST` must carry `X-Hub-Signature-256: sha256=<hex>`, the HMAC-SHA256 of
the **raw** request bytes keyed with the app secret. The gate fails closed
(`botwhatsapp/src/webhooks.rs:140-154`):

| App secret | Signature | Result |
|---|---|---|
| empty | anything | `403` — every delivery refused |
| set | valid, lowercase hex | processed |
| set | missing, malformed, uppercase or wrong | `403` |

Meta retries a delivery whose `200` is slow, and media ingestion is slow, so the
channel remembers the last 1,000 message ids and drops a repeat
(`webhooks.rs:66-95`). `statuses` entries are logged and are not turns;
`object` values other than `whatsapp_business_account` answer `200 ignored`.

## Sending a message from a bot

Inside an inbound conversation, `TALK` is enough: the reply is buffered, HTML is
stripped and the text is sent back to that phone number.

For anything else, `POST /api/whatsapp/send`. The Basic keywords that name a
channel do **not** deliver over WhatsApp in this runtime:

| Attempt | Result |
|---|---|
| `TALK "…"` in an inbound turn | sent to the sender |
| `POST /api/whatsapp/send` | sent; see the [API page](../08-rest-api-tools/whatsapp-api.md) |
| `SEND TO "whatsapp:+5511…", "…"` | error — the adapter is a stub (`botbasic_comms/.../send_message.rs:6`) |
| `SEND FILE TO "whatsapp:+5511…", file` | error — no media-upload adapter (`send_file_to_recipient.rs:138`) |
| `SEND_TEMPLATE "…", "+5511…", "whatsapp"` | returns `success: true` / `status: "queued"` without calling a provider (`messaging/send_template/sending.rs:56`) |
| Campaign or `/api/crm/whatsapp/send` | `send_whatsapp` is wired to a stub returning `"stub"` (`main_module/routes/feature_routers/make_saas_router.rs:225`) |

Treat the template and campaign rows as unavailable, not as slow: no Graph call
is made.

## Limits and format

- **Message length.** Outbound text is split at 4,096 bytes on line boundaries
  where possible (`utils.rs:61`).
- **Phone numbers.** `format_phone_number` keeps digits only, drops one leading
  zero and prefixes `55` unless the number already starts with `5`
  (`utils.rs:1`). That assumes a Brazilian number: a US number `14155551234`
  becomes `5514155551234`. Send numbers whose country code begins with `5`, or
  normalise them before the call.
- **24-hour window.** Outside the 24 hours that follow a user message, Meta only
  delivers approved templates. The channel cannot send templates (see above), so
  a business-initiated message has to be started by the user or sent from
  WhatsApp Manager.

## Troubleshooting

| Symptom | Cause | Check |
|---|---|---|
| `403 Webhook signature not configured` | **App Secret** empty on the WhatsApp Business connection | fill it in Integrations, then restart botserver |
| `403 Invalid signature` | wrong app secret, or the body was re-serialised before hashing | secret matches Meta, raw bytes |
| `403 Invalid verify token` | **Webhook Verify Token** differs from Meta | compare the two exactly |
| Deliveries processed by the wrong bot | no **Phone Number ID** match | the `phone_number_id` of each bot's WhatsApp connection |
| `WhatsApp not configured: missing phone_number_id or api_key` in the log | one of the two required keys is empty | status endpoint |
| Message sent but the reply never arrives | access token expired or number not in the test list | Meta API Setup |
| Reply truncated at a paragraph | 4,096-byte split | expected behaviour |
| Bot answers that media or templates are unavailable | capability absent, by design | table above |

`GET /api/whatsapp/status` reports `configured` only when both the Webhook Verify
Token and the Access Token of the bot's WhatsApp Business connection resolve; it
is the fastest check after a restart.

## Related

- [WhatsApp API](../08-rest-api-tools/whatsapp-api.md) — routes, bodies, responses
- [Channel Integrations](./channels.md) — the shared `ChannelAdapter` contract
- [Signature Matrix](./signature-matrix.md) — provider signature comparison
- [Connect WhatsApp](../07-user-interface/how-to/connect-whatsapp.md) — the same setup from the UI
