# Channel Integrations 🟡 BETA

General Bots connects to messaging platforms through one contract: a crate
implements `botlib::traits::ChannelAdapter`, mounts its own routes and reads its
credentials from the bot's Integrations connection (the secret in that
connection's Vault entry). This page explains the contract and lists the channels;
each channel's own page carries the setup.

## Supported Channels

The gateway registry is `PLATFORMS` in
`botserver/src/core/bot/messaging_gateway/roster.rs`. Every row names the
component that actually sends the bot's answer (`DeliveryPath` in
`botserver/src/core/bot/messaging_gateway/platform.rs`), because "the platform is
documented" and "the gateway sends its replies" are different claims. A platform
this build cannot deliver is published as *pending* and is never counted.

### Delivered end to end

The answer path runs the bot pipeline on the inbound turn and sends the reply on
the platform.

| Platform | Channel id | Sent by | Credential fields (legacy key names) | Page |
|---|---|---|---|---|
| Web Chat | `web` | Suite socket (`core/bot/ws/`) | — | [Chat](../07-user-interface/apps/chat.md) |
| Telegram | `telegram` | `bottelegram` | Telegram → **Bot Token**, **Webhook Secret** (`telegram-bot-token`, `telegram-webhook-secret`) | [Telegram Channel](./telegram-channel.md) |
| WhatsApp | `whatsapp` | `botwhatsapp` | WhatsApp Business → **Phone Number ID**, **Access Token**, **Webhook Verify Token**, **App Secret** (`whatsapp-phone-number-id`, …) | [WhatsApp Channel](./whatsapp-channel.md) |
| Instagram | `instagram` | `botinstagram` | Instagram → **Access Token**, **Facebook Page ID**, **App Secret**, **Webhook Verify Token** (`instagram-access-token`, …) | — |
| Microsoft Teams | `msteams` | `botmsteams` | Microsoft Teams → **Microsoft App ID**, **App Client Secret**, **Tenant ID** (`teams-app-id`, …) | [Teams Channel](./teams-channel.md) |
| Mattermost | `mattermost` | Gateway transport (`http_json.rs`) | `mattermost-access-token`, `mattermost-server-url`, `mattermost-verify-token` | — |

The names in parentheses are the legacy keys the adapters still ask for. For
Telegram, WhatsApp, Instagram and Microsoft Teams each resolves from the bot's
active connection, so the operator sets the labelled field in the Integrations
app, never a CSV row (`botintegrations/src/runtime_credentials.rs:76-125`).
Mattermost has no Integrations provider yet and keeps the bot configuration path.

These four crates compile in a default build: the `whatsapp`, `telegram`,
`instagram` and `msteams` Cargo features are listed in `all-apps`, which
`default` enables (`botserver/Cargo.toml`). A lean build that leaves one out
reports `adapter_unavailable` for that row instead of advertising it.

Mattermost is the one platform the gateway itself answers: its outgoing webhook
is posted to `POST /api/channels/mattermost/webhook?bot=<uuid>`, normalised by
`botserver/src/core/bot/messaging_gateway/inbound.rs`, answered by the same
pipeline the socket uses (`run_pipeline_for_channel`) and sent back through the
Mattermost `SendContract` (`POST {server-url}/api/v4/posts`). The route is
anonymous because the platform posts it, so the handler proves the delivery with
`mattermost-verify-token` (the outgoing webhook's own token, compared in constant
time) and refuses an unconfigured one. A threaded message answers inside its own
thread (`root_id`), and the per-turn guard refuses a second answer for a payload
the platform redelivers.

### Gateway transport, not wired to the answer pipeline

The rows below have a send transport in the binary
(`botserver/src/core/bot/messaging_gateway/http_json.rs`, one `SendContract` per
platform in `contracts.rs`) and the planner reports it, but no inbound-to-answer
caller drives it yet: `POST /api/channels/{platform}/inbound` admits the turn to
its per-chat session, and `POST /api/channels/{platform}/plan` previews the
delivery, but a bot reply on these platforms is **not** sent by the current
build. Treat them as prepared transports, not as connected channels.

