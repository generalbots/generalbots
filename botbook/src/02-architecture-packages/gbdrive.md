# .gbdrive File Storage 🟡 BETA

Drive is the bot file system. It is an S3-compatible object store
(`botserver/crates/botdrive/`) that the runtime reads bots from; the local
filesystem holds only the work copy that the monitors materialise. Nothing in
the product addresses a bot through a local path.

This page owns the storage architecture, the bucket layouts, the per-user
scopes and the backend configuration. The REST surface is documented in the
[Files API](../08-rest-api-tools/files-api.md); running the default backend is
[OtterIO Storage](../10-configuration-deployment/otterio.md).

## Two bucket layouts

Both layouts are real in production, so a bucket cannot be derived from a bot
name alone — the organization and the branch decide
(`botserver/crates/botbasic_core/src/utils/mod.rs:13-37`).

| Layout | Bucket | Key prefix for one bot | Evidence |
|---|---|---|---|
| Standalone | `{bot}.gbai` | `{bot}.gbdialog/`, `{bot}.gbot/`, `{bot}.gbkb/`, `{bot}.gbdrive/` at the bucket root | `botdrive/src/user_scope.rs:45-47` |
| Org workspace | `{tenant}.gborg` | `{branch}.gbai/{bot}.gbdialog/` and siblings | `drive_monitors/process_org_bucket.rs:9-21` |

In the org layout a bucket holds an organization, a `.gbai/` prefix holds one
workspace (branch), and every bot is a set of sibling directories inside that
workspace. A bucket is never created per bot in this layout.

### Archive bucket

