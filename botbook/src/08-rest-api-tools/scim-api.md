# SCIM API 🟡 PREVIEW

SCIM 2.0 provisioning exists as a mounted router under `/scim/v2`, backed by
the Zitadel service account: users are created, patched and deleted through
Zitadel's `/v2/users` API, and groups are stored as Zitadel **organization
metadata** entries, not as `rbac_groups` rows. The router is mounted and every
handler answers, but no identity provider can reach it today, and its JSON does
not use the RFC 7643 attribute names. Both points are documented below because
they decide whether an integration attempt will succeed.

## Where it runs

| Item | Value | Source |
|---|---|---|
| Cargo feature | `directory` | `botserver/Cargo.toml:68` |
| Mounting | merged into the platform sub-router inside `#[cfg(feature = "directory")]` | `botserver/src/main_module/routes/feature_merge_platform/commerce.rs:385-390` |
| Base path | `/scim/v2` | `botcoredirectory/src/scim/server/configure_scim_routes.rs:4-18` |
| Token store | environment variable `SCIM_TOKENS`, a JSON object `{"<token>": {"org_id": "<uuid>", "branch_id": "<uuid>"}}` | `scim/server/scim_auth.rs:39-67` |
| Backend | Zitadel service account (`state.auth_service`) | `scim/server/configure_scim_routes.rs:113-120` |

`SCIM_TOKENS` is read once when the router is built. Unset or malformed
produces an empty token map and logs `SCIM_TOKENS is not valid JSON`; every
SCIM request then answers 401 (`scim_auth.rs:45-56`). There is no database
table of SCIM tokens, no expiry and no rotation: changing a token requires a
restart.

## Which operations work

The router registers 16 method/path pairs
(`configure_scim_routes.rs:7-16`):

| Method | Path | Handler behaviour |
|---|---|---|
| GET | `/scim/v2/Users` | list, optional `userName eq` filter |
| POST | `/scim/v2/Users` | create in Zitadel |
| GET | `/scim/v2/Users/:user_id` | read one user |
| PUT | `/scim/v2/Users/:user_id` | patch profile in Zitadel |
| DELETE | `/scim/v2/Users/:user_id` | delete in Zitadel |
| POST | `/scim/v2/Users/:user_id/replace` | alias of `PUT` |
| GET | `/scim/v2/Groups` | list `group_*` metadata entries |
| POST | `/scim/v2/Groups` | create a metadata entry |
| GET | `/scim/v2/Groups/:group_id` | read one metadata entry |
| PUT | `/scim/v2/Groups/:group_id` | rewrite the metadata value |
| DELETE | `/scim/v2/Groups/:group_id` | delete the metadata entry |
| POST | `/scim/v2/Groups/:group_id/replace` | alias of `PUT` |
| GET | `/scim/v2/Me` | always 501 |
| GET | `/scim/v2/ServiceProviderConfig` | static capability document |
| GET | `/scim/v2/ResourceTypes` | static resource-type document |
| GET | `/scim/v2/Schemas` | static schema document |

The generated inventory lists 26 rows for the same source file. It derives
rows from `.route("…")` literals and takes every verb found in the 400
characters after each literal (`scripts/gen_api_reference.py:113-116`), so it
reports methods that are not registered. The table above is the registered set.

### Reachability

Three gates run before a SCIM handler, and they cannot all be satisfied by an
identity provider:

| Gate | Requirement | Source |
|---|---|---|
| Platform auth middleware | `/scim/v2/**` is **not** an anonymous route, so the request needs a valid session JWT in `Authorization` | `botsecurity-auth/src/auth_api/public_routes.rs:21` (no SCIM entry), `auth_api/middleware.rs:119-145` |
| RBAC middleware | role `Admin` or `SuperAdmin` on `/scim/v2/**` | `botsecurity-auth/src/rbac_middleware/routes_admin.rs:392-400` |
| SCIM middleware | `Authorization: Bearer <scim-token>` where the token is exactly a `SCIM_TOKENS` key; a normal user JWT is explicitly not a SCIM token | `scim_auth.rs:71-85,323-329` |

A SCIM client sends its own bearer token in `Authorization`. That header fails
the platform auth gate with 401 (`invalid_token`), and a session JWT fails the
SCIM gate with 401 `A valid SCIM bearer token is required`. One request cannot
carry both values in one header.

The only path that clears all three is a **server-to-server** caller that also
presents the deployment's internal token: the auth middleware accepts it in
`X-Internal-Token`, inserts a service principal and marks the path public, so
RBAC is skipped, and the SCIM layer then verifies the `Authorization` header
(`auth_api/config.rs:329-348,369-371`, `middleware.rs:91-106`,
`rbac_middleware/middleware.rs:49-53`). With no internal token configured — the
default — no request reaches a SCIM handler at all.