| Platform | Channel id | Credentials (exact keys) |
|---|---|---|
| Facebook Messenger | `messenger` | `messenger-access-token`, `messenger-verify-token`, `messenger-app-secret` |
| Slack | `slack` | `slack-bot-token`, `slack-signing-secret`, `slack-app-id` |
| Discord | `discord` | `discord-bot-token`, `discord-client-id`, `discord-client-secret`, `discord-public-key` |
| Matrix | `matrix` | `matrix-access-token`, `matrix-server-url` |
| Google Chat | `googlechat` | `googlechat-access-token`, `googlechat-service-account` |
| LINE | `line` | `line-access-token`, `line-channel-secret` |
| Viber | `viber` | `viber-auth-token`, `viber-sender-id` |
| WeChat | `wechat` | `wechat-app-id`, `wechat-app-secret`, `wechat-access-token` |
| KakaoTalk | `kakao` | `kakao-access-token` |
| Zalo | `zalo` | `zalo-access-token`, `zalo-app-secret` |
| Threema | `threema` | `threema-gateway-secret`, `threema-from-id` |
| Wire | `wire` | `wire-access-token`, `wire-client-id` |
| Rocket.Chat | `rocketchat` | `rocketchat-auth-token`, `rocketchat-user-id`, `rocketchat-server-url` |

### Published as pending

`PENDING_PLATFORMS` in the same file holds the families with no delivery path in
a default build. They are published with their status and are not counted as
reachable.

| Platform | Channel id | Why it is pending |
|---|---|---|
| Voice | `voice` | No telephony transport exists in the tree. The built-in `VoiceAdapter` is a placeholder that logs and returns success, so no call can be placed. Voice *notes* still travel as audio attachments. |
| Email | `email` | Mail leaves through `SEND MAIL` (SMTP) and arrives through IMAP indexing (`botemail`, `botbasic_comms`), not through a gateway adapter. |
| SMS | `sms` | Delivered by the `botchannels::twilio_sms` provider, not through a gateway adapter; see [SMS Providers](../10-configuration-deployment/sms-providers.md). |
| Signal | `signal` | No bot send API and no adapter; the gateway cannot deliver a turn. |
| Mastodon | `mastodon` | No gateway adapter; posting is a `botchannels` provider concern. |

### What the published matrix reports

`GET /api/channels/matrix` and `GET /api/channels/matrix/{platform}`
(`botserver/src/core/bot/messaging_gateway/routes.rs`) publish one row per
deliverable platform plus a `pending` array and a `summary`:

| Field | Meaning |
|---|---|
| `delivery` | `socket`, `channel-crate:<name>` or `gateway-http` for a deliverable row; `unavailable` when this build did not compile the adapter; the `pending` array carries `none` |
| `end_to_end` | `true` for `socket`, every `channel-crate:*` row, and the `gateway-http` row whose inbound route answers the turn (`mattermost`); `false` for a row that has a send contract but no inbound-to-answer route |
| `connection` | `ready`, `missing_credentials`, `adapter_unavailable` or `unknown` |
| `capabilities` | voice, images, files, threads, reactions, typing, streaming — the platform fact intersected with the adapter compiled in and the credentials present |
| `credential_fields` | the exact keys the adapter reads; no value is ever published |
| `summary` | `platforms_documented` (== `platforms_deliverable`), `platforms_end_to_end`, `platforms_pending`, `platforms_total` |

A channel with no credentials reports `missing_credentials` and every
capability as `no`; a turn on it degrades with the localized
`channel-gateway-degrade-no-credentials` note instead of failing. A turn for a
platform this build cannot reach carries
`channel-gateway-degrade-adapter-unavailable`. Both notes live in
`botlib/locales/*/channels-gateway.ftl`.

Credentials are owned by each bot's Integrations connection: the Integrations form
writes the connection's Vault entry (secret-shaped fields) and its
`configuration` object (ids, numbers, regions, base URLs), and the adapter reads
them through `botintegrations::runtime_credentials`. `credential_fields` in the
matrix still publishes the legacy key names the adapter asks for, because those
are what the code calls; no value is ever published.

