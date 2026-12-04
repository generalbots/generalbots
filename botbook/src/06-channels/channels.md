# Channel Integrations 🟡 BETA

General Bots connects to messaging platforms through one contract: a crate
implements `botlib::traits::ChannelAdapter`, mounts its own routes and reads its
credentials from Vault. This page explains the contract and lists the channels;
each channel's own page carries the setup.

## Supported Channels

| Channel | Crate | Credentials | Page |
|---|---|---|---|
| WhatsApp | `botwhatsapp` | Vault `whatsapp_api_key`; `config.csv` `whatsapp-phone-number-id` | [WhatsApp Channel](./whatsapp-channel.md) |
| Telegram | `bottelegram` | Vault `telegram-bot-token`, `telegram-webhook-secret` | [Telegram Channel](./telegram-channel.md) |
| Microsoft Teams | `botmsteams` | `config.csv` `teams-app-id`; Vault `teams-app-password` | [Teams Channel](./teams-channel.md) |
| Twilio SMS | `botchannels::twilio_sms` | Vault `twilio-account-sid`, `twilio-auth-token` | [SMS Providers](../10-configuration-deployment/sms-providers.md) |

## Outbound publishing providers

Publishing to a social platform is a second trait, `ChannelProvider`
(`botserver/crates/botchannels/src/lib.rs:164-174`): `channel_type`,
`max_text_length`, `supports_images|video|links`, `post`, `validate_credentials`
and `refresh_token`. Credentials are a `ChannelCredentials` variant
(`OAuth { access_token, refresh_token, .. }` and the key-based variants) carried
by a `ChannelAccount`, not `config.csv` keys.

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

## Adding a Channel

A channel is a crate in `botserver/crates/` that implements **one** contract:

```rust
// botlib/src/traits/core.rs
pub trait ChannelAdapter: Send + Sync + Debug { .. }
```

There is a single entry point, `botlib::traits::ChannelAdapter`. The web and
voice runtime adapters and the Telegram, Instagram and Teams adapters all
implement it, so anything holding `Arc<dyn ChannelAdapter>` can drive any
transport. Per-channel crates re-export the trait
(`pub use botlib::traits::ChannelAdapter;`) instead of declaring their own.

A new channel therefore:

1. implements `botlib::traits::ChannelAdapter` for its adapter struct;
2. implements `channel_type` (stable id, e.g. `"matrix"`), `display_name`,
   `is_configured` and — when the transport can deliver a full bot response —
   `send_bot_response`;
3. inherits the defaults for `send_message` (synchronous delivery), the
   connection-tracking methods and the voice-session methods. The defaults
   return an explicit "not supported" error instead of pretending to work;
4. mounts its routes on the `Router` the botserver builds, with the
   credentials read from Vault under `secret/gbo/{org}/{branch}/{bot}/{channel}`.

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
