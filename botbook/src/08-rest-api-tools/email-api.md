# Email API 🟡 BETA

> **The HTTP contract behind the Mail app.** The route list is generated from
> the router — [API / email](./generated/api-email.md) — and the HTML fragment
> family from [API / ui](./generated/api-ui.md). This page documents the
> feature gate, the bodies and the answers.

The code is `botserver/crates/botemail/`, re-exported as `crate::email`
(`botserver/src/email/mod.rs:1`) and mounted by
`botserver/src/main_module/server/server_layers.rs:149-182` under the `mail`
feature (`botserver/Cargo.toml:81`). The router itself is
`botserver/crates/botemail/src/routes.rs:13-82`.

> **The generated page over-reports methods.** `scripts/gen_api_reference.py`
> reads the verbs in the 400 characters after each `.route(` call
> (`scripts/gen_api_reference.py:113-116`), so a sibling route lends its verb to
> the path above it. The tables below are authoritative; `POST
> /api/email/accounts` and `DELETE /api/email/labels`, for example, are not
> mounted.

## Table of Contents

- [Two mailboxes, one prefix](#two-mailboxes-one-prefix)
- [Authentication and tenant scope](#authentication-and-tenant-scope)
- [Response envelope and errors](#response-envelope-and-errors)
- [Accounts](#accounts)
  - [OAuth consent flow](#oauth-consent-flow)
- [Reading mail](#reading-mail)
- [Sending](#sending)
- [Drafts](#drafts)
- [Bulk operations](#bulk-operations)
- [Signatures, templates, rules, auto-responder](#signatures-templates-rules-auto-responder)
- [Follow-up tools](#follow-up-tools)
- [Read tracking](#read-tracking)
- [Chat: `SEND MAIL` and `mail.send`](#chat-send-mail-and-mailsend)
- [Click tracking on campaign mail](#click-tracking-on-campaign-mail)
- [Campaign EML archive](#campaign-eml-archive)
- [Stalwart provisioning](#stalwart-provisioning)
- [Not present](#not-present)
- [Known defects (docs-only pass, not fixed)](#known-defects-docs-only-pass-not-fixed)
- [Schema](#schema)
- [See Also](#see-also)

## Two mailboxes, one prefix

The prefix serves two different sources, and confusing them is the usual cause
of "the inbox is empty".

| Surface | Source | Routes | Used by |
|---|---|---|---|
| **Live IMAP read** | opens IMAP per request and fetches `RFC822` | `POST /api/email/list`, `GET /api/email/folders/:account_id` | direct API callers |
| **Synced store** | `email_messages`, filled by the background poller | `GET /api/ui/email/list`, `/search`, `/thread/:id`, `/unified-list` | every Mail app folder |

The poller (`botserver/crates/botemail/src/poller.rs:12-37`) walks every active
account on a **300-second** interval, fetches INBOX messages newer than the last
UID and inserts them into `email_messages`, deduplicated per account. A message
that arrives between passes is visible through `POST /api/email/list` before it
is visible in the app.

## Authentication and tenant scope

`/api/email/**` is catalogued for GET, POST, PUT and DELETE, and
`/api/ui/email/**` for GET and POST, all with an empty permission string
(`botserver/crates/botsecurity-auth/src/rbac_middleware/routes_user/rest_routes.rs:178-181`,
`routes_user/ui.rs:67-68`): any authenticated caller passes. The RBAC check runs
before the handler (`routes_user/app_routes.rs` is not involved for this prefix).

Handlers resolve the caller with `extract_user_from_session(&headers)`
(`botserver/crates/botemail/src/models.rs`), i.e. the session cookie or bearer
token the auth middleware already validated.

> **Account ids are not ownership-checked on most routes.** `GET
> /api/email/accounts` filters by `user_id`, but `POST /api/email/list`,
> `POST /api/email/send`, `POST /api/email/draft`, the bulk routes and
> `DELETE /api/email/accounts/:id` accept a `account_id`/id and act on it
> without joining `user_email_accounts.user_id`. Only
> `POST /api/email/accounts/:id/oauth` verifies ownership
> (`handlers/accounts.rs:249-266`). Treat the ids as secrets; see the defect
> table at the end.

## Response envelope and errors

Successful JSON answers use `ApiResponse<T>`
(`botserver/crates/botemail/src/types.rs:235-240`):

```json
{ "success": true, "data": null, "message": "Email account deleted" }
```

`data` is the payload, `message` a human-readable note or `null`. There is no
pagination envelope, no `total`, and no error code.

Every handler failure is `EmailError(String)`, rendered as **500 with a
plain-text body** (`models.rs:176-182`) — invalid ids, missing authentication
inside the handler, and IMAP/SMTP failures alike. The only 401/403 a caller
sees come from the RBAC/auth middleware before the handler runs
(`rbac_middleware/middleware.rs:73-103`).

## Accounts

| Method | Path | Body |
|---|---|---|
| GET | `/api/email/accounts` | — |
| POST | `/api/email/accounts/add` | `EmailAccountRequest` |
| POST | `/api/email/accounts/:account_id/oauth` | `{ "access_token": "…" }` |
| DELETE | `/api/email/accounts/:account_id` | — |

`EmailAccountRequest` (`types.rs:86-114`):

| Field | Required | Meaning |
|---|---|---|
| `email` | yes | mailbox address, also the SMTP `From` when `display_name` is empty |
| `username` | yes | IMAP/SMTP login |
| `imap_server`, `smtp_server` | yes | hosts |
| `imap_port`, `smtp_port` | no | default 993 / 587 |
| `password` | password mode | sealed with AES-256-GCM before insert |
| `auth_mode` | no | `password` (default) or `oauth2` |
| `oauth_provider` (alias `provider`) | oauth2 | only `zitadel` is accepted for direct creation |
| `display_name`, `is_primary` | no | `is_primary` clears the flag on the caller's other accounts |

Before a password account is stored the handler opens the mailbox
(`handlers/accounts.rs:49-118`, 15-second deadline); an unreachable host is
rejected instead of being saved. An OAuth2 account skips that check and stores
no password.

`GET /api/email/accounts` answers `ApiResponse<Vec<EmailAccountResponse>>` with
`id`, `email`, `display_name`, `imap_server`, `imap_port`, `smtp_server`,
`smtp_port`, `is_primary`, `is_active`, `created_at`, `auth_mode`,
`last_sync_at` and `last_error` (`types.rs:124-142`). `last_error` is the row
the app renders as a "Sync error" badge
(`handlers/accounts.rs:334-340`).

`DELETE` is a soft delete: `is_active = false` (`handlers/accounts.rs:432`).
The row and its synced messages stay.

### OAuth consent flow

| Method | Path | Purpose |
|---|---|---|
| POST | `/api/email/oauth/start` | `{ "provider": "microsoft"|"google", "email": "…" }` → authorization URL |
| GET | `/api/email/oauth/callback` | provider redirect; authenticated by its signed `state`, not by a bearer token |

`handlers/oauth.rs:152-180` parses `microsoft|m365|outlook|office365|exchange`
and `google|gmail` (`oauth.rs:49-58`). `zitadel` has no consent screen — the
suite session token is attached with `POST /api/email/accounts/:id/oauth`
instead. The flow needs `MAIL_OAUTH_STATE_SECRET`, or `start` refuses.

## Reading mail

`POST /api/email/list` (`handlers/messages/list_messages.rs:10-165`):

| Field | Default | Note |
|---|---|---|
| `account_id` | — | required |
| `folder` | `INBOX` | mapped through `imap_folder_name`; the raw name is tried when the mapping fails |
| `limit` | 50 | newest first |
| `offset` | 0 | skipped from the newest end |

An absent optional mailbox (`sent`, `drafts`, `trash`, `spam`, `archive`, …)
answers `success: true` with an empty array and the note "Folder is not
available on this mailbox" (`list_messages.rs:62-77`). Any other missing folder
is a 500.

Each element is `EmailResponse` (`types.rs:144-158`): `id` (IMAP sequence
number), `from_name`, `from_email`, `to`, `subject`, `preview` (first three
lines, cut at 150 characters), `body` (HTML when present, otherwise plain
text), `date`, `time`, `read`, `folder` and `has_attachments`. `read` is
hardcoded `false`: IMAP flags are not read on this path.

`GET /api/email/folders/:account_id` returns `FolderInfo[]` — `name`, `path`,
`unread_count`, `total_count` — from `LIST "" "*"`; both counters are always
`0` (`handlers/messages/list_folders.rs:48-56`).

## Sending

`POST /api/email/send` (`handlers/messages/send_email.rs:46-421`) takes
`SendEmailRequest` (`types.rs:170-197`):

| Field | Required | Note |
|---|---|---|
| `account_id` | yes | must be active and carry SMTP settings |
| `to` | yes | comma-separated; each entry may carry a display name |
| `cc`, `bcc` | no | comma-separated; addresses already in `to` are dropped |
| `subject` | yes | |
| `body` | yes | plain text or HTML |
| `is_html` | yes | selects the body part and whether the pixel is injected |
| `in_reply_to`, `references` | no | reply threading |
| `attachments` | no | `[{ "filename", "mime", "content_base64" }]`, standard base64 |

Behaviour worth knowing:

- TLS is chosen from the port: `465` uses implicit TLS, every other port uses
  STARTTLS (`send_email.rs:283-287`). Using implicit TLS on 587 is the failure
  this branch avoids.
- Delivery is retried three times with a short backoff (`send_email.rs:26-44`).
- A stable `Message-ID` (`<uuid@domain>`) is set so the Sent copy and the IMAP
  append are the same message and the reply threads.
- The response is `ApiResponse<()>`; there is no message id or status field.
- A half-filled account is refused **by field name** before any connection is
  attempted (`smtp_settings::missing_account_fields`,
  `send_email.rs:96-110`). The missing names are in the 500 body.
- On success the send is recorded three times: the CRM timeline
  (`crm_activity::record_outbound`), a local Sent copy (`sent_store::record_sent`
  plus an IMAP append) and — when the read pixel is on — the tracking row.

## Drafts

| Method | Path | Body |
|---|---|---|
| POST | `/api/email/draft` | `SaveDraftRequest`: `account_id`, `to`, `cc`, `bcc`, `subject`, `body` |
| POST | `/api/email/draft/auto` | `DraftRequest`: the same plus `body_html`, `body_text`, optional `draft_id` |
| POST | `/api/email/labels` | `{ "name", "color" }` |
| POST | `/api/email/bulk/add-label` | `{ "ids": [uuid], "label_name": "…" }` (`handlers/messages/mod.rs:43-47`) |

`POST /api/email/draft` always **inserts** a new row and answers
`{"success": true, "draft_id": "…", "message": "Draft saved successfully"}`
(`handlers/messages/decrypt_password.rs:41-84`). `POST /api/email/draft/auto`
is the upsert: with `draft_id` it updates the caller's row, without it inserts
one, and it answers `{ "id", "updated_at" }`
(`botserver/crates/botemail/src/draft_handler.rs:38-132`).

There is **no send-draft route** and no draft list route. A draft is only
readable through the database.

## Bulk operations

All three take `{ "ids": [uuid, …] }` — `BulkMarkReadRequest` adds
`"is_read": bool` — and rewrite `email_messages`
(`handlers/messages/archive_emails_bulk.rs:3-78`):

| Path | Effect |
|---|---|
| `POST /api/email/bulk/archive` | `folder = 'archive'` |
| `POST /api/email/bulk/mark-read` | `is_read = <body value>` |
| `POST /api/email/bulk/delete` | `folder = 'trash'` |

Nothing is deleted and the id list is not scoped to the caller's accounts.

## Signatures, templates, rules, auto-responder

| Method | Path | Body / answer |
|---|---|---|
| GET, POST | `/api/email/signatures` | `CreateSignatureRequest`: `name`, optional `content_html`/`content_plain`, `source_svg`, `design`, `account_scope`, `image_jpeg_base64`, `image_background`, `image_alt`, `is_default` |
| GET | `/api/email/signatures/default` | default signature |
| GET, PUT, DELETE | `/api/email/signatures/:id` | `UpdateSignatureRequest`: all fields optional |
| POST | `/api/email/signatures/render` | validates the editable vector and the uploaded JPEG; answers the bounded inline part, nothing stored |
| GET | `/api/ui/email/templates` | HTML fragment |
| GET | `/api/ui/email/rules` | HTML fragment |
| POST | `/api/ui/email/auto-responder` | form post; saves the autoresponder |
| GET, POST | `/api/email/templates`, `/api/email/rules` | JSON create (no list route) |

`EmailSignature` is `id`, `name`, `content_html`, `content_text`, `is_default`
(`types.rs:242-249`). A signature also keeps its editable vector (`source_svg`),
the guided design (`design_json`) and the per-account scope (`account_scope`)
apart from the delivered output (`content_html`/`content_plain`); only the
bounded JPEG (`image_jpeg`, `image_cid`, `image_alt`) is sent, as a
`multipart/related` inline part with a matching `Content-ID`
(`signature_delivery.rs`, `signature_design.rs:273-350`). The vector sanitiser
refuses scripting, external resource loading and dimensions above 4096 px
(`signature_vector.rs:294-361`); the JPEG is flattened over an explicit
background and bounded to 1600 px (`signature_design.rs:273-350`). The Mail app
loads templates, signatures and rules as fragments and saves the autoresponder
with a form post (`botui/ui/suite/mail/mail.html`); the JSON `POST` routes exist
for programmatic creation. The signature designer lives in
`botui/ui/suite/mail/modules/08_signatures.js` together with the vector
rasteriser (`08a_signature_vector.js`) and the previews
(`08b_signature_preview.js`).

## Follow-up tools

| Method | Path | Body |
|---|---|---|
| POST | `/api/email/snooze` | `{ "email_ids": [uuid], "preset": "later-today"|"tomorrow"|"this-weekend"|"next-week" }` |
| GET | `/api/email/snoozed` | — |
| POST | `/api/email/flag` | `{ "email_ids": [uuid], "follow_up": "today"|"tomorrow"|"this-week"|"next-week" }` |
| POST | `/api/email/flag/clear` | a bare email UUID (`Json<Uuid>`) |
| POST | `/api/email/nudges` | `{ "user_id": uuid }` |
| POST | `/api/email/nudge/dismiss` | a bare email UUID (`Json<Uuid>`) |

Presets resolve to a future instant (`handlers/snooze.rs:79-108`); an unknown
preset becomes "one hour from now" rather than an error. An unknown follow-up
preset stores no date (`handlers/flags.rs:52-62`).

## Read tracking

When `EMAIL_READ_PIXEL` is not `false` — the default is **on**
(`server_layers.rs:171-177`) — an HTML send injects a 1×1 GIF pointing at
`{GB_PUBLIC_URL}/api/email/tracking/pixel/{tracking_id}`
(`handlers/tracking.rs:33-55`). `bot_id` is stored as the nil UUID on every
row (`send_email.rs:325`).

| Method | Path | Answer |
|---|---|---|
| GET | `/api/email/tracking/pixel/:tracking_id` | the 43-byte GIF; records a load event, `read_count`, `last_activity_at` and, when the load looks human, `is_read`/`eligible_read_count` |
| GET | `/api/email/tracking/status/:tracking_id` | `ApiResponse<TrackingStatusResponse>` |
| GET | `/api/email/tracking/list` | `ApiResponse<TrackingStatusResponse[]>`; `account_id` (narrows to one of the caller's own mailboxes), `limit`, `offset`, `filter` (`read`, `unread`, `unknown`) |
| GET | `/api/email/tracking/stats` | `ApiResponse<TrackingStatsResponse>` |

Both status and list join `sent_email_tracking` to `user_email_accounts` and
filter by `a.user_id` for an active mailbox, so a row is only returned to the
account owner; the optional `account_id` parameter narrows that set and can
never widen it (`handlers/tracking.rs:369-374`, `488-502`).
`TrackingStatusResponse` carries `tracking_id`, `account_id` (the owning mailbox
id, an identifier and not a credential), `to_email`, `subject`, `sent_at`,
`is_read`, `read_at`, `read_count`, `eligible_read_count`, `estimated_opens`,
`unknown_loads`, `confidence`, `uncertain`, `last_activity_at`, `expires_at` and
`revoked_at` (`types.rs:137-166`). The stats are `total_sent`, `total_read`,
`read_rate` (a percentage), `avg_time_to_read_hours` (nullable) and
`estimated_opens`.

The legacy `first_read_ip`, `last_read_ip` and `user_agent` columns remain for
old rows, but the pixel path stores no IP and no user agent.

`/api/email/latest` and `GET /api/email/campaign/:id` are placeholders that
answer `{"success": false, "message": "Please use the new /api/email/list
endpoint with account_id"}` (`tracking.rs:337-343`); the `POST` form of the
campaign path only logs and answers success.

## Chat: `SEND MAIL` and `mail.send`

Two paths send transactional mail outside the Mail app:

| Surface | Entry point |
|---|---|
| BASIC | `SEND MAIL to, subject, body [USING account]` ([SEND MAIL](../04-basic-scripting/keyword-send-mail.md)) |
| Chat catalogue | `mail.send` with `to`, `subject`, `body`, optional `using` (`botserver/src/core/bot/api_catalog/mail_send.rs:32-100`) |

`using` selects a connected Gmail/Outlook account instead of the bot relay
(`send_for_bot` / `send_using_for_bot`,
`botserver/crates/botbasic_comms/src/keywords/send_mail/mod.rs:85-128`).

Configuration is resolved in this order, first complete entry wins
(`.../send_mail/smtp_config.rs:1-191`):

1. Vault `secret/gbo/{bot_id}/email`
2. Vault `secret/gbo/email`
3. environment: `MAIL_HOST`/`SMTP_HOST`/`EMAIL_SERVER`, `MAIL_PORT`, `MAIL_USER`,
   `MAIL_FROM`, `MAIL_TLS` (each with `SMTP_*`/`EMAIL_*` aliases)

`smtp_password` is a credential and comes from Vault only (#3242); `MAIL_PASS`
and its aliases are no longer read, so an environment-only relay is
unauthenticated.

Field names inside Vault are `smtp_host`, `smtp_port`, `smtp_user`,
`smtp_password`, `smtp_from`, optional `smtp_tls`; the seed value `none` counts
as unset. Without `smtp_tls`, 465 is implicit TLS, other ports STARTTLS and a
loopback host is plaintext.

A missing relay is answered as data, not as a failure
(`mail_send.rs:90-98`):

```json
{
  "success": false,
  "not_configured": true,
  "missing": ["smtp_host", "smtp_from"],
  "message": "…names the settings…"
}
```

Every successful send inserts into **`communication_logs`** — `type = 'email'`,
`message_id`, `recipient`, `subject`, `status = 'sent'`, `timestamp`
(`botbasic_comms/src/keywords/send_mail/execute_send_mail.rs:314-350`) — and
into the CRM timeline (`crm_activity::record_outbound`). That table, not
`sent_email_tracking`, is where the chat send history lives.

## Click tracking on campaign mail

Campaign HTML rewrites every `href` to
`{server-url}/api/marketing/track/click/{tracking_id}?u=…&e=…&s=…`
(`botserver/crates/botmarketing/src/email.rs:228`,
`click_sign.rs:277`). `u` is the percent-encoded destination, `e` a Unix
expiry (`CLICK_LINK_TTL_SECS` = 30 days, `click_sign.rs:42`) and `s` a
hex HMAC-SHA256 over tracking id, campaign, recipient, destination and expiry.

Destinations are honoured only when signed and shaped as a relative path or an
absolute `http`/`https` URL; protocol-relative `//host`, backslashes, control
characters and every other scheme answer `400`
(`botmarketing/src/routes.rs:199-292`).

| Condition | Status |
|---|---|
| valid signature, unexpired, safe destination | `302` |
| tampered, unsigned, expired or unsafe destination | `400` |
| unknown tracking id | `404` |
| legacy `…/click/{id}/{destination}` path | `400` (the path destination is never read) |

The click is recorded on the `email_tracking` row (`clicked`, `clicked_at`) and
mirrored to the campaign timeline **only when the link verifies**
(`routes.rs:192-241`): a forged or unsigned request writes nothing. Rotating
`MARKETING_TRACKING_SECRET`, or the persisted SaaS secret it falls back to,
invalidates every previously issued link.

## Campaign EML archive

Email campaign sends store a self-contained RFC 5322/MIME `.eml` snapshot per
recipient attempt (including failed attempts and retries) correlated with the
campaign, run, recipient/contact, template revision, provider message ID,
delivery status and timestamp. The snapshot lives in
`marketing_recipients.response.eml_snapshots`; the latest copy is mirrored into
`marketing_campaigns.email_eml`. External assets are recorded in a manifest
and embedded as `cid:` inline parts within policy/size limits, so the archived
message renders even after the source URLs change. Credentials and
credential-like headers are stripped before storage; legal hold blocks
deletion and retention expiry purges archived snapshots.

| Method | Path | Purpose |
|---|---|---|
| GET | `/api/xrm/campaigns/:id/eml` | download `.eml` (`recipient_id`, `contact_id`, `email`, `message_id`, `run_id` filters) |
| GET | `/api/xrm/campaigns/:id/eml/snapshots` | list correlated metadata and asset manifests |
| GET | `/api/xrm/campaigns/:id/eml/render` | archived HTML preview with embedded assets |

## Stalwart provisioning

`botemail` talks IMAP/SMTP; it does not create mailboxes. The server itself is
provisioned by `botserver/crates/botcorepkg/`:

| Module | Object |
|---|---|
| `stalwart_config.rs` | renders the complete `conf/email/config.toml` from the tenant defaults |
| `mail_provision.rs` | DKIM key, signing config, mail domain, service account, DNS records, and the Vault mirror `secret/gbo/email` |

The generated configuration declares listeners on **25** (SMTP), **465**
(submissions, implicit TLS), **993** (IMAPS) and **8025** (HTTP/JMAP/admin)
(`botcorepkg/src/stalwart_config_inputs.rs:54-64`). Without a certificate the
server falls back to its self-signed one and still starts. There is no
plaintext IMAP listener: 143 is not declared, because nothing in the pinned
0.15 listener format can make a plaintext socket refuse `AUTH` before
`STARTTLS` (#3163).

Mailbox accounts are still rows in `user_email_accounts`, created through
`POST /api/email/accounts/add` or the OAuth flow above.

## Not present

Removed because no route or handler exists:

| Claimed | Reality |
|---|---|
| `GET /api/email/inbox` with `limit`/`offset`/`unread`/`since` and a `{messages, total, unread_count}` envelope | `POST /api/email/list` |
| `GET|DELETE /api/email/:id`, `GET /api/email/:id/attachments/:id` | no by-id message route; the fragment is `GET /api/ui/email/content/:id` and the download is `/api/ui/email/:id/attachment/:index` |
| `PUT /api/email/:id/read`, `PUT /api/email/:id/move` | no such routes |
| `GET /api/email/folders` | `/api/email/folders/:account_id` |
| `POST /api/email/drafts`, `POST /api/email/drafts/:id/send` | `/api/email/draft`, `/api/email/draft/auto`; nothing sends a draft |
| `POST /api/email/accounts` | `/api/email/accounts/add` |
| error table with `invalid_recipient`/`send_failed`/`503` and per-endpoint rate limits (100/hour, 300/hour, 50/hour) | errors are plain-text 500s; no per-endpoint email rate limit exists |
| `body_type: text|html` | `is_html: bool` |
| `attachments: []` on send | `[{filename, mime, content_base64}]` |
| tracking fields `success`/`data.tracking_id` at the top of the list route | envelope is `success`/`data` with `TrackingStatusResponse` elements |
| `email-read-pixel`/`server-url` in `config.csv` | `EMAIL_READ_PIXEL` and `GB_PUBLIC_URL` environment variables |
| Stalwart on "25, 993, 587" | 25, 465, 993, 8025 |

## Known defects (docs-only pass, not fixed)

| Defect | Evidence |
|---|---|
| Account ids are not ownership-checked on list/send/draft/bulk/delete | `handlers/accounts.rs:421-448`, `list_messages.rs:24`, `send_email.rs:69-75`, `decrypt_password.rs:46` |
| Tracking list and stats are not tenant-scoped; stats count every row | `handlers/tracking.rs:229-235`, `307-335` |
| Tracking rows are stamped `bot_id = nil` | `send_email.rs:325` |
| `read` is always `false` on the live IMAP read | `list_messages.rs:150` |
| Folder counters are always `0` | `list_folders.rs:53-54` |
| `GET /api/email/latest` and `GET /api/email/campaign/:id` are stubs | `tracking.rs:337-343` |
| Bulk writes are not scoped to the caller's accounts | `archive_emails_bulk.rs:12,37,63` |
| Mailbox passwords and OAuth tokens are sealed under the platform master key, so rotating `secret/gbo/encryption` (or `MESSAGE_ENCRYPTION_KEY`) makes every stored credential undecryptable | `botemail/src/secret_box.rs:1-15,43-47` |

## Schema

`user_email_accounts`, `email_drafts`, `email_messages` and the rest of the
crate's tables are in the generated
[Schema: mail](../12-ecosystem-reference/schema/mail.md). `sent_email_tracking`
is not modelled in `botschema`: it exists only as a migration
(`botserver/migrations/6.1.5-01-mail/up.sql:273-292`) and raw SQL in
`handlers/tracking.rs`, so it has no generated schema page.

## See Also

- [SEND MAIL](../04-basic-scripting/keyword-send-mail.md) — the BASIC keyword
- [CREATE DRAFT](../04-basic-scripting/keyword-create-draft.md) — draft creation
- [Email Integration](../03-knowledge-ai/email.md) — the Mail app and triage
- [Configuration Parameters](../10-configuration-deployment/parameters.md) — runtime settings
