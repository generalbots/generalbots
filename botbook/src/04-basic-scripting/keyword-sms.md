# SEND SMS 🟡 BETA

`SEND SMS` sends a text message through the bot's configured SMS provider.

## Syntax

```basic
SEND SMS phone, message
SEND SMS phone, message, priority
SEND SMS phone, message, provider
SEND SMS phone, message, provider, priority
```

The compiler rewrites both `SEND SMS` and `SEND_SMS` to the registered
`send_sms(phone, message, …)` function. `priority` is `low`, `normal`, `high`,
`urgent` or `critical`. The third argument is treated as a priority when it
matches one of those words and as a provider override otherwise. The four
argument form sets provider and priority explicitly.

## Result

The keyword returns a map: `success`, `message_id`, `provider`, `to`,
`priority`, and `error` when the send failed. A provider that is not connected
raises an error naming the provider; there is no fallback provider.

## Example

```basic
HEAR phone AS TEXT "Phone number:"
result = SEND SMS phone, "Your order shipped", "high"
IF result.success THEN
    TALK "Sent: " + result.message_id
ELSE
    TALK "SMS failed: " + result.error
END IF
```

## Limits

- The provider is selected by `sms-provider` in the bot configuration and its
  credentials come from the Integrations app.
- A four-argument form chooses both provider and priority; the positional
  meaning is ambiguous by design (a known priority word vs a provider name).
- There is no bare `SMS` statement and no compatibility alias for it. The
  bare spelling is unregistered and listed as unavailable in the catalog
  (`SEND SMS phone, message` is the form); `SEND_SMS` is accepted as the
  underscored spelling of the same keyword.
- Message length and encoding limits are provider-specific.

Implementation: `botserver/crates/botbasic_comms/src/keywords/sms/`.

See also [SEND MAIL](./keyword-send-mail.md) and
[the generated messaging reference](./generated/messaging.md).
