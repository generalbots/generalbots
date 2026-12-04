# Groups API 🟡 PREVIEW

The group surface of the Admin app manages **directory groups**: rows in the
`rbac_groups` table, membership rows in `rbac_user_groups`, and the role
resolution those tables feed. It is a small JSON/HTML router under
`/api/directory/groups`; there is no REST resource with roles, join requests,
subgroups or analytics behind it.

Two other things are commonly mistaken for this API:

- `/groups/*` — handlers in `botcoredirectory/src/router.rs`. That router is
  **never mounted** (nothing calls `configure()`), so those URLs do not exist.
- `/api/groups/:group/…` — the pooled **budget** family (#1697), documented by
  the generated inventory, not group membership.

## Where it runs

| Item | Value | Source |
|---|---|---|
| Cargo feature | `directory` | `botserver/Cargo.toml:68` |
| Mounting | merged into the authenticated API router | `botserver/src/main_module/routes/feature_merge_office/api_surfaces.rs:13-24`, `botcoredirectory/src/api.rs:59-76` |
| Prefix | `/api/directory` | `botcoredirectory/src/ui_api.rs:30-41`, `ui_fragments/configure_directory_ui_routes.rs:14-18` |
| Storage | PostgreSQL tables `rbac_groups`, `rbac_user_groups` | `botschema/src/core/rbac_roles_tables.rs:19-31` |
| App page | `botui/ui/suite/admin/groups.html`, linked from the admin dashboard as `/admin/groups` | `botui/ui/suite/admin/admin-dashboard.html:266` |

`rbac_groups` carries `id`, `name`, `display_name`, `description`,
`parent_group_id`, `is_active`, `created_by`, `created_at` and `updated_at`.
`parent_group_id` exists in the table but no mounted handler reads or writes it,
so hierarchy is a schema capability, not an API one.

## Authorization

Every request passes three checks: the router belongs to the authenticated API
router, so a session is required first (`api_surfaces.rs:1-4,13-24`), and then the two
decisions below.

| Layer | Rule | Source |
|---|---|---|
| Route gate | `/api/directory/**` requires role `Admin` or `SuperAdmin` for GET, POST, PUT and DELETE | `botsecurity-auth/src/rbac_middleware/routes_admin.rs:402-410` |
| Handler decision | groups may only be created, renamed, deleted, or have members added/removed by an administrator; built-in administrator group names are protected; a member target must share a tenant with the caller (unless the caller has global scope) | `botcoredirectory/src/group_authz.rs:90-120` |

The handler decision is stricter than the route gate because it reads the
database, not the token: admin status comes from `users.is_admin`, an active
membership in an admin-named group, or the principal (`group_authz.rs:126-218`).
A refusal answers one of three pairs (`group_authz.rs:48-76`):

| Denial | Status | Message |
|---|---|---|
| caller is not an administrator | 403 | `Admin role required for group management` |
| target group is, or would be named, an administrator group | 403 | `Built-in administrator groups cannot be created, renamed or modified` |
| member target is outside the caller's organization | 403 | `Target user is outside your organization` |

Deleting a group and adding/removing a member flush the RBAC decision cache
(`invalidate_rbac_cache`) because group name and `is_active` feed role
resolution (`ui_api/group_handlers.rs:67-76,105-106,201-203,244-245`).

## Routes

| Method | Path | Answer |
|---|---|---|
| GET | `/api/directory/groups/list` | HTML table rows |
| GET | `/api/directory/groups/search?q=` | HTML table rows, filtered |
| GET | `/api/directory/groups/list/pagination` | HTML pagination control |
| POST | `/api/directory/groups/create` | HTML table rows (form body) |
| GET | `/api/directory/groups/:id` | HTML detail block |
| PUT | `/api/directory/groups/:group_id/update` | JSON group record |
| DELETE | `/api/directory/groups/:group_id/delete` | JSON `{"ok":true,"deleted":"<uuid>"}` |
| GET | `/api/directory/groups/:group_id/members` | JSON member list |
| POST | `/api/directory/groups/:group_id/members/add` | JSON `{"ok":true,…}` |
| POST | `/api/directory/groups/:group_id/members/remove` | JSON `{"ok":true}` |
| POST | `/api/directory/groups/:group_id/invites/send` | JSON echo; nothing is sent |

The machine-generated inventory lists more methods per path. It derives rows
from `.route("…")` literals and collects every verb found in the 400 characters
that follow each literal (`scripts/gen_api_reference.py:113-116`), so it reports
verbs this router does not register. The table above is the mounted set
(`ui_api.rs:30-41`, `ui_fragments/configure_directory_ui_routes.rs:14-18`).

## Listing — HTML

`GET /api/directory/groups/list` renders one `<tr>` per group from
`rbac_groups`, ordered by `name` with `LIMIT 50`
(`ui_fragments/list_users_rows.rs:165-250`). The row shows the first character of
`display_name` as an icon, `display_name`, `@name`, the description (`—` when
null), an Active/Inactive badge and a View button that calls `openGroupDetail`.

`GET /api/directory/groups/search?q=` runs the same query with
`name ILIKE %q% OR display_name ILIKE %q%` (`:192-199`). The search response and
the list response are identical in shape.

`GET /api/directory/groups/list/pagination` counts `rbac_groups` and renders the
control only when the count exceeds 50 (`:258-285`). The buttons carry no
`hx-get` and no link, and both list handlers always return the first 50 rows, so
a second page cannot be reached.

A database error yields an empty result set with status 200, not an error
(`load_groups_rows`, `:209-218`).

## Create — `POST /api/directory/groups/create`

**Form-encoded**, not JSON: the handler extracts
`Form<HashMap<String,String>>` (`ui_fragments/create_group.rs:8-11`). Fields:

| Field | Required | Effect |
|---|---|---|
| `name` | yes | slug stored in `rbac_groups.name`; empty → 400 `Group name is required` |
| `display_name` | no | defaults to `name` |
| `description` | no | stored as-is |

The handler inserts the row with `is_active = true`, `created_by = NULL`, and
answers the refreshed HTML table so an HTMX target can swap it
(`create_group.rs:44-63`). Failure to insert answers 500 `Failed to create
group`; a denial answers 403 with the handler-level message.

The create dialog also submits `visibility`, `join_policy`,
`allow_member_invite` and `enable_chat` (`botui/ui/suite/admin/groups.html:63-86`);
none of them is read — `rbac_groups` has no column for them.

## Detail — `GET /api/directory/groups/:id`

An HTML block with Group Name, Slug (`@name`), Description and Status
(`ui_fragments/group_detail.rs:3-60`). A missing group answers status 200 with
`Group not found` rather than 404.

## Update — `PUT /api/directory/groups/:group_id/update`

JSON body, every field optional (`ui_api.rs:202-208`):

| Field | Column |
|---|---|
| `name` | `rbac_groups.name` |
| `display_name` | `rbac_groups.display_name` |
| `description` | `rbac_groups.description` |
| `is_active` | `rbac_groups.is_active` |

Each provided field is a separate `UPDATE`; the answer is the current record
(`id`, `name`, `display_name`, `description`, `is_active`) read back from
`rbac_groups` (`ui_api/group_handlers.rs:15-79,275-310`). A missing row answers
404 `Group not found: …`.

## Delete — `DELETE /api/directory/groups/:group_id/delete`

Removes the `rbac_groups` row and answers `{"ok":true,"deleted":"<uuid>"}`
(`ui_api/group_handlers.rs:81-109`). `rbac_user_groups` rows disappear through
the `ON DELETE CASCADE` foreign key (`botserver/migrations/6.0.4-01-core/up.sql:69-70`).
Deleting an id that does not exist still answers 200, because the affected-row
count is not checked.

## Membership — JSON

`GET /api/directory/groups/:group_id/members` joins `rbac_user_groups` to
`users` and answers
`{"group_id": "<uuid>", "members": [{"id": "<uuid>", "username": "…", "email": "…"}]}`
(`ui_api/group_handlers.rs:111-143`). Roles are not part of the answer.

`POST /api/directory/groups/:group_id/members/add` accepts `user_id` (UUID) or
`email`; with neither it answers 400 `user_id or email required`, and an unknown
email answers 404 `No user found with that email`. An existing membership is
ignored (`ON CONFLICT DO NOTHING`), so the call is idempotent and answers
`{"ok":true,"group_id":…,"user_id":…}` (`:145-206`).

`POST /api/directory/groups/:group_id/members/remove` requires `user_id` and
answers `{"ok":true}` whether or not a row was removed (`:208-248`).

## Invitations — `POST /api/directory/groups/:group_id/invites/send`

JSON `{email?, role?}`; an empty or missing `email` answers 400 `email
required`. On success the handler answers
`{"ok":true,"group_id":…,"email":…,"role":…,"message":"Invitation recorded"}`
(`ui_api/group_handlers.rs:250-273`). No mail is sent, no invitation row is
written, and there is no list route: the message describes an intended action,
not a stored one.

## What the Admin page sends

The page and the handlers disagree on content type in two places, so two
buttons cannot work as written.

| Control | Page sends | Handler expects | Result |
|---|---|---|---|
| Create group (`groups.html:63`) | form `name`, `description`, visibility/policy checkboxes | form `name`, `display_name`, `description` | row is created; the extra fields are dropped |
| Add members (`groups.html:94`) | form `group_id` | JSON `{user_id\|email}` | 415 from the JSON extractor |
| Send invites (`groups.html:120`) | form `emails`, `message` | JSON `{email, role}` | 415 from the JSON extractor |
| Delete group (`groups.html:144`) | `hx-delete` into `#groups-grid` | JSON body | the grid is replaced by raw JSON; the confirm dialog's own script (`03_compliance_groups.js:211-218`) reads the JSON correctly |
| Detail tabs (`groups.html:163,169`) | `GET /api/directory/groups/:id/overview`, `/permissions`, `/kbs`, `/settings`, `/analytics` | not registered | 404 into the panel; the Members tab loads the JSON of `/members` as text |

## Present but not reachable

| Capability | Where it lives | Why it is not part of the API |
|---|---|---|
| Roles per member (`POST /groups/:group_id/members/roles`) | `groups/operations/create_group.rs:198-231` | the `/groups/*` router is not mounted |
| Join request/approve/reject | `groups/operations/get_group_analytics.rs:49-142` | same router; each path writes or removes an org membership directly, and no request row is stored |
| Invite list | `groups/operations/get_group_analytics.rs:175-206` | same router; answers `"invites": []` plus the raw metadata |
| Group knowledge bases | `groups/kbs.rs:14-203` | same router |
| Group analytics | `groups/operations/get_group_analytics.rs:3-47` | same router; `active_users` and `kbs_shared` are hard-coded `0` |
| Subgroups | `rbac_groups.parent_group_id` | no handler reads or writes the column |

The router that would mount them, `botcoredirectory/src/router.rs:73-123`,
registers `/groups/create`, `/groups/:group_id/update`, … on a `Router` that no
caller merges into the server. Its handlers also call Zitadel organization APIs
(`http_get("…/metadata/organization")`), so even if mounted they would not read
the `rbac_groups` rows this API serves.

Membership roles are stored elsewhere: `rbac_group_roles` links a group to an
RBAC role (`botschema/src/core/rbac_roles_tables.rs:93-94`), but no mounted
route assigns a role to a group.

## Related

- [Users API](users-api.md) — the `/api/directory/users` family
- [SCIM API](scim-api.md) — the SCIM 2.0 provisioner, a separate surface
- [Permissions reference](../09-security/permissions-reference.md) — roles and
  route permissions
- [Generated REST reference](generated/api-directory.md) — machine inventory of
  every literal route under `/api/directory`
- [Generated groups inventory](generated/api-groups.md) — the `/api/groups/*`
  budget family and the unmounted `/groups/*` literals