## Outbound publishing providers

Publishing to a social platform is a second trait, `ChannelProvider`
(`botserver/crates/botchannels/src/lib.rs:164-174`): `channel_type`,
`max_text_length`, `supports_images|video|links`, `post`, `validate_credentials`
and `refresh_token`. Credentials are a `ChannelCredentials` variant
(`OAuth { access_token, refresh_token, .. }` and the key-based variants) carried
by a `ChannelAccount`, not by a bot configuration key.

`ChannelManager::register_default_providers()`
(`botserver/crates/botchannels/src/register_provider.rs:25-42`) is the authority
for what can actually publish:

| Platform | Provider module | Registered at boot |
|---|---|---|
| Bluesky | `botchannels::bluesky` | ✅ |
| Threads | `botchannels::threads` | ✅ |
| Discord | `botchannels::discord` | ✅ |
| Pinterest | `botchannels::pinterest` | ✅ |
| Snapchat | `botchannels::snapchat` | ✅ |
| TikTok | `botchannels::tiktok` | ✅ |
| WeChat | `botchannels::wechat` | ✅ |
| YouTube | `botchannels::youtube` | ❌ implements the trait, not in `register_default_providers()` |
| Reddit | `botchannels::reddit` | ❌ implements the trait, not in `register_default_providers()` |

`ChannelType` also carries `Facebook`, `Instagram`, `LinkedIn`, `Twitter`,
`WhatsApp`, `Telegram` and `TwilioSms`, but only the seven registered providers
publish through `ChannelManager`. Those platforms are reached another way:
WhatsApp, Telegram and Teams are chat transports in their own crates
(`botwhatsapp`, `bottelegram`, `botmsteams`), Instagram posts through
`botinstagram::adapter` (`post_to_instagram`, `send_instagram_message`) and
arrives as an inbound webhook, and the `POST TO` keyword family lives in
`botserver/crates/botbasic_comms/src/keywords/social/`. Read
[POST TO](../04-basic-scripting/keyword-post-to.md) before assuming a script can
reach a platform from `ChannelManager` alone.

## Group chat with named agents

One person can keep a **roster of named agents** — persistent, addressable
assistants with a `@handle`, a role, their own instructions and an enabled flag —
and address several of them in one message. This is the named-agent roster in
`botserver/crates/botagent/src/roster/`, not the platform registry
(`messaging_gateway/roster.rs`) listed above. The roster is per person: every
operation takes its owner from the authenticated caller, never from the request,
so one person cannot read or edit another person's agents.

| Route | Effect |
|---|---|
| `GET /api/agents` | the caller's roster, in delivery order |
| `POST /api/agents` | create one agent (`name`, `role`, `instructions`, `enabled`; disabled only when the request says so) |
| `GET /api/agents/:id` | one agent of the caller |
| `PATCH /api/agents/:id` | edit the fields the request carries; an omitted field keeps its value |
| `DELETE /api/agents/:id` | remove one agent, answering `{deleted, name}` |

The handlers live in `botserver/crates/botagent/src/api/roster.rs` and answer
`{ "code": "…" }` bodies. A foreign id and a missing id are **indistinguishable**:
both answer `404` `unknown_agent_id`, so the roster stays owner-scoped without
confirming that someone else owns the id. A durable frame that carries another
person's agent is refused as `owner_mismatch` (`403`) before the roster folds it.

| Bound | Value |
|---|---|
| Agents per roster | 64 (`MAX_AGENTS`) |
| Handle length | 48 characters (`MAX_NAME_LEN`) |
| Role length | 120 characters (`MAX_ROLE_LEN`) |
| Instructions length | 8 192 characters (`MAX_INSTRUCTIONS_LEN`) |
| Handles | letters, digits, `-`, `_`, `.`, starting with a letter or digit; `@user` is reserved for the human participant |

### Addressing the room

