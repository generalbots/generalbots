# Notifications API 🟡 PREVIEW

General Bots has one in-app notification resource plus three narrow delivery
mechanisms:

| Mechanism | Transport | Route |
|---|---|---|
| In-app feed (bell) | JSON | `GET /api/notifications`, `POST /api/notifications/read` |
| Web-push subscription store | none yet (see below) | `POST /api/notifications/push/register`, `/unregister` |
| Per-user notification preferences | HTMX/JSON | `GET`/`PUT /api/user/notifications/preferences` |
| Comment `@mention` and unread feed | JSON | `/api/collab/mentions/me`, `/api/collab/comments/unread`, `/api/collab/comments/read` |

The feed is written by the collaboration share path: sharing a document,
slide, note, task or sheet with a person through `POST /api/collab/permissions`
creates one `user_notifications` row for the recipient (and sends the share
email when a sender is configured). A repeat share of the same resource is a
no-op — the unique index is `(user_id, kind, resource_type, resource_id)` — so a
recipient is never notified twice. The desktop shell polls the unread feed and
shows each row once through the bell, badge and notification center.

The earlier version of this page described a notification service object
(`ntf_…` ids, broadcasts, templates, delivery tracking, webhooks) that does not
exist in the repository. Delivery still happens outside the HTTP request: the
share email and `@mention` email run on the blocking pool over SMTP, and SMS is
a BASIC keyword.

## Where it runs

| Surface | Mount | Source |
|---|---|---|
| In-app feed | cross-app collaboration router, merged in the base API router | `routes/collab_routes/mod.rs`, `routes/collab_routes/notifications.rs` |
| Share notification dispatch + email | inside `POST /api/collab/permissions` | `routes/collab_routes/share_notify.rs`, `routes/collab_routes/share_email.rs` |
| Push subscriptions | merged unconditionally into the platform channel router | `main_module/routes/feature_merge_platform/channels.rs:93-98`, `api/push/mod.rs:62-78` |
| Notification preferences | `botsettings` Settings API router | `botsettings/src/settings_api/saas_jwt_secret.rs:214-217` |
| Mentions / unread | cross-app collaboration router, merged in the base API router | `main_module/routes/api_setup.rs:361`, `routes/collab_routes/mod.rs` |
| Weekly digest job | background loop, `digest` feature | `main_module/background.rs:161-162`, `main_module/settings_digest.rs:36-52` |
| Mention email | `mail` feature, inside `POST /api/collab/comments` | `routes/collab_routes/comments/handlers.rs:288-310` |

## The generated reference

`generated/api-misc-2.md:162-167` lists the two push routes;
`generated/api-user.md:47-49` lists the preferences route; and
`generated/api-collab.md:23-43` lists the mention/unread routes. One row in the
generated pages is not live: `generated/api-users.md:21-24` shows
`/users/:user_id/notifications/preferences/update` "registered in
`botcoredirectory/src/router.rs`", but `router::configure()` has no caller
anywhere in the server, so that handler is unreachable. Its body only echoes the
request with default values and persists nothing
(`botcoredirectory/src/users/update_notification_preferences.rs:1-19`).

## Authentication

| Route | Requirement | Failure |
|---|---|---|
| `POST /api/notifications/push/*` | `Extension<AuthenticatedUser>` | rejected by the auth middleware before the handler |
| `GET`/`PUT /api/user/notifications/preferences` | `Authorization: Bearer <token>` resolved against `user_sessions` | 401 HTML `Missing bearer token` |
| `/api/collab/mentions/me`, `/api/collab/comments/unread`, `/api/collab/comments/read` | authenticated user; resource access re-checked from verified claims | 401/403 from the collab gate |

