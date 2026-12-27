# Files API Reference 🟡 BETA

The HTTP contract for Drive storage. The route inventory is generated from the
router — [API / files](./generated/api-files.md), 65 routes — and this page
documents what those routes do: scopes, bodies, response headers, limits and the
cases in which a route refuses.

Every path below is mounted in
`botserver/src/main_module/routes/api_setup.rs:98-328` inside the `drive` feature
block. A path that is not on the generated page is not served; the Drive UI
calls these routes from `botui/ui/suite/drive/modules/`.

## Table of Contents

- [Authentication and identity](#authentication-and-identity)
- [Scopes and buckets](#scopes-and-buckets)
- [Listing and reading](#listing-and-reading)
- [Writing and mutating](#writing-and-mutating)
- [Search, recent and favourites](#search-recent-and-favourites)
- [Opening and exporting](#opening-and-exporting)
- [Archive bucket](#archive-bucket)
- [Sharing with people](#sharing-with-people)
- [Public share links](#public-share-links)
- [Quota](#quota)
- [File versions](#file-versions)
- [Trash](#trash)
- [Local sync](#local-sync)
- [Admin-only routes](#admin-only-routes)
- [Errors](#errors)
- [Limits](#limits)
- [Examples](#examples)
- [Next Steps](#next-steps)

## Authentication and identity

Every route except `GET /api/files/public/{token}` requires a verified session.
That token route is the platform's only anonymous Drive declaration
(`botsecurity-auth/src/auth_api/public_routes.rs:112`, capability kind: the
token in the path is the credential).

Send the session token as `Authorization: Bearer <token>`. The middleware also
accepts the session cookie, a `?token=` query parameter (used by WebSocket and
`<img>`/`<iframe>` callers that cannot set headers) and the configured API-key
header (`auth_api_utils/extracted.rs:22-95`).

Ownership comes from the verified principal, not from the request. A `user_id`
in a body is honoured only when it names the caller or when a platform admin
acts on another user; a non-admin naming a different owner is refused unless an
explicit `write` share covers the path (`delete_bot.rs:369-410`,
`transfer.rs:68-110`, `share_guard.rs`). `X-User-ID` is correlation only and is
never an identity (`extracted.rs:99-112`).

## Scopes and buckets

`scope` selects the storage tree and defaults to `user`
(`botdrive/src/drive_types.rs:124-128`).

| `scope` | Bucket | Key prefix |
|---|---|---|
| `user` (default) | the caller's `user-{id}` bucket | `users/{id}/` |
| `bot` | the bot's workspace bucket | none — the bot tree |

A client-supplied `bucket` is accepted only when it belongs to the caller: their
personal bucket, the instance bucket, or a `{tenant}.gborg` bucket for an
organisation they belong to. Any other name returns `403 Access denied for this
bucket` (`cached_quota.rs:40-87`). The layout behind those buckets is documented
in [.gbdrive File Storage](../02-architecture-packages/gbdrive.md).

`GET /api/files/bucket` returns the authoritative bucket for a bot instead of
letting a client build `{bot}.gbai` by name:
`{ "bucket": "...", "workspace": "...", "bot": "...", "key_prefix": "...",
"is_org": true|false }` (`bucket_scope.rs:59-70,148-184`). Use it before
addressing an org-owned bot (#2928).

## Listing and reading

| Route | Purpose |
|---|---|
| `GET /api/files/list` | one folder level; `path`, `bucket`, `scope`, `user_id`, `page`, `page_size`, `sort`, `order`, `backend`, `root` |
| `POST /api/files/read` | UTF-8 text as `{ "content": "..." }` — designer/editor |
| `POST /api/files/download` | `{ "content": "<base64>", "file_name": "..." }` |
| `POST /api/files/download-binary` | raw bytes, `Content-Disposition: attachment` |
| `POST /api/files/download-inline` | raw bytes for passive media |

A listing item is
`{ name, path, is_dir, size, modified, is_kb, is_public, bucket? }`
(`drive_types.rs:156-168`). Directories are synthesised from key prefixes with
`size: 0`; files carry the stored size. `modified` is always `null` today (the
listers never set it), `is_kb` marks keys containing `.gbkb`, `is_public` is
always `false`, and `bucket` appears only on search hits that fanned out across
buckets. `.versions/` and `.trash/` are filtered out of every listing
(`list_files.rs:82-89`).

`POST /api/files/download-inline` serves `image/png`, `image/jpeg`, `image/gif`,
`image/webp` and `application/pdf` inline with `X-Content-Type-Options:
nosniff` and `Cache-Control: no-store`. Every other type is downgraded to
`application/octet-stream` plus an attachment disposition, so an uploaded HTML or
SVG file can never execute on the suite origin (`transfer.rs:399-429`).

`backend=local` (or a `local:<root>` bucket) switches the read paths to the
desktop's filesystem roots — `home`, `documents`, `music`, `pictures`,
`downloads`, `desktop` — and never reaches OtterIO (`list_files.rs:6-16`,
`drive_types.rs:140-144`).

## Writing and mutating

| Route | Body |
|---|---|
| `POST /api/files/write` | `{ bucket?, path, content, scope?, user_id? }` — JSON text |
| `POST /api/files/upload-binary` | raw body, no JSON envelope |
| `POST /api/files/createFolder` | `{ bucket?, path, name, scope?, user_id? }` |
| `POST /api/files/copy` | `{ source_bucket?, source_path, dest_bucket?, dest_path, scope?, user_id? }` |
| `POST /api/files/move` | same shape as copy |
| `POST /api/files/delete` | `{ bucket?, path, scope?, user_id? }` |

`write` snapshots the previous bytes before overwriting (see
[File versions](#file-versions)). `upload-binary` takes the bytes as the whole
request body, caps the declared `Content-Length` before buffering, strips
executable parts from Office packages, renames the object to
`uploads/{uuid}.{extension}` in the instance bucket, and reports the removal in
the response when it stripped anything (`upload_binary.rs:12-90`).

A folder is a zero-byte object whose key ends in `/`. `createFolder` writes that
marker (`list_files.rs:162-198`). Copy and move handle folders by cloning or
relocating every child, not just the marker (`list_files.rs:213-250`,
`move_file.rs:1-155`).

`POST /api/files/delete` removes exactly one object — the key named by `path`.
It does not expand a folder prefix: to remove a folder with its contents, use
`POST /api/files/trash/move`, which classifies the folder and moves each child
(`list_trash.rs:65-120`, `trash_folder.rs`). Before the removal each handler
revokes public links bound to the key and drops the share rows, so a link can
never outlive the bytes (`public_link_url.rs:387-420`).

## Search, recent and favourites

| Route | Notes |
|---|---|
| `GET /api/files/search` | `query` is required (empty returns `[]`); `all_buckets=true` searches every bucket the caller may address; `content=true` also matches extracted text; `bucket`, `scope`, `user_id`, `backend`, `root` |
| `GET /api/files/recent` | up to 50 rows from the `drive_files` index by `last_modified`; falls back to an object-store listing when the index holds no rows |
| `GET /api/files/favorite` | starred rows from `drive_stars` for the caller |
| `POST /api/files/favorite/toggle` | `{ bucket?, path, starred, scope?, user_id? }` |

Search is tenant-bounded: `all_buckets` expands to
`allowed_buckets_for(...)`, never to every bucket in the instance
(`search_files.rs:42-60`). Favourites are persisted, so the route returns the
caller's real stars rather than a constant (`delete_bot.rs:209-295`).

## Opening and exporting

`POST /api/files/open` takes `{ bucket?, path, scope?, user_id? }` and returns
`{ "app": "...", "url": "..." }`, a suite URL that opens the file in the app
that owns its extension (`delete_bot.rs:90-151`):

| Extension | `app` |
|---|---|
| `.bas` | `designer` |
| `.txt`, `.md`, `.json`, `.xml`, `.html`, `.css`, `.js` | `editor` |
| `.pdf`, `.docx`, `.doc`, `.odt`, `.rtf` | `docs` |
| `.csv`, `.xls`, `.xlsx`, `.ods` | `sheets` |
| `.pptx`, `.ppt` | `slides` |
| `.draw`, `.svg` | `canvas` |
| `.png`, `.jpg`, `.jpeg`, `.gif`, `.webp`, `.bmp`, `.avif` | `photo-editor` |
| anything else | `preview` |

`POST /api/files/export` takes either `paths: [...]` or `folder: "..."` and
returns one zip archive that keeps the structure below the requested folder and
never escapes the caller's scope prefix (`export_archive.rs:1-60`).

`POST /api/files/ai/chat` takes `{ message, file_path?, bucket?, scope?,
user_id? }` and answers `{ "reply": "..." }` about that file
(`ai_chat_handler.rs`).

## Archive bucket

Archived files live outside active `.gbdrive` folders in the branch sibling
`{branch}.gbarchive` bucket, with the same key path mirrored below the active
prefix (`botdrive/src/gbarchive/`). The helpers are
`GET /api/files/archive/location`, `GET /api/files/archive/list`,
`POST /api/files/archive/move`, `POST /api/files/archive/restore` and
`GET /api/files/archive/audit`; the central route merge is owned by
`botserver/src/main_module/routes/api_setup.rs`.

- `move` accepts `{ bucket?, path, scope?, user_id?, bot?, reason?,
  record_link?, retention_until?, dry_run? }`. It creates the archive bucket on
  demand, copies the object, verifies the copy by SHA-256 (and comparable ETag
  and size), writes `.gbarchive/metadata/…json` and `.gbarchive/audit/…json`,
  then removes the active object. A duplicate archive key returns `409`.
- `restore` accepts the same addressing fields plus `overwrite?` and `dry_run?`.
  It refuses an existing active object with `409 conflict` unless `overwrite:
  true` is explicit. The archived checksum must match its metadata before the
  restore writes.
- `list` returns paginated archive items separately from active Drive listings,
  with metadata fields (`archivedBy`, `archivedAt`, `reason`, `recordLink`,
  `originalPath`, `checksumSha256`) and hides internal `.gbarchive/` keys.
- `audit` returns the newest audit events (`actorId`, `actorEmail`, `at`,
  `reason`, source/destination buckets and keys, checksum, size).
- Mutations retarget matching `xrm_attachments` rows and `xrm_deals`
  `custom_fields.archive_bucket`/`archive_path` so XRM links resolve to the
  archived original and back after restore.
- Permissions: platform/admin, the user-scope owner, or an explicit `write`
  share for another owner's path; bucket membership is checked by the existing
  tenant allow-list.

## Sharing with people

`POST /api/files/share` creates a per-user share:

```json
{
  "bucket": "my-bucket",
  "path": "reports/annual.pdf",
  "recipient_id": "<user-id>",
  "permissions": "read",
  "scope": "user"
}
```

`permissions` defaults to `read` and is stored per `(owner, recipient, bucket,
path)`; a repeat share updates it (`delete_bot.rs:369-430`). A share grants the
recipient read access, and a `write` share is what allows a non-owner to write,
move or delete inside that path — the write handlers check it and refuse with
`403 This share does not allow editing` (`share_guard.rs`, #3031/#3033).

| Route | Purpose |
|---|---|
| `GET /api/files/shared` | shares where the caller is the recipient |
| `GET /api/files/share/recipients` | candidate recipients |
| `GET /api/files/share/email/accounts` | connected mail accounts plus whether the deployment mailbox is configured |
| `POST /api/files/share/email` | `{ path, recipients: [...], origin?, message?, expires_at?, account_id?, bucket?, scope? }` — mints a public link and emails it |

The email route reuses an existing link when one exists and builds the clickable
URL from `origin` (or the configured public base), because the API itself only
knows the relative `/api/files/public/<token>` path (`share_email.rs:1-40,240-300`).

## Public share links

| Route | Purpose |
|---|---|
| `POST /api/files/share-link` | mint a link for one file |
| `GET /api/files/share-links` | list the caller's links (`path`, `bucket`, `scope`) |
| `POST /api/files/revoke-link` | revoke by `token` or by `bucket` + `path` |
| `GET /api/files/public/{token}` | anonymous download |

Create takes `{ bucket?, path, scope?, expires_at? }`; `expires_at` is RFC3339
and optional. The token is a random v4 UUID rendered without dashes — 32 hex
characters, never derived from the file name — and only files can be shared
(`400 Public links are only available for files`). The response is
`{ token, url, created_at, expires_at }`; `url` is absolute when the deployment
declares a public base, relative otherwise (`public_link_url.rs:46-150`).

Download resolves the token and nothing else: it cannot list or enumerate
files. An unknown, revoked or expired token all return `404 Link not found`, so
the endpoint never leaks whether a token existed. Responses carry
`Cache-Control: private, no-store` and `X-Content-Type-Options: nosniff`.

Images are the exception to "download only": a share link whose file is
`image/*` is served with an inline disposition so it renders where it is
embedded; every other type keeps `Content-Disposition: attachment`
(`public_link_url.rs:352-383`, #2147). Either way the browser gets the declared
MIME type plus `nosniff`, not a guessed executable context.

Any write to the shared key — upload, move, copy, delete, folder creation —
revokes the links that point at it (and at descendants of a mutated folder) in
the same transaction as the mutation (`public_link_url.rs:387-420`, #2799).

## Quota

`GET /api/files/quota` returns
`{ used_bytes, total_bytes, available_bytes, percentage_used }`.

- `used_bytes` sums the objects it can list, excluding `.trash/`.
- `total_bytes` is a fixed figure: `(number of buckets + 1) × 10 GiB`.
- The value is cached for 60 s and invalidated by a write that changes stored
  bytes.

It is a **reporting** number. No write handler reads it and nothing rejects an
upload because the reported total was exceeded
(`delete_bot.rs:150-205`, `cached_quota.rs:1-40,324-329`). Caps that do apply
are the per-request limits in [Limits](#limits).

## File versions

Every overwrite of an existing object first copies the old revision to
`.versions/{key}/{timestamp}` in the same bucket and keeps the newest 20
(`version_list_body.rs:3-12,60-107`).

| Route | Body | Response |
|---|---|---|
| `POST /api/files/versions/list` | `{ path, bucket?, scope?, user_id? }` | `{ path, versions: [{ version, stamp, size }] }`, newest first |
| `POST /api/files/versions/restore` | `{ path, version, bucket?, scope?, user_id? }` | success envelope |

Restore accepts only a revision that extends that file's own history prefix;
anything else is `400 version does not belong to this file`. The revision being
replaced is snapshotted first, so a restore is itself undoable
(`version_list_body.rs:52-56,183-220`).

## Trash

| Route | Body |
|---|---|
| `GET /api/files/trash` | `scope`, `user_id` |
| `POST /api/files/trash/move` | `{ path, bucket?, scope?, user_id? }` |
| `POST /api/files/trash/restore` | `{ id, scope?, user_id? }` |
| `POST /api/files/trash/empty` | `{ scope?, user_id? }` |

A trash entry is
`{ id, user_id, bucket, path, original_path, is_dir, size, deleted_at,
expires_at }` (`drive_types.rs:301-317`). Objects move under `.trash/` with a
distinct stamp per delete, so repeated deletes of the same path do not collide
(`list_trash.rs:84-100`). `expires_at` defaults to 30 days after the delete
(migration `6.5.20-drive-trash-star-share`); an hourly job purges expired rows,
and `GB_TRASH_PURGE_SECS` changes that job's interval (minimum 30 seconds) for
tests (`list_trash.rs:370-455`).

## Local sync

The local sync manager lives under `/api/drive/sync`, not `/api/files/sync`:

| Route | Purpose |
|---|---|
| `GET /api/drive/sync/status` | snapshot of the sync manager |
| `GET` / `POST /api/drive/sync/jobs` | list / create an rsync job |
| `POST` / `DELETE /api/drive/sync/jobs/{id}` | update / delete a job |
| `POST /api/drive/sync/jobs/{id}/run` | run a job now |
| `GET /api/drive/sync/jobs/{id}/conflicts` | scan local and Drive for conflicts |
| `POST /api/drive/sync/jobs/{id}/resolve` | resolve a conflict |

The Drive app's Local Sync view is the client
(`botui/ui/suite/drive/modules/13_sync.js`). Errors come back as
`{ "success": false, "error": "<localised message>" }`
(`routes/drive_sync/handlers.rs:39-80`).

The job store is one process-wide `jobs.json`, so every route filters by the
verified caller: a job is listed, run, updated, deleted or resolved only by the
`owner_id` recorded when it was created (`routes/drive_sync/owner.rs`). A
legacy job written before ownership existed has no owner and is visible to
nobody; the background scheduler runs owned jobs for their stored owner and
never a legacy one. An id alone is not authority.

## Admin-only routes

Three bot-management routes sit behind `require_admin_middleware`
(`api_setup.rs:104-118`):

| Route | Purpose |
|---|---|
| `GET /api/files/buckets` | list buckets for administration |
| `POST /api/files/bots` | create a bot's Drive tree |
| `POST /api/files/bots/delete` | delete one bot's objects, never its siblings |

`bots/delete` removes only the named bot's tree inside its branch workspace;
deleting the bucket would destroy every sibling bot of the organisation
(`delete_bot.rs:1-88`).

## Errors

Handlers answer with `{ "error": "<message>" }` and one of these statuses:

| Status | Cause |
|---|---|
| `400` | empty path, missing folder, `expires_at` not RFC3339, empty folder export |
| `401` | no verified principal on a protected route |
| `403` | bucket not owned by the caller, share without `write`, foreign `user_id` |
| `404` | object not found; unknown, revoked or expired public token |
| `500` | storage or database failure, reported as `Failed to …: <detail>` |
| `503` | Drive is not configured in this deployment |

An oversized upload does not use this body: it is refused by the shared upload
gate with the policy's own JSON, before buffering.

## Limits

| Limit | Value |
|---|---|
| Drive upload body (`write`, `upload-binary`) | 100 MiB |
| Drive file name | 180 characters |
| `download-inline` | images and PDF inline; every other type is an attachment |
| Public share link | images inline; every other type is an attachment |

Constants live in `botsecurity-core/src/upload_policy.rs:123-127`. There is no
chunked-upload route and no batch route: a large file is one request or several
explicit calls, and a batch is a loop.

## Examples

Write a text file into the caller's user scope, then mint a share link:

```javascript
await fetch('/api/files/write', {
  method: 'POST',
  headers: {
    'Authorization': `Bearer ${token}`,
    'Content-Type': 'application/json'
  },
  body: JSON.stringify({
    path: 'reports/annual.md',
    content: '# Annual report',
    scope: 'user'
  })
});

const link = await fetch('/api/files/share-link', {
  method: 'POST',
  headers: {
    'Authorization': `Bearer ${token}`,
    'Content-Type': 'application/json'
  },
  body: JSON.stringify({ path: 'reports/annual.md', scope: 'user' })
});
const { url } = await link.json();
```

`POST /api/files/upload-binary` is the binary path, but it answers only
`{ "success": true }` (plus `security_notices` when it stripped an Office macro)
and picks its own key `uploads/{uuid}.{ext}` in the instance bucket, so it does
not hand back a path for a follow-up call.

Read text and list a folder:

```python
import requests

headers = {'Authorization': f'Bearer {token}'}

folder = requests.get(
    'http://localhost:8080/api/files/list',
    params={'path': 'reports', 'scope': 'user'},
    headers=headers,
).json()

content = requests.post(
    'http://localhost:8080/api/files/read',
    json={'path': 'reports/annual.md', 'scope': 'user'},
    headers=headers,
).json()['content']
```

## Next Steps

- [API / files](./generated/api-files.md) — the generated route inventory
- [.gbdrive File Storage](../02-architecture-packages/gbdrive.md) — bucket layouts, backends, credentials
- [Document Processing API](./document-processing.md) — convert and merge documents
- [Backup API](./backup-api.md) — backup and restore

## Related

- [Drive](../07-user-interface/apps/drive.md) — the user surface over these routes
- [Permissions reference](../09-security/permissions-reference.md) — who may read and write a file
- [.gbdrive storage](../02-architecture-packages/gbdrive.md) — the storage model behind the API
