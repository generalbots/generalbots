# SEND MAIL 🟡 BETA

`SEND MAIL` sends an email through the bot's configured mailbox. The four
arguments are recipient, subject, body and attachments.

## Syntax

```basic
SEND MAIL "to@example.com", "Subject", "Body", ""
SEND MAIL "to@example.com", "Subject", "Body", ["a.pdf", "b.png"]
```

`SEND MAIL ... USING "account@example.com"` selects a specific connected mailbox
and takes three arguments plus `USING`; it has no attachments slot.

## Result

On success the keyword returns the provider message id as a string. On failure
it returns the user-facing failure text and also posts that text to the current
conversation; it does not raise. Check the value if the script must branch.

## Example

```basic
message_id = SEND MAIL "customer@example.com", "Your invoice", body, "invoices/42.pdf"
IF message_id != "" THEN
    TALK "Mail sent: " + message_id
END IF
```

## Limits

- The mailbox must be configured in the Integrations app; a missing relay
  produces a failure message, not an exception.
- The attachment argument is required. Use `""` for none, a path, or an array of
  paths.
- The body is text, not HTML with automatic escaping.
- The three-argument form is not registered; `SEND MAIL to, subject, body`
  without the fourth argument does not compile.
- `SEND_TEMPLATE` is the template-based alternative.

Implementation: `botserver/crates/botbasic_comms/src/keywords/send_mail/send_mail_keyword.rs`.

See also [SEND TEMPLATE](./keyword-send-template.md) and
[the generated social reference](./generated/social.md).
