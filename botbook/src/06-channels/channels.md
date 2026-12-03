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
[chapter index](./README.md#inbound-channel-webhooks) lists them per channel.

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
