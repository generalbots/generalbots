# Security policy: what it means for you

The [administration security policy](./security-policy-admin.md) is a map of
controls and modules. This page answers the question a person actually asks:
what does the platform protect, what does it leave to you, and where can you
check?

## What is protected for you

| Thing | What happens |
|---|---|
| **Messages and conversation content** | Stored encrypted (AES-256-GCM) in `message_history.content_encrypted` and the session store, not as plain text |
| **Your memory** | The notes in Settings › Memory are sealed with a key derived from your user id, so one person's rows cannot be decrypted with another person's key |
| **Attendance and external Drive content** | Encrypted with the same field-level scheme |
| **What the assistant does on your behalf** | An app action needs your approval unless you already granted that class; deletes and payments always ask |
| **The approval record** | Every allow/deny decision is written to an audit table with hashes of the arguments, not the argument values |
| **Uploads** | Size, filename, extension, MIME, magic bytes, archive bombs and the malware verdict are checked before a file is written |
| **Sign-in** | Tokens are signed and verified server-side; security headers are applied to API, suite, cloud and login responses |

These are the claims the code implements, each cited in the administration page.
Where a control belongs to the operator — disk encryption, backups, the TLS
proxy, the identity directory — this book says so instead of implying the
application does it.

## What is not protected by the application

| Area | Reality |
|---|---|
| **Encryption at rest for files, database files and backups** | Not implemented in the application; it belongs to the storage or disk layer |
| **TLS** | The server speaks plain HTTP; the proxy terminates TLS |
| **MFA enforcement** | The TOTP verifier exists and works; nothing forces you to enrol |
| **Retention of conversations** | There is no per-data-type retention for messages or files — nothing purges conversation history by age |
| **Backups and restore drills** | Host scripts, not an application feature |

Trash is the one retention window you will notice: a deleted Drive item stays in
the trash for 30 days before it is purged. Terminal audit records are kept for
90 days. Neither is a general conversation-retention policy.

## What you can do

- **Change your password** in Settings › Security, or through
  `POST /api/auth/password`; the platform stores it with Argon2id when it stores
  one at all (SSO deployments leave the policy to the directory).
- **Review memory.** Settings › Memory lists the notes the assistant keeps and
  has the on/off switch; the [Memory app](../07-user-interface/apps/memory.md)
  lists the durable rows, with delete and export.
- **Revoke an app grant.** Broad VM grants are listed in the chat bar; see
  [Approving what the assistant does](../07-user-interface/consent-prompts.md).
- **Empty the trash** rather than waiting 30 days, if the file is sensitive.
- **Report a vulnerability** to `security@generalbots.org`; the process and the
  acknowledgement window are in
  [Incident Response and Publication Authority](./incident-response.md).

## What the product cannot decide for you

Information classification, retention periods beyond the windows above,
access-review cadence, acceptable-use rules, security training, vendor
assessment and breach-notification timelines are organisational decisions with
no representation in the configuration. Write them in your own policy and point
them at the controls in the administration page.

## Related

- [Security policy (administration)](./security-policy-admin.md) — the enforced controls, the gaps and the CI gates
- [Approving what the assistant does](../07-user-interface/consent-prompts.md) — the card, its answers and revocation
- [Memory](../07-user-interface/apps/memory.md) — what is remembered and how to remove it
- [Password Security](./password-security.md) — hashing and password rules
- [Incident Response and Publication Authority](./incident-response.md) — how a report is handled