Archiving mirrors an active key into the branch sibling `{branch}.gbarchive`
bucket instead of deleting it: `{org}.gborg/{branch}.gbai/{bot}.gbdrive/...`
mirrors to `{branch}.gbarchive/{branch}.gbai/{bot}.gbdrive/...`, and the
standalone `{bot}.gbai/{bot}.gbdrive/...` mirrors to
`{bot}.gbarchive/{bot}.gbdrive/...`. The resolver is
`BotDriveLocation::archive_bucket`/`archive_key_for`
(`botbasic_core/src/utils/key_for.rs`); mirror rules and the REST handlers live
in `botdrive/src/gbarchive/` and are documented in the
[Files API](../08-rest-api-tools/files-api.md#archive-bucket). Archive metadata
and audit JSON stay under the reserved `.gbarchive/` prefix, hidden from active
Drive listings.

`drive_monitors/` lists the object store at boot and then on a loop
(`botserver/src/main_module/drive_monitors/start_drive_monitors.rs:26-42`). Only
buckets ending in `.gborg` are processed. A bot is recognized from a **top-level**
`{bot}.gb<marker>` directory, where the markers are `.gbdialog`, `.gbot`,
`.gbkb` and `.gbdrive`
(`drive_monitors/process_org_bucket.rs:9`). A nested key such as
`acme.gbai/help.gbkb/docs/x.gbdialog` therefore belongs to bot `help`; slicing at
any `.gb` occurrence would invent a bot.

The discovery loop runs every 30 s by default and accepts `DRIVE_SCAN_INTERVAL`
as an override (`start_drive_monitors.rs:54-64`). Per-bot monitors keep their
own cadence, so a new bucket may take one cycle to appear.

The Drive UI does not guess `{bot}.gbai`. It asks
`GET /api/files/bucket` for the authoritative bucket and key prefix of the bot
it is showing (`botserver/src/main_module/routes/api_setup.rs:126-131`).

## What lives in each bot directory

| Directory | Contents | Notes |
|---|---|---|
| `{bot}.gbdialog/` | BASIC scripts and tools, compiled to `.ast` | For a git-owned bot this prefix is a materialised copy of the bot's ALM repository; the Drive copy is archived, never read (`drive_monitor/utils.rs:14`) |
| `{bot}.gbot/` | Channel prompts (`PROMPT-*.md`) and `config.csv` | Same repository rule as `.gbdialog` for git-owned bots |
| `{bot}.gbkb/` | Knowledge-base source documents | Indexed by the knowledge pipeline; this is the only home of a bot's knowledge files |
| `{bot}.gbdrive/` | User files, media and generated artifacts | Contents are conventions, not a schema: `conversations/{title}/`, `media/`, `videos/`, `inbox/`, `templates/`, `workspaces/`, `migration-import/` |
| `{bot}.gbdrive/.versions/` | File history written by the Drive API | See [File versions](#file-versions) |

Writing a bot tree is the caller's job; the store does not enforce the
directory names. `create_bucket_if_not_exists` runs on the error path of a
listing and before a transfer, not on every request
(`botdrive/src/drive_handlers/list_files.rs:37-56`).

## Private by default

There is no public bucket and no direct-to-S3 URL for a client. Bytes reach a
browser through botserver, gated by a revocable share link.

- A link is minted only for a file the authenticated owner can already read, and
  the storage key is captured at creation time
  (`botdrive/src/drive_handlers/public_link_url.rs:46-113`).
- The token is a random v4 UUID, never derived from the file name
  (`public_link_url.rs:81`). Rows live in `drive_public_links` (migration
  `6.5.61-drive-public-links`).
- The public endpoint resolves a token and nothing else; it cannot list or
  enumerate files (`public_link_url.rs:303-330`).
- A revoked or expired link answers exactly like an unknown one, so existence is
  never leaked (`public_link_url.rs:330-345`).
- The download sets `private, no-store` caching and `nosniff`. Images are served
  `inline`; every other type is an attachment (`public_link_url.rs:352-383`).
- A write, move or delete of the object revokes the links that point at it, and a
  folder mutation also revokes links to its descendants
  (`public_link_url.rs:387-420`, #2799).
- botserver signs its own read request internally; a client never receives a
  presigned URL it could keep after revocation
  (`botdrive/src/s3_operations/read.rs:47-73`).

## Per-user files: two separate scopes

Two features store "the user's files", and they do not share a bucket or a
prefix. Treating them as one `.gbusers` folder is the most common mistake this
page corrects.

| Surface | Bucket | Key prefix | Evidence |
|---|---|---|---|
| Drive app, user scope (`My Files`) | `user-{id}` | `users/{id}/` | `botdrive/src/user_scope.rs:18-40,70-99` |
| Paper documents | the instance bucket (`app_state.bucket_name`) | `users/{owner}/papers/…` | `botpaper/src/storage.rs:3-10`; `routes/feature_routers/resolve_default_bot_id.rs:184` |

The Drive bucket name is sanitized, because S3 accepts only lowercase letters,
digits, dots and hyphens: `admin@localhost` becomes `user-admin-localhost`, and
the name is capped at 63 characters (`user_scope.rs:18-40`). The user id is the
verified principal, not an email-or-phone label chosen by the caller.

In user scope the server always targets the caller's personal bucket, even when
the UI sends the workspace bucket it is currently displaying; any other
client-supplied bucket is checked against the caller's organization membership
(`drive_handlers/cached_quota.rs:42-105`).

### Paper layout

Paper keeps Markdown, not opaque editor state, under the owner prefix
(`botpaper/src/storage.rs:24-82`):

| Path | Meaning |
|---|---|
| `users/{owner}/papers/current/{doc_id}.md` | Working copy, written by autosave |
| `users/{owner}/papers/named/{title}/document.md` | Saved document |
| `users/{owner}/papers/named/{title}/metadata.json` | `id`, `title`, `created_at`, `updated_at`, `word_count` |
| `users/{owner}/exports/{title}.md|.html|.txt` | Export written by the Markdown, HTML and text exporters |

Autosave runs when the page applies an editor delta, not on a fixed timer
(`botui/ui/suite/paper/modules/13_delta.js:68-105`); a failed save sets the
status to "Not saved — retry" instead of showing "Saved".

`PDF` and `Word` export only display the message "export started" and write no
file (`botpaper/src/export.rs:13-43`). Only Markdown, HTML and text produce an
object under `exports/`.

Documents written before #2137 under `users/anonymous@local/papers/` or under a
session-derived email prefix remain in the bucket but are quarantined: no
verified identity resolves to those keys (`botpaper/src/storage.rs:12-16`).

## Limits

| Limit | Value | Where |
|---|---|---|
| Drive upload body | 100 MiB | `botsecurity-core/src/upload_policy.rs:123-127` |
| Drive file name | 180 characters | same |
| Knowledge-base import body | 50 MiB | `upload_policy.rs:139-145` |

`GET /api/files/quota` reports the total as `(bucket count + 1) × 10 GiB` and
sums the bytes it can list (`botdrive/src/drive_handlers/delete_bot.rs:150-205`).
It is a reporting figure: nothing rejects a write when the reported total is
exceeded, and `MAX_DRIVE_STORAGE_BYTES` in `botlib/src/limits/types.rs:21` is
not read by the Drive handlers.

`user-storage-quota`, `user-file-limit` and `user-file-count` are not read by
the server. See [System Limits](../10-configuration-deployment/system-limits.md).

## File versions

Every overwrite of an existing object first copies the previous revision to
`.versions/{key}/{timestamp}` in the same bucket, keeps the newest 20 revisions
and prunes older ones (`botdrive/src/drive_handlers/version_list_body.rs:3-12,60-107`).
History is keyed under the caller's own scope, and a restore accepts only a
revision that extends that file's own prefix, so one user cannot restore
another user's revision over a path (`version_list_body.rs:52-56,183-198`).

Endpoints: `POST /api/files/versions/list` and `POST /api/files/versions/restore`.

## Backends and credentials

The backend catalog is `botdrive/src/storage_backends.rs`. The `backend` key
selects it; an unknown value falls back to OtterIO instead of failing the boot
(`storage_backends.rs:49-59`).

| Backend | `backend` | Default region | Notes |
|---|---|---|---|
| OtterIO (self-hosted, default) | `otterio` | `auto` | No egress charge |
| Backblaze B2 | `b2` | `us-west-004` | Region required for signing |
| Cloudflare R2 | `r2` | `auto` | Region required for signing |
| Wasabi | `wasabi` | `us-east-1` | 1 TB floor and 90-day retention |

Selecting `wasabi` for a runtime bucket logs the reason it is unsuitable: the
floor is charged per tenant whether used or not, and the retention term bills
deleted objects for 90 days (`storage_backends.rs:118-138`).

### Credentials

Drive credentials are read from Vault at `secret/gbo/drive`; the environment is
not a source (#3242, `botcore/src/config/from_vault.rs`). A sealed or
unreachable Vault is reported as a typed error that names the path
(`gbo/drive`) and the field, and the boot logs it before starting without
Drive; a missing field fails the same way instead of leaving an empty store.

| Key | Required | Meaning |
|---|---|---|
| `host`, `port` | for OtterIO | Endpoint components, combined as `http://host:port` |
| `endpoint` | for B2/R2/Wasabi | Full URL; wins over `host`/`port` |
| `accesskey`, `secret`, `bucket` | yes | Credentials and the default bucket |
| `backend` | no | `otterio` (default), `b2`, `r2`, `wasabi` |
| `region` | no | Signing region; the backend supplies a default |
| `fallback_endpoint` | no | Secondary endpoint for read failover |

Environment equivalents: `OTTERIO_ACCESS_KEY`, `OTTERIO_SECRET_KEY`,
`OTTERIO_ENDPOINT`, `OTTERIO_BUCKET`, `OTTERIO_SERVER`, `OTTERIO_REGION`,
`OTTERIO_BACKEND` and `OTTERIO_FALLBACK_ENDPOINT` were the pre-#3242 fallback
and are no longer read: every field above comes from the same Vault path.

### Read failover

A configured `fallback_endpoint` is used for reads only, after the primary
endpoint fails; the retry is logged. A write is never silently redirected,
because two divergent copies of a bot tree are worse than a failed upload
(`botdrive/src/s3_operations/read.rs:120-145`).

### Egress accounting

`EgressMeter` counts bytes read and written per repository, and
`billable_egress` subtracts the backend's free allowance: three times the stored
volume on B2, 1:1 on Wasabi, unmetered on R2 and OtterIO
(`storage_backends.rs:104-116,202-259`). Read it with `S3Repository::egress()`
(`s3_repository.rs:88-91`).

## REST surface

The Drive families under `/api/files/*` are listed, with request bodies, in the
[Files API](../08-rest-api-tools/files-api.md). The generated
[API / files](../08-rest-api-tools/generated/api-files.md) page is the route
inventory.

## Related

- [.gbai Architecture](./gbai.md) — the bot package these directories belong to
- [Files API](../08-rest-api-tools/files-api.md) — endpoints for listing, upload, share links and versions
- [OtterIO Storage](../10-configuration-deployment/otterio.md) — running the default backend
- [Drive Integration](../10-configuration-deployment/drive.md) — index of the Drive pages
- [System Limits](../10-configuration-deployment/system-limits.md) — which limits are compile-time constants
