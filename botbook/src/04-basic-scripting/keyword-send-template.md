# SEND TEMPLATE 🟡 BETA

`SEND_TEMPLATE` sends a stored message template to one or more recipients,
filling its variables.

## Syntax

```basic
SEND_TEMPLATE recipient, "template_name", variables
```

`recipient` is an address or an array of addresses. `variables` is a map of
template placeholders. The template and its channel come from the messaging
templates configured for the bot.

## Example

```basic
SEND_TEMPLATE ["ana@example.com", "bo@example.com"], "welcome", #{
    name: "customer",
    order: order_id
}
```

## Limits

- The template must exist and be enabled for the channel (`email`, `whatsapp`,
  `sms`, `telegram` or `push`).
- The third argument is a map; a non-map value is sent as an empty variable set.
- `SEND_TEMPLATE` is a function-style registration; the spaced form is what
  scripts write.
- It does not take an attachments argument. Use `SEND MAIL` for attachments.
- Delivery failures are reported through the messaging layer; inspect the
  returned value or the conversation notice.

Implementation: `botserver/crates/botbasic_comms/src/keywords/send_mail/send_mail_keyword.rs`
and `keywords/messaging/send_template/`.

See also [SEND MAIL](./keyword-send-mail.md) and
[the generated social reference](./generated/social.md).
