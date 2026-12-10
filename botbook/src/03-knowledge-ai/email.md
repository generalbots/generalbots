# Email Integration

Mail is provided by the `botemail` crate and surfaced by the Mail app. Accounts
are IMAP/SMTP or provider OAuth; reading, sending, drafts, folders, labels,
search and attachments are implemented.

## Accounts and storage

| Table | Contents |
|---|---|
| `user_email_accounts` | IMAP/SMTP host, port, username, `password_encrypted`, OAuth `access_token_encrypted` / `refresh_token_encrypted`, active flag |
| `email_drafts` | To/Cc/Bcc, subject, body and attachment metadata for an unsent message |
| `email_folders` | Cached IMAP folder names, paths, unread/total counts and last sync |
| `email_labels`, `email_label_assignments` | Labels and their assignment to messages |

Credentials are sealed with AES-256-GCM under the platform master key in Vault
`secret/gbo/encryption` (`master_key`); a legacy Base64 value is re-sealed on
its first read (`botemail/src/credential_migration.rs`). There are no
`EMAIL_IMAP_SERVER` / `EMAIL_SMTP_SERVER` environment variables, and the build
feature is `mail`, not `email`.

## Reading and sending

The poller syncs accounts in the background and records a sync error when a
pass fails. The app and the API support folders, search, read/unread, labels,
archive/delete, drafts, attachments and provider OAuth. `SEND MAIL` takes four
positional arguments — `SEND MAIL "to@x.com", "subject", "body", "attachments"`
— and `CREATE DRAFT` saves a draft. There is no `GET_EMAILS`,
`MARK_AS_READ` or `CREATE TICKET` keyword; mailbox reads use the `/api/email/*`
routes or the app's own operations.

Provider rate limits apply, and the account row keeps the reason for the last
failed sync. See [Mail](./../07-user-interface/apps/mail.md) for the interface.