The preferences resolution is its own check: `resolve_user_id` reads the bearer
token, looks the session up and returns the user id
(`botsettings/src/settings_api/saas_jwt_secret.rs:40-95`). A missing header
produces an HTML 401 body, not JSON. Store scoping is by `user_id` alone —
`user_preferences` is keyed `(user_id, preference_key)` and has no org or branch
column (`botserver/migrations/6.5.15.1-consolidated/up.sql:2883-2890`).

## In-app feed

`user_notifications` is created by migration `6.9.44-user-notifications`:
`(id, user_id, org_id, kind, resource_type, resource_id, title, body, deep_app,
deep_params JSONB, actor_id, created_at, read_at, emailed_at, email_error)`.
`title` and `body` are stored already localized for the recipient's stored
locale, so the feed never has to translate at read time.

`GET /api/notifications` returns the caller's newest rows together with the
unread badge count:

```json
{ "unread": 2, "items": [ { "id": "…", "kind": "share", "title": "Shared with you",
  "body": "alice shared an item with you (Editor access)", "resource_type": "docs",
  "resource_id": "…", "deep_app": "docs", "deep_params": { "id": "…" },
  "read": false, "created_at": "…" } ] }
```

`?unread=true` returns only unread rows; `?limit=` is clamped to 1–100 (default
50). `POST /api/notifications/read` accepts `{ "ids": ["…"] }` or
`{ "all": true }` and answers `{ "success": true, "marked": n, "unread": n }`.
Both routes resolve the user from the verified session, so a row belonging to
another account is never listed and never marked.

Sharing through `POST /api/collab/permissions` answers the grant plus a
`notification` object stating what actually happened:
`in_app` is `created`, `duplicate`, `self` or `failed`; `email` is `sent`,
`duplicate`, `self`, `disabled` (`email_shares=false`), `no-address`,
`not-configured` or `failed`. The Share dialog shows a warning for `failed`
instead of a green check. A failed email never rolls back the grant.

## Push subscriptions

The table is created by the router itself on first mount, not by a migration:
`push_subscriptions (id, user_id, org_id, branch_id, endpoint UNIQUE, p256dh,
auth, created_at, updated_at)` (`api/push/mod.rs:24-38`, `:62-67`). `org_id` and
`branch_id` default to the nil UUID and are never written by the handlers.

`POST /api/notifications/push/register` accepts the browser `PushSubscription`
shape — `{endpoint, expiration_time?, keys:{p256dh,auth}}` — rejects anything
that is not an `https://` endpoint with 400 `invalid push endpoint`, and upserts
on `endpoint`. It returns `{"registered":true}`; database failures answer 503 or
500 (`api/push/mod.rs:40-55,80-125`).

`POST /api/notifications/push/unregister` deletes by `endpoint` **and**
`user_id` and returns `{"unregistered":true}` (`api/push/mod.rs:127-149`).

Nothing reads the table. A repository-wide search for `push_subscriptions`
outside `api/push/mod.rs` returns no hits, and the module's own header says the
rows exist "so a future push-delivery service can fan out notifications from
them" (`api/push/mod.rs:1-9`). There is therefore no web-push delivery today.

The Settings toggle cannot even create a subscription: it first fetches
`GET /api/notifications/push/vapid-key` and skips subscribing when the answer is
not `{key}` (`botui/ui/suite/settings/main/07_appearance.js:305-311`). No such
route and no VAPID key configuration exist in the server, so the request 404s,
`fetchVapidKey` resolves `null`, and the UI shows "Push notifications are not yet
available in the desktop edition" (`07_appearance.js:304-330`).

## Notification preferences

`GET /api/user/notifications/preferences` answers **HTML** by default — a
checkbox list for the Settings panel — and JSON only when `?format=json` is set
or `Accept: application/json` is sent
(`botsettings/src/settings_api/html_escape.rs:121-162`).

