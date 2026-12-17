# Workspaces API 🟡 PREVIEW

> **REST surface of the `botworkspaces` crate: Notion-style workspaces, page
> trees, a block document model, membership and page-title search.**

The crate is `botserver/crates/botworkspaces`; the tables it reads are
re-exported from `botschema` (`aiworkspaces`, `aiworkspace_members`,
`aiworkspace_pages`, `aiworkspace_page_versions`, `aiworkspace_comments`).
REST routes are built by `lib.rs::configure_workspaces_routes` and mounted by
`botserver/src/main_module/server/server_layers.rs` (`add_workspaces_routes`,
feature `workspaces`). The shell fragments come from
`ui_current.rs::configure_workspaces_ui_routes`, mounted next to them.

## Route inventory

The generated page owns the list: [API / workspaces](./generated/api-workspaces.md).
It reports 22 routes and marks five of them in the API command catalog. The
page-titles routes (`GET|PUT|DELETE /api/pages/:page_id`) belong to this crate
too but the generator files them under
[api-misc-2](./generated/api-misc-2.md), and the fragment routes under
[api-ui](./generated/api-ui.md).

Actual mounted REST surface:

| Method | Path | Handler |
|---|---|---|
| GET | `/api/workspaces` | `list_workspaces` |
| POST | `/api/workspaces` | `create_workspace` |
| GET | `/api/workspaces/:workspace_id` | `get_workspace` |
| PUT | `/api/workspaces/:workspace_id` | `update_workspace` |
| DELETE | `/api/workspaces/:workspace_id` | `delete_workspace` |
| GET | `/api/workspaces/:workspace_id/pages` | `list_pages` |
| POST | `/api/workspaces/:workspace_id/pages` | `create_page` |
| POST | `/api/workspaces/:workspace_id/members` | `add_member` |
| DELETE | `/api/workspaces/:workspace_id/members/:user_id` | `remove_member` |
| GET | `/api/workspaces/:workspace_id/search` | `search_pages` |
| GET | `/api/workspaces/commands` | `get_slash_commands_handler` |
| GET/PUT/DELETE | `/api/pages/:page_id` | `get_page`, `update_page`, `delete_page` |

There is no `GET …/members` route and no block, comment or version route:
`blocks.rs`, `block_ops.rs`, `page_ops.rs` and `collaboration.rs` exist in the
crate but nothing mounts them.

## Identity and scope

No handler in this crate takes an authentication extractor except
`create_workspace` and `delete_page`, which resolve
`Extension<AuthenticatedUser>`. The routes sit behind the platform API
authentication, and inside the crate:

| Fact | Where |
|---|---|
| Tenant scope is the branch of the bot with `is_default_for_branch = TRUE` | `lib.rs:37-48` |
| `created_by`, `last_edited_by` and the page author are `Uuid::nil()` | `handlers_pages.rs:21,113`; `delete_page` resolves the authenticated user |
| Workspace creation records the authenticated user as `created_by` and owner member | `handlers.rs` |
| Member roles: `owner`, `admin`, `editor`, `commenter`, `viewer` | `domain.rs:60-91` |
| Errors are `{"error": "<message>"}` with 404/403/400/500 | `domain.rs:422-438` |

Consequences worth knowing: every workspace listed is every workspace in the
branch (there is no per-member filter), creating one records the caller as
owner, and deleting one is not owner-gated. The membership table is read by
`delete_page` to establish `PagePermissionType::Delete`.

## Workspaces

`Workspace` is the full object (`domain.rs:3-17`): `id`, `branch_id`, `name`,
`description?`, `icon?`, `cover_image?`, `settings`, `created_by`, `created_at`,
`updated_at`, `members[]`, `root_pages[]`. There is no `owner_id`,
`memberCount` or `pageCount`; clients compute those from `members` and
`root_pages`.

| Route | Request | Success |
|---|---|---|
| `GET /api/workspaces` | `?search=&limit=&offset=` | `Workspace[]` |
| `POST /api/workspaces` | `{name, description?}` | created `Workspace` |
| `GET /api/workspaces/:id` | — | `Workspace` |
| `PUT /api/workspaces/:id` | `{name?, description?, icon?}` | updated `Workspace` |
| `DELETE /api/workspaces/:id` | — | `204 No Content` |

List defaults are `limit=50`, `offset=0`, ordered by `updated_at` descending,
filtered to the branch (`handlers.rs:3-65`). `search` is an `ILIKE` against both
name and description. For every row the handler also loads the members and the
ids of root pages (pages with no parent), in `position` order.

Create resolves `org_id` and `bot_id` from the first bot of the branch (nil if
none), inserts the workspace, then inserts one `owner` member for the
authenticated caller.

Update replaces only the fields present, re-serialises the settings and returns
the refreshed workspace. `icon` is `{icon_type: "emoji" | "image" | "lucide",
value}`.

Delete removes comments, page versions, pages, members and finally the
workspace, logging each cascade failure separately; a workspace that did not
exist is `404`. Success is an empty `204`, not a JSON body.

## Pages

`Page` (`domain.rs:123-141`): `id`, `workspace_id`, `parent_id?`, `title`,
`icon?`, `cover_image?`, `blocks[]`, `children[]` (child ids), `properties`,
`permissions`, `is_template`, `template_id?`, `created_at`, `updated_at`,
`created_by`, `last_edited_by`.