The verified token carries `org_id` and `branch_id`, but handlers use them only
in log lines (`configure_scim_routes.rs:108-111`, `delete_user.rs:49-52`, and
the other `safe_info!` calls). Reads and writes are performed by the shared
Zitadel service account, so a token scopes neither which tenant a caller may
provision nor which entries it may list.

## Wire format

The Rust structs do not rename most fields, so the JSON is **not** the RFC 7643
casing. `ScimUser` serializes and deserializes `user_name`, `external_id`,
`family_name`, `given_name` and `display_name`; `ScimListResponse` uses
`total_results`, `start_index`, `items_per_page` and `resources`; `ScimMeta`
uses `resource_type` and `last_modified`; `ScimError` uses `scim_type`
(`scim/types.rs:3-101`). The only renamed wire names are `phoneNumbers`,
`photos`, `$ref` and `type`; `emails`, `groups`, `members` and `meta` carry a
rename to their own name, which changes nothing.

Two consequences:

- A request body that uses standard names (`userName`, `name.givenName`,
  `name.familyName`) fails deserialization. The `Json` extractor answers 422
  with a plain-text body, before any handler runs.
- A client that validates responses against the published schemas will not
  find the attributes it expects: the schemas name `userName` and
  `displayName`, while the payloads use `user_name` and `display_name`.

`ScimUser` has no flat `name` object; given and family names are separate
string fields. `meta` is optional on input and always emitted on output of the
handlers that build it.

## Users

### List — `GET /scim/v2/Users`

| Parameter | Default | Used for |
|---|---|---|
| `startIndex` | 1, minimum 1 | offset = `startIndex - 1` |
| `count` | 20 | page size passed to Zitadel; no upper clamp |
| `filter` | — | only a value starting with `userName eq ` triggers a search |

The filter is matched with `starts_with`, then the prefix is stripped and quotes
trimmed; every other operator (`co`, `sw`, `and`, `or`, …) is ignored and the
plain page is returned (`configure_scim_routes.rs:122-143`). Upstream errors are
logged and replaced with an empty list, so a failed search answers 200 with
`total_results: 0` rather than an error.

`total_results` is the number of rows in this answer, not the server's total
(`:145`), and `items_per_page` echoes the requested `count` even when the
filter path returned a different number (`:156-162`). Each resource is built by
`ScimUser::from_zitadel_user` with an empty group list, so `groups` is always
`[]` in this answer (`:147`).

### Get — `GET /scim/v2/Users/:user_id`

`user_id` must parse as a UUID; anything else answers 400
`Invalid SCIM user id: expected a UUID` (`scim_auth.rs:189-191`). An upstream
failure answers 404 with `User not found: …` (`configure_scim_routes.rs:185-192`).

Group membership is read from Zitadel `/v2/users/{id}/memberships?limit=100&offset=0`
and each membership's `organizationId` becomes
`{"value": "<organizationId>", "$ref": "/Groups/<organizationId>"}`
(`configure_scim_routes.rs:194-216`, `client/search_users_by_metadata.rs:83-101`).
Those values are **organization ids**, while `/Groups/:group_id` looks up a
metadata key such as `group_<uuid>` (`delete_user.rs:128-152`), so following the
`$ref` does not resolve to a group. `display` is always `null`.

In the returned user, SCIM `id` comes from Zitadel `userId` and SCIM
`externalId` from Zitadel `id` (`scim/types.rs:161-162`).

### Create — `POST /scim/v2/Users`

The body is converted to a Zitadel `/v2/users` request by
`ScimUser::to_zitadel_json` (`scim/types.rs:182-208`):

| Input | Sent to Zitadel |
|---|---|
| `user_name` | `userName` |
| `given_name`, `family_name`, `display_name` | `profile.givenName`, `profile.familyName`, `profile.displayName` |
| first entry of `emails` | `emails.email` plus `emails.isVerified = false` |
| — (constant) | `phone: {}` is always sent |

Not forwarded: `active`, `external_id`, `phone_numbers`, `photos`,
`schemas`, any email after the first (all of them are echoed back in the
response, which is the request itself). No password is set, so the Zitadel policy
for initial credentials applies. The `isVerified: false` is deliberate: a SCIM
caller must not mint a pre-verified address (`scim/types.rs:197-200`).

The answer is 201 with the request echoed back plus `id` (taken from Zitadel
`userId`, falling back to `id`) and a `meta` block whose `created` and
`last_modified` are the local clock (`configure_scim_routes.rs:252-268`). The
stored user is not read back, so the answer is not proof of what Zitadel holds.
The payload shape above is what the handler builds; this book does not assert
that a given Zitadel version accepts it.

### Update — `PUT /scim/v2/Users/:user_id`

Despite `PUT`, the handler sends an HTTP **PATCH** to Zitadel
`/v2/users/{id}` with the same body as create (any change, including
`userName`), then echoes the request with `id` set
(`configure_scim_routes.rs:290-306`). Nothing is read back. `POST
…/replace` calls the same function (`:308-315`).