| JSON field | Default | Written by PUT | Read by a delivery path |
|---|---|---|---|
| `email_mentions` | `true` | yes | yes — `@mention` email gate |
| `email_digest` | `false` | yes | yes — digest recipient query |
| `email_recipient` | `""` | yes | yes — first recipient precedence |
| `email_marketing` | `false` | yes | no |
| `push_enabled` | `false` | yes | no |
| `push_sound` | `true` | yes | no |
| `desktop_notifications` | `true` | yes | no (the shell uses `localStorage`) |
| `badge_count` | `true` | yes | no |

Plus three read-only fields taken from the `digest_status` preference:
`digest_last_sent`, `digest_last_error`, `digest_next_run`
(`html_escape.rs:59-94`, `settings_digest.rs:17,83-105`).

`PUT` accepts either a JSON object or a form body
(`html_escape.rs:24-43`) and always answers 200 HTML text
`Notification preferences saved`. It is a **full replace**: a key absent from
the body is stored as `false`, which is why the Settings form must submit every
checkbox (`html_escape.rs:11-23,198-214`). `email_recipient` is stored trimmed
and is not validated as an address here; the delivery path validates it.

The Settings page loads the JSON form on open, copies the values onto the
checkboxes and renders the digest health line from the three status fields
(`botui/ui/suite/settings/main/07_appearance.js:215-290`).

## `@mention` email

`POST /api/collab/comments` extracts `@tokens` from the body and, when the
`mail` feature is compiled in, spawns a blocking thread that emails each
mentioned user (`comments/handlers.rs:150-310`,
`comments/mentions.rs:76-200`). Delivery requires all of the following; any
missing condition is a logged warning, never an error to the caller:

1. the caller's verified token carries an organization — the recipient lookup is
   tenant-scoped and fails closed without one (`mentions.rs:92-97`,
   `notification_email.rs:106-131`);
2. a platform sender is configured (`NotificationSender::configured`);
3. the recipient's `email_mentions` preference is not `false`
   (`mentions.rs:5-29`, default `true`);
4. the recipient differs from the author (`mentions.rs:150-160`).

Sender precedence is Vault `secret/gbo/email` and then the `MAIL_*`/`SMTP_*`/
`EMAIL_*` environment variables; a user's Gmail/Outlook account is never a
sender (`notification_email.rs:206-289`). Recipient precedence is
`notifications.email_recipient`, then the primary `user_email_accounts` mailbox,
then a linked Google/Microsoft account, then `users.email`
(`notification_email.rs:32-104`). Subject and body are localised per recipient
(`email-mention-subject`, `email-mention-body`) and the body preview is capped
at 400 characters (`mentions.rs:170-198`).

## In-app feed: mentions and unread

There is no notifications table. The in-app surface is derived from comments:

| Route | Answer | Source |
|---|---|---|
| `GET /api/collab/mentions/me?limit=` | `[CommentItem]` — comments whose `mentions` JSON contains the caller's name or id; `limit` clamped to 1–100, default 20 | `collab_routes/versions.rs:370-428`, `dto.rs:180-184` |
| `GET /api/collab/comments/unread?resource_type=&resource_id=&include_children=` | `{"count":n}` — non-deleted comments by others since the caller's `last_read_at`; no scope answers `{"count":0}` | `collab_routes/engagement/comments.rs:262-369` |
| `POST /api/collab/comments/read` | `{"success":true}` — upserts `collab_comment_reads` for the resource | `engagement/comments.rs:228-260` |

Both reads are tenant-gated: a foreign resource yields a zero count instead of a
leak or an error (`engagement/comments.rs:300-340`). No suite module calls these
three routes at present — they are API-only surfaces for a client to poll.

## Email digest

The weekly digest is the only scheduled notification. It runs when the `digest`
feature is on, polls every 900 s after a 60 s warm-up, and selects users whose
`notifications.email_digest` is truthy (`main_module/settings_digest.rs:28-52`,
`:169-190`).