Group routing runs on the chat socket (`botserver/src/core/bot/ws/roster_route.rs`),
so it applies to Web Chat; the other channels carry no roster turn. It is
compiled with the `agent-vm` feature, which the default build enables.

A user message that mentions at least one handle is a group message:

- **Turn order is the roster's order, not the mention order.** The plan sorts the
  addressed agents by creation time and then handle, so `@bob @ana` and
  `@ana @bob` run the same agents in the same order (`roster/routing.rs`). A
  replay, a retry and a parallel client therefore see one conversation.
- **A message that addresses `@user` and no agent is a broadcast**: every enabled
  agent answers. A message with no `@` at all is an ordinary single turn.
- **One bad handle refuses the whole message.** A handle that matches no agent is
  `unknown_agent`; a handle of a disabled agent is `agent_disabled`. Neither is
  silently dropped, so a typo cannot reach the wrong agent or leave half the room
  answering.
- **`@user` is the human, not an agent**, and an `@` that follows a letter or a
  digit belongs to an e-mail address, so `ana@example.com` addresses nobody.

### What the socket sends

A refusal is one frame of type `gb.agent_refused`, carrying `error_code` (the
typed code), the `refusal` object, `message_type: 2` and `is_complete: true`. No
model turn is spent on it. The codes are the ones `RosterError::code()` defines:
`unknown_agent`, `agent_disabled`, `unknown_agent_id`, `duplicate_name`,
`invalid_name`, `field_too_long`, `roster_full`, `owner_mismatch`,
`out_of_order` and `storage`.

Every frame of an agent's turn is stamped with `agent_id`, `agent_name`,
`agent_role` and `agent_order` (`core/bot/ws/session/bus_sink.rs`), so a client
can show each reply next to its agent even when the turns arrive back to back.
A reply recorded out of the planned order is refused with `out_of_order`
(`roster/routing.rs`), which keeps an answer from being attributed to the wrong
agent.

## Adding a Channel

A channel is a crate in `botserver/crates/` that implements **one** contract:

```rust
// botlib/src/traits/core.rs
pub trait ChannelAdapter: Send + Sync + Debug { .. }
```

There is a single entry point, `botlib::traits::ChannelAdapter`. The web
runtime adapter and the Telegram, Instagram and Teams adapters implement it, so
anything holding `Arc<dyn ChannelAdapter>` can drive those transports. The
built-in voice adapter is a placeholder: there is no telephony transport, which
is why `voice` is published as pending above. Per-channel crates re-export the
trait (`pub use botlib::traits::ChannelAdapter;`) instead of declaring their own.

A new channel therefore:

1. implements `botlib::traits::ChannelAdapter` for its adapter struct;
2. implements `channel_type` (stable id, e.g. `"matrix"`), `display_name`,
   `is_configured` and — when the transport can deliver a full bot response —
   `send_bot_response`;
3. inherits the defaults for `send_message` (synchronous delivery), the
   connection-tracking methods and the voice-session methods. The defaults
   return an explicit "not supported" error instead of pretending to work;
4. mounts its routes on the `Router` the botserver builds, with the
   credentials read from the bot's Integrations connection (secret fields in that
   connection's Vault entry).

Inbound webhooks normalise their payload through `receive_message`; anything
the channel cannot map to chat text returns `Ok(None)`.

A webhook route also needs three registrations before the platform can reach it:
an anonymous auth path, a CSRF exemption and an anonymous RBAC permission. The
[chapter index](./#inbound-channel-webhooks) lists them per channel.

## Sending Outside a Conversation

Replying with `TALK` inside an inbound turn works on every channel. Addressing
a channel from a script or a campaign is **not** uniform: WhatsApp accepts text
only through `POST /api/whatsapp/send`, while `SEND TO`, `SEND FILE TO` and the
campaign sender are not wired for it. Check the channel page before relying on a
Basic keyword to reach a user who did not message first.

## See Also

- [Service Catalog](./catalog.md) — external services and their credentials
- [Signature Matrix](./signature-matrix.md) — per-provider webhook signatures
- [Universal Messaging](../04-basic-scripting/universal-messaging.md) — the cross-channel keywords
