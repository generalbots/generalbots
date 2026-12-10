# ON EMAIL 🟡 BETA

`ON EMAIL` registers an email monitor for the bot. It is a runtime keyword that
writes an automation row; it does not read a mailbox by itself.

## Syntax

```basic
ON EMAIL "inbox@example.com"
ON EMAIL "inbox@example.com" FROM "customer@example.com"
ON EMAIL "inbox@example.com" SUBJECT "invoice"
```

The first argument is the monitored mailbox address. `FROM` and `SUBJECT`
narrow the messages that trigger the script. The keyword returns the number of
rows affected, or raises an error when registration fails.

## Example

```basic
ON EMAIL "support@example.com" FROM "vip@example.com"
TALK "A VIP message arrived"
```

## Limits

- The mailbox must be configured in the Integrations app; the keyword only
  registers the monitor row.
- The script name is generated from the mailbox (and the filters). The trigger
  runs that script, not the whole enclosing file as a callback.
- The old forms that use a provider name (`ON EMAIL FROM ...` as a separate
  keyword) are not separate registrations; use the quoted mailbox plus `FROM`.
- `ON EMAIL` conflicts with `SET SCHEDULE`, `WEBHOOK`, `ON UPDATE OF` and
  `ON CHANGE` in the same script (`E-BAS-0001`).

Implementation: `botserver/crates/botbasic_comms/src/keywords/on_email/registration.rs`.

See also [SEND MAIL](./keyword-send-mail.md) and
[the generated messaging reference](./generated/messaging.md).