| Rule | Value | Source |
|---|---|---|
| Cadence | one per 7 days | `botsettings/src/settings_digest.rs:20` |
| Send time | next Monday 09:00 in the user's `timezone` preference (default `UTC`) | `settings_digest.rs:72-105` |
| Failed-send retry | at most every 6 h | `settings_digest.rs:25,60-70` |
| State | `digest_status` preference: `last_sent_at`, `last_attempt_at`, `last_error` | `settings_digest.rs:17,46-56`, `main_module/settings_digest.rs:240-260` |

The body counts messages, conversations, Drive files, active tasks, task runs
and mentions since the last send (`DigestSummary`, `settings_digest.rs:34-44`,
`:107-145`). With no platform sender the delivery is recorded as an error rather
than silently skipped (`main_module/settings_digest.rs:220-235`).

## SMS channel

SMS is not an HTTP notification channel; it is the `SEND SMS` BASIC keyword
(`botbasic_comms/src/keywords/sms/register_sms_keywords.rs:3-6`). The provider is
read from bot config `sms-provider` (default `twilio`), with adapters for Twilio,
AWS SNS, Vonage, MessageBird and a custom webhook; each performs a real HTTP
call from the per-bot credentials (`sms/register_send_sms_full_keyword.rs:190-280`,
`sms/send_via_twilio.rs:17-60`). Priority `high`/`urgent` prefixes the message
text; it does not change routing (`register_send_sms_full_keyword.rs:215-236`).

## Not present

| Claimed by the earlier page | Reality |
|---|---|
| `POST /api/notifications/send` | no such route |
| `POST /api/notifications/broadcast` | no such route |
| `GET`/`DELETE /api/notifications/:id`, `PATCH …/read` | no notification resource exists |
| `GET /api/notifications` with `page`, `limit`, `status`, `channel`, dates | no route |
| `GET`/`PATCH /api/users/:user_id/preferences` | only the self-service `/api/user/notifications/preferences`; the directory variant is dead code |
| `POST /api/notifications/templates`, `/send/template` | no route |
| Push/email/SMS option objects per send | options belong to the fixed delivery paths above |
| Delivery events, `notification.delivered`, `notification.clicked` webhooks | nothing emits them |
| Per-operation quotas (100/h send, 10/day broadcast) | none; only the global request limiter |
| Server-side delivery tracking per notification | only the digest's `digest_status` preference |

## Defects worth knowing

| Symptom | Cause | Source |
|---|---|---|
| Push toggle always reports "not yet available" | frontend fetches `/api/notifications/push/vapid-key`; no route and no key configuration | `07_appearance.js:304-311`, `api/push/mod.rs:62-78` |
| A stored push subscription is never used | no consumer of `push_subscriptions` | `api/push/mod.rs:1-9` |
| `push_enabled`, `push_sound`, `desktop_notifications`, `badge_count`, `email_marketing` do nothing on the server | written to `user_preferences`, read only back into the Settings form | `html_escape.rs:100-140` |
| `PUT` silently turns omitted preferences off | full-replace body handling | `html_escape.rs:11-23,198-207` |
| Admin "update notification preferences" answers success and saves nothing | handler echoes defaults; its router is never mounted | `botcoredirectory/src/users/update_notification_preferences.rs:1-19`, `generated/api-users.md:21-24` |
| Mention email silently not delivered | no org claim, no platform sender, or recipient opted out — each only logs a warning | `mentions.rs:92-106` |
| Generated reference lists an unreachable route | generator parses declarations, not whether the router is merged | `generated/api-users.md:21-24` |

## Related

- [Collaboration API](./collab-api.md) — comments, reactions and presence that produce the mention feed
- [Generated user reference](generated/api-user.md) — the preferences row
- [Generated misc reference](generated/api-misc-2.md) — the push rows
- [Generated collaboration reference](generated/api-collab.md) — mentions, unread and read
- [Channels overview](../06-channels/signature-matrix.md) — how delivery channels are configured
- [Tasks API](./tasks-api.md) — the other family with assignment notifications absent