### Delete — `DELETE /scim/v2/Users/:user_id`

Sends `DELETE /v2/users/{id}` and answers 204 on success; a failure answers 400
`Failed to delete user: …`, not 404 (`delete_user.rs:3-35`).

## Groups

Groups are Zitadel organization metadata: key `group_<uuid>`, value a JSON
string `{"name": …, "members": [<user id>, …], "created_at": …}` on create and
`{"name": …, "members": […], "updated_at": …}` on update
(`delete_user.rs:199-211,258-267`).

### List — `GET /scim/v2/Groups`

`startIndex` and `count` are forwarded as `limit` and `offset` to
`/metadata/organization`. Entries whose key does not start with `group_` are
skipped. Each member id becomes
`{"value": "<id>", "$ref": "/Users/<id>", "type": "User", "display": null}`
(`delete_user.rs:36-122`). As with users, `total_results` is the size of this
page and the error path yields an empty 200.

### Get — `GET /scim/v2/Groups/:group_id`

`group_id` must be 1–128 characters of ASCII alphanumerics, `_` or `-`
(`scim_auth.rs:194-202`); it is then percent-encoded as one path segment
(`:205-221`). A failed lookup answers 404 `Group not found: …`
(`delete_user.rs:123-178`).

### Create — `POST /scim/v2/Groups`

The key is generated server-side as `group_<uuid>`; the `id` in the body is
ignored, so a caller cannot overwrite the reserved `group_admins` entry
(`delete_user.rs:199-201`). `external_id` is echoed in the answer but not
stored. The answer is 201 with the generated `id` and a `meta` block.

### Update — `PUT /scim/v2/Groups/:group_id`

Rewrites the metadata value with `name`, `members` and `updated_at`
(`delete_user.rs:237-284`). Because the previous value is replaced rather than
merged, `created_at` is lost, and a later `GET` reports `meta.created: null`.
`POST …/replace` is the same handler (`:285-292`).

### Delete — `DELETE /scim/v2/Groups/:group_id`

Deletes the metadata entry and answers 204; a failure answers 400
`Failed to delete group: …` (`delete_user.rs:293-325`).

## Discovery

| Route | What it answers | Source |
|---|---|---|
| `/scim/v2/ServiceProviderConfig` | `patch.supported: true`, `bulk.supported: false`, `filter.supported: true` with `maxResults: 100`, `changePassword`/`sort`/`etag` false, one `oauthbearertoken` scheme | `configure_scim_routes.rs:19-36` |
| `/scim/v2/ResourceTypes` | `{schemas, resources: [User, Group]}`, each with `endpoint` and `schema` | `:37-56` |
| `/scim/v2/Schemas` | `{schemas, resources: [User, Group]}`, one attribute each (`userName`, `displayName`) | `:57-84` |

The discovery documents are static and disagree with the implementation in
three ways: `patch.supported` advertises a method no route accepts; `filter`
advertises a capability limited to one exact prefix; and `maxResults: 100` is
not enforced (`count` is passed through unclamped). `ResourceTypes` and
`Schemas` are not `ListResponse` objects: they carry no `totalResults`
(`total_results` on the wire) and reuse `resources` for both lists.

`/scim/v2/Me` answers 501 with an error body whose `detail` is
`GET /Me not supported - use specific user ID` (`configure_scim_routes.rs:85-94`).
The discovery routes sit behind the same token layer as the rest, so a client
cannot read them before it is authenticated.

## Not implemented

| SCIM feature | Status |
|---|---|
| `PATCH /Users/:id`, `PATCH /Groups/:id` | no route (only `PUT` and the `POST …/replace` alias) |
| Bulk operations | absent, and advertised as unsupported |
| Sorting (`sortBy`, `sortOrder`) | parsed by nobody |
| ETag / `If-Match` | absent |
| `/Me` | 501 |
| Password provisioning | never sent |
| Phone numbers, photos, `externalId` persistence | input fields exist; phone and photo are dropped, and `external_id` is neither sent to Zitadel (users) nor written to metadata (groups) |
| Group → user endpoints (`/Groups/:id/members` as a resource) | absent; membership is the `members` array on `PUT /Groups/:id` |
| Standard attribute names | not used — see “Wire format” |

## Related

- [Groups API](groups-api.md) — the local `rbac_groups`/`rbac_user_groups`
  surface, unrelated to this router
- [Organizations API](organizations-api.md) — the Office 365 migration flow,
  which pulls from Microsoft Graph with its own client
  (`botcoredirectory/src/scim/sync.rs`) instead of accepting SCIM pushes
- [Users API](users-api.md) — `/api/directory/users`
- [Generated SCIM inventory](generated/api-scim.md) — machine list of the same
  literals, with the extra verbs described above
