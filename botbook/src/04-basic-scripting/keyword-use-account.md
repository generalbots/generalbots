# USE ACCOUNT 🟡 BETA

`USE ACCOUNT` attaches an already-connected source account to the session and
indexes its mail when the `mail` feature is enabled. It does not create the
connection.

## Syntax

```basic
USE ACCOUNT "user@example.com"
```

The argument is the email of a row in `connected_accounts` that is active and
belongs to the bot or the current user. The keyword returns unit on success and
raises an error when the account is missing.

## Example

```basic
USE ACCOUNT "finance@example.com"
invoices = FIND "invoices", "source=finance"
TALK "Loaded " + LEN(invoices) + " invoices"
```

## Limits

- Add the account first in the Sources app. `USE ACCOUNT` only reads the row;
  the error text says to configure it there.
- The account is session-scoped. It does not change the bot's global
  configuration.
- Mail indexing runs only when the build has the `mail` feature. Otherwise the
  account is attached without the IMAP index.
- There is no provider argument; the provider comes from the stored account.

Implementation: `botserver/crates/botbasic_data/src/keywords/use_account.rs`
(`add_account_to_session`).

See also [Use account and sources](/dev/en/03-core-engine/oauth-directory-sandbox.html)
and [the generated data reference](./generated/data.md).