| Route | Request | Success |
|---|---|---|
| `GET /api/workspaces/:id/pages` | — | `PageTreeNode[]` |
| `POST /api/workspaces/:id/pages` | `{title, parent_id?}` | created `Page` |
| `GET /api/pages/:page_id` | — | `Page` |
| `PUT /api/pages/:page_id` | `{title?, icon?, blocks?}` | updated `Page` |
| `DELETE /api/pages/:page_id` | — | `204 No Content` |

`PageTreeNode` is `{id, title, icon?, children, has_children}`: the whole tree is
built server-side from the workspace's pages ordered by `position`
(`handlers.rs:293-334`). Create verifies that the workspace exists, computes the
next `position` among siblings, and stores an empty block array and empty
properties. Update replaces `title`, `icon` and/or the whole `blocks` array and
sets `last_edited_by` to the nil user. Delete resolves the page and its
workspace, checks the verified branch claim, membership and
`PagePermissionType::Delete`, refuses cross-workspace or nested-child cases,
and removes the page's comments, history and direct children with the parent in
one Diesel transaction; a missing, unauthorized or stale target rolls back and
returns `404`/`403`/`400`. Success is `204 No Content` with a `pageDeleted`
`HX-Trigger` naming the affected workspace.

There is no page-move route and no route that returns a single block.

## Members

| Route | Request | Success |
|---|---|---|
| `POST /api/workspaces/:id/members` | `{user_id: uuid, role}` | `201 Created`, empty body |
| `DELETE /api/workspaces/:id/members/:user_id` | — | `204 No Content` |

Adding a user who is already a member is `400 {"error":"Member already exists
in workspace"}`. Removing the only remaining `owner` is `400 {"error":"Cannot
remove the last owner"}`; removing a non-member is `404`. `role` must deserialize
to one of the five role names, so the invite form's `member` value is rejected
and the id must be a UUID, not an e-mail address.

## Search and slash commands

`GET /api/workspaces/:id/search?q=` returns `PageSearchResult[]`:
`{page_id, title, icon?, snippet, updated_at}` (`domain.rs:358-365`). Only the
title is matched (`ILIKE %q%`), limited to 20 rows and ordered by `updated_at`
descending; `snippet` is always the empty string and an empty `q` returns `[]`
(`handlers_pages.rs:248-293`). There is no body or block search and no relevance
score.

`GET /api/workspaces/commands` returns eight block-insert commands, each
`{id, name, description, icon, category, keywords}`: `paragraph`, `heading1`,
`heading2`, `bulleted_list`, `numbered_list`, `checklist`, `code`, `image`
(`handlers_pages.rs:295-364`). There are no `/embed` or `/include` commands.

## The Workspaces shell

The suite app is `/suite/workspace/workspace.html` (registry id `workspace`). It
drives the `current` fragment family:

| Fragment | Purpose |
|---|---|
| `GET /api/ui/workspaces/current` | first workspace of the branch |
| `GET|POST /api/ui/workspaces/current/pages` | page tree, create page |
| `GET /api/ui/workspaces/current/pages/new` | new-page modal |
| `GET /api/ui/workspaces/current/members` | member table |
| `GET /api/ui/workspaces/current/invite` | invite modal |
| `GET /api/ui/workspaces/current/settings` | settings modal |
| `GET /api/ui/workspaces/current/search` | sidebar search |
| `GET /api/ui/workspaces/commands` | slash-command list |
| `GET|PUT /api/pages/current` | first page of the workspace |
| `GET /api/ui/pages/current/blocks` | block preview |

Known contract gaps in that shell (verified against the mounted routes):

| The shell calls | Reality |
|---|---|
| `GET /api/ui/workspaces/current/templates` | not registered (`404`) |
| `GET /api/ui/workspaces/current/trash` | not registered (`404`) |
| `POST /api/ui/workspaces/:id/members/add` | only the GET form is registered |
| invite modal posts `email` + `role=member` | no such route; the REST member body wants `user_id` UUID and a valid role |
| `PUT /api/pages/current` | renames **every** page of the workspace (`ui_current.rs:151-172`) |
| selecting a page | `/api/pages/current` and `/blocks` always resolve the first page by position, not the selected one |

## Not present

The replaced page described a different product. None of these exist:

| Claim | Reality |
|---|---|
| `owner_id`, `memberCount`, `pageCount`, `isPrivate` | full `Workspace` with `members[]` and `root_pages[]` |
| Markdown `content`, `slug`, `parentId` (camelCase) | `blocks[]`, no slug, `parent_id` |
| `PUT` returns only `{id, name, updatedAt}` | full `Workspace` / `Page` |
| `DELETE` returns `{deleted, id}` | `204 No Content` |
| `GET …/pages` returns flat page array | recursive `PageTreeNode[]` |
| role `viewer|editor|admin` only | five roles, owner included |
| `/embed`, `/include`, `/code` slash commands with `usage` | eight block commands, no usage string |
| full-text search with score and excerpt | title-only `ILIKE`, empty snippet |
| comments, versions, blocks REST routes | code exists, unregistered |

## See Also

- [API / workspaces (generated)](./generated/api-workspaces.md) — the route table
- [Groups API](groups-api.md) — user group management
- [Users API](users-api.md) — user account management
- [Files API](files-api.md) — file storage and retrieval
