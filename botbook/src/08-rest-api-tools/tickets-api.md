# Tickets API 🟡 BETA

> **The HTTP contract behind the Tickets app.** The route list is generated from
> the router — [API / tickets](./generated/api-tickets.md) — and this page
> documents the bodies, answers and record model.

The code is `botserver/crates/bottickets/`, mounted by
`botserver/src/main_module/server/server_layers.rs:273-286` under the `tickets`
feature (`botserver/Cargo.toml:97`). Four routers share one state object:

| Router | File | Serves |
|---|---|---|
| `configure_tickets_routes()` | `botserver/crates/bottickets/src/list_categories.rs:87-106` | JSON ticket, comment, activity, canned, category, SLA and tag routes |
| `configure_tickets_ui_routes()` | `botserver/crates/bottickets/src/ui/html_escape.rs:114-131` | `/api/ui/tickets/*` HTML fragments |
| `configure_itsm_routes()` | `botserver/crates/bottickets/src/itsm/configure_itsm_routes.rs:3-9` | JSON CMDB (`cis`) and KB (`kb`) routes |
| `configure_itsm_ui_routes()` | `botserver/crates/bottickets/src/itsm/render_kb_list.rs:60-64` | `/api/ui/tickets/{cis,kb}` fragments |

> **The generated page over-reports methods.** `scripts/gen_api_reference.py`
> reads every verb in the 400 characters after a `.route(` call
> (`scripts/gen_api_reference.py:113-116`), so adjacent registrations lend their
> methods to the path above. The route tables below are authoritative.

## Table of Contents

- [Authentication and tenant scope](#authentication-and-tenant-scope)
- [Response conventions](#response-conventions)
- [Record model](#record-model)
- [Tickets](#tickets)
- [Status transitions](#status-transitions)
- [Comments and activities](#comments-and-activities)
- [AI triage suggestion](#ai-triage-suggestion)
- [Canned responses, categories, SLA policies and tags](#canned-responses-categories-sla-policies-and-tags)
- [Statistics and overdue](#statistics-and-overdue)
- [ITSM: configuration items and KB articles](#itsm-configuration-items-and-kb-articles)
- [Dashboard fragments](#dashboard-fragments)
- [Not present](#not-present)
- [See also](#see-also)

## Authentication and tenant scope

Every method on `/api/tickets/**` is admitted for **any authenticated caller**,
with no role requirement (`botserver/crates/botsecurity-auth/src/rbac_middleware/routes_user/rest_routes.rs:158-161`).
The tenant branch comes from the verified bearer token
(`crate::scope::branch_from_jwt`); when the token carries no branch claim the
handlers fall back to the branch of the process's default bot
(`botserver/crates/bottickets/src/request_scope.rs:14-35`). Every by-id query
carries `id` **and** `branch_id`, so a ticket from another branch answers `404`,
never `403` (`scoped_ticket`, same file).

Comments, activities, CMDB rows and KB articles are resolved through their
ticket/branch first, so a foreign UUID cannot be read or written.

## Response conventions

| Situation | Answer |
|---|---|
| Read or create a record | The resource JSON itself, no envelope |
| List | A bare array, newest first |
| Pagination | `limit` (default 50) and `offset` on `/api/tickets`; **no total and no `X-Total-Count`** |
| Successful delete | `204 No Content` (`change_status.rs:124-144`) |
| Validation failure | `400` with a **plain-text** body (`(StatusCode, String)`) |
| Record missing in this branch | `404` with a plain-text body |
| Database failure | `500` with a plain-text body |

## Record model

`SupportTicket` is the serialized `support_tickets` row
(`botserver/crates/bottickets/src/lib.rs:46-75`, schema
`botschema/src/tickets.rs:1-37`):

| Field | Type | Notes |
|---|---|---|
| `id`, `org_id`, `bot_id`, `branch_id` | UUID | `branch_id` is nullable in the schema, always set on create |
| `ticket_number` | string | Generated as `TKT-` plus six digits from the branch row count (`get_bot_context.rs:60-67`) |
| `subject` | string | Required on create |
| `description` | string or null | |
| `status` | string | `open` on create; the app renders `open`, `pending`, `resolved`, `closed` (`ui/html_escape.rs:22-29`) |
| `priority` | string | `low`, `medium`, `high`, `urgent`; default `medium` (`create_ticket`, `ui/html_escape.rs:11-19`) |
| `category` | string or null | Free text, not a foreign key to `ticket_categories` |
| `source` | string | Default `web` |
| `requester_id` | UUID or null | **Never written** by the create handler |
| `requester_email`, `requester_name` | string or null | Taken from the create body |
| `assignee_id` | UUID or null | |
| `team_id` | UUID or null | **Never written** by any handler |
| `due_date`, `first_response_at`, `resolved_at`, `closed_at` | timestamp or null | |
| `satisfaction_rating` | integer or null | No route writes it |
| `tags` | string array | Stored as `Array<Nullable<Text>>` |
| `custom_fields` | object | Holds `contact_id` when the ticket is linked to a CRM contact (#3076) |
| `created_at`, `updated_at` | timestamp | |
| `record_type` | string | `ticket`, `problem` or `change`; default `ticket` |

One real record, as returned by `GET /api/tickets/:id`:

```json
{
  "id": "6f0c1a1e-3d0b-4a30-9f5e-6a7b8c9d0e1f",
  "org_id": "00000000-0000-0000-0000-000000000000",
  "bot_id": "11111111-1111-1111-1111-111111111111",
  "ticket_number": "TKT-000123",
  "subject": "SSO login returns 500",
  "description": "Multiple users cannot sign in since the last deploy.",
  "status": "open",
  "priority": "high",
  "category": "Bug Report",
  "source": "web",
  "requester_id": null,
  "requester_email": "ana@example.com",
  "requester_name": "Ana Costa",
  "assignee_id": null,
  "team_id": null,
  "due_date": "2026-12-05T17:00:00Z",
  "first_response_at": "2026-12-03T09:00:00Z",
  "resolved_at": null,
  "closed_at": null,
  "satisfaction_rating": null,
  "tags": ["auth"],
  "custom_fields": { "contact_id": "9a8b7c6d-5e4f-4a3b-8c2d-1e0f9a8b7c6d" },
  "created_at": "2026-12-03T08:30:00Z",
  "updated_at": "2026-12-03T09:00:00Z",
  "branch_id": "22222222-2222-2222-2222-222222222222",
  "record_type": "ticket"
}
```

## Tickets

`botserver/crates/bottickets/src/get_bot_context.rs` and `change_status.rs`.

| Method | Path | Body / query | Answer |
|---|---|---|---|
| GET | `/api/tickets` | `search`, `status`, `priority`, `category`, `assignee_id`, `limit` (50), `offset` | `SupportTicket[]` |
| POST | `/api/tickets` | `CreateTicketRequest` | `SupportTicket` |
| GET | `/api/tickets/:id` | — | `SupportTicket` |
| PUT | `/api/tickets/:id` | `UpdateTicketRequest` | `SupportTicket` |
| DELETE | `/api/tickets/:id` | — | `204` |
| GET | `/api/tickets/:id/full` | — | `{ ticket, comments }` |
| PUT | `/api/tickets/:id/assign` | `{assignee_id}` or `{assignee}` | `SupportTicket` |
| PUT | `/api/tickets/:id/status` | `{status, resolution?}` | `SupportTicket` |
| PUT | `/api/tickets/:id/resolve` | no body | `SupportTicket` |
| PUT | `/api/tickets/:id/close` | no body | `SupportTicket` |
| PUT | `/api/tickets/:id/reopen` | no body | `SupportTicket` |
| GET | `/api/tickets/stats` | — | `TicketStats` |
| GET | `/api/tickets/overdue` | — | `SupportTicket[]` |

`CreateTicketRequest` is `subject` (required), `description`, `priority`,
`category`, `source`, `requester_email`, `requester_name`, `assignee_id`,
`tags[]`, `record_type`, `due_date`, `contact_id`
(`botserver/crates/bottickets/src/lib.rs:153-168`). There is no `title`,
`status`, `reporter_id` or `comment_count` field, and `status` cannot be chosen
at creation. The route accepts **JSON or `application/x-www-form-urlencoded`**
(`get_bot_context.rs:71-86`) because the app posts an HTMX form.

Two inputs are silently lossy rather than rejected:

- `due_date` is parsed with `DateTime::parse_from_rfc3339`
  (`get_bot_context.rs:103-106`), so a date-only string such as `2026-12-05`
  fails to parse and the ticket is created with no due date.
- `contact_id` is copied into `custom_fields.contact_id`; a create, status
  change and update then mirror the event onto that contact's CRM timeline as
  a `crm_activities` row (`get_bot_context.rs:3-39`).

`UpdateTicketRequest` is `subject`, `description`, `status`, `priority`,
`category`, `assignee_id`, `tags[]`, `due_date` — but the handler writes only
the first seven. `due_date` is accepted and **ignored**, and there is no way to
change `record_type` after creation (`get_bot_context.rs:252-343`). The list
accepts a `requester_id` query parameter that no filter uses
(`lib.rs:219-230`, `get_bot_context.rs:162-213`).

`assign_ticket` accepts either `assignee_id` or a free-text `assignee`, which is
resolved against `users.email`, `users.username` or a case-insensitive prefix
match; no match is `404` and an empty string is `400`
(`get_bot_context.rs:344-414`). A foreign ticket id answers `404` before the
assignee is looked up.

`DELETE` removes the row (no soft delete); the app's delete button sends the same
request (`botui/ui/suite/tickets/tickets.js:111`).

## Status transitions

`change_status.rs:3-123`. There is no transition table: the handler writes
whatever string it is given, in any order, and does not check it against the
vocabulary — an unknown status is stored verbatim.

| Route | Effect |
|---|---|
| `PUT /:id/status` | writes `status`; stamps `resolved_at` for `resolved`, `closed_at` for `closed` |
| `PUT /:id/resolve` | the same handler with `status = "resolved"` |
| `PUT /:id/close` | the same handler with `status = "closed"` |
| `PUT /:id/reopen` | forces `status = "open"` and clears `resolved_at`/`closed_at` |

`ChangeStatusRequest.resolution` exists (`lib.rs:188-191`) but is never read, so
a resolution note sent to `/status` is discarded. `reopen` returns the ticket;
there is no reopen counter. Resolving and closing the same ticket repeatedly
overwrites the timestamps rather than recording a history.

## Comments and activities

| Method | Path | Body | Answer |
|---|---|---|---|
| GET | `/api/tickets/:id/comments` | — | `TicketComment[]`, oldest first |
| POST | `/api/tickets/:id/comments` | `{content, is_internal?, author_name?, author_email?}` | `TicketComment` |
| GET | `/api/tickets/:id/activities` | — | `TicketActivity[]`, oldest first |
| POST | `/api/tickets/:id/activities` | `{activity_type, description, actor_name, metadata?}` | `TicketActivity` |

`TicketComment` is the row, not a view model: `id`, `ticket_id`, `author_id`,
`author_name`, `author_email`, `content`, `is_internal`, `attachments`,
`created_at` (`lib.rs:77-89`). `author_id` is always null — the handler never
reads the caller's identity — and `attachments` is always `[]`. The first
non-internal comment stamps `first_response_at` (`change_status.rs:183-188`).

Activities are **derived from comments**, not a table
(`list_activities.rs:3-69`): each comment becomes a `comment` or `internal_note`
activity, and the handler appends one `ticket_created` row and, when the ticket
is assigned, one `ticket_assigned` row. `POST /activities` inserts a
`ticket_comments` row and echoes the posted type, but the list endpoint derives
its type from `is_internal`, so a posted `ticket_updated` comes back as
`comment`. There is no activity table to edit or delete from.

`TicketActivity` is `id`, `ticket_id`, `actor_id`, `actor_name`,
`activity_type`, `description`, `metadata`, `created_at` (`lib.rs:250-259`).
There is no `history` array on the ticket and no `GET /api/tickets/:id/history`.

## AI triage suggestion

`GET` or `POST /api/tickets/:id/ai-suggest` (`ai_suggest_for_ticket.rs:3-85`).
Both verbs run the same handler and the request body is ignored.

The answer is `AiSuggestion`: `ticket_id`, `suggested_category`,
`suggested_priority`, `suggested_assignee` (always null), `suggested_tags`,
`similar_tickets` (three branch tickets with a non-null category, newest first),
`confidence` and `reasoning`.

This is a **keyword classifier, not a model call**: the subject and description
are lower-cased and matched against five literal groups (authentication,
billing, error/crash, how-to, feature request), each mapping to a fixed category
and priority — `Authentication`/`Billing`/`Bug Report` → `high`,
`How-To`/`Feature Request` → `low`, otherwise `General` with priority `normal`
(note the vocabulary break: every other route uses `medium`). `confidence` is
`0.75` when the haystack is longer than 50 characters and `0.5` otherwise.

## Canned responses, categories, SLA policies and tags

| Method | Path | Body | Answer |
|---|---|---|---|
| GET | `/api/tickets/canned` | — | `TicketCannedResponse[]`, active only, ordered by title |
| POST | `/api/tickets/canned` | `{title, content, category?, shortcut?}` | `TicketCannedResponse` |
| GET | `/api/tickets/categories` | — | `TicketCategory[]`, active only, ordered by `sort_order` |
| POST | `/api/tickets/categories` | `{name, description?, parent_id?, color?, icon?}` | `TicketCategory` |
| GET | `/api/tickets/sla` | — | `TicketSlaPolicy[]`, active only, ordered by priority |
| GET | `/api/tickets/tags` | — | `TicketTag[]`, ordered by name |

All four lists are platform-wide: none filters by `branch_id`, unlike every
other route in the crate (`change_status.rs:311-325`,
`list_categories.rs:3-86`). `POST /canned` and `POST /categories` take the branch
from the default-bot context rather than from the caller's token, so they write
into whichever branch the process considers default.

There is **no update or delete** for canned responses, categories, SLA policies
or tags, and `color` on a category is only writable at creation. `SLA` is a
read-only policy list; nothing evaluates it. Compliance, breach counters and
average response times are not computed — `GET /api/tickets/stats` reports
`avg_resolution_hours` as a hardcoded `0.0` (`change_status.rs:277-285`).

## Statistics and overdue

`GET /api/tickets/stats` takes no query and answers `TicketStats`
(`lib.rs:231-239`, `change_status.rs:223-288`):

| Field | Meaning |
|---|---|
| `total_tickets` | Row count in the branch |
| `open_tickets`, `pending_tickets`, `resolved_tickets`, `closed_tickets` | Counts per exact status |
| `overdue_tickets` | Tickets not `resolved`/`closed` whose `due_date` is in the past |
| `avg_resolution_hours` | Always `0.0` |

`GET /api/tickets/overdue` returns the same rows as `SupportTicket[]`, ordered by
`due_date` ascending (`change_status.rs:289-310`). There is no `overdueByHours`,
`slaBreached` or `byStatus`/`byPriority` object. The HTML card
`/api/ui/tickets/stats/avg-resolution` does compute a real average from resolved
rows (`ui/stats_helpers.rs:6`, `ui/handle_stats_by_status.rs:155`); only the JSON
aggregate hardcodes `0.0`.

## ITSM: configuration items and KB articles

Since migration `6.5.33-tickets-itsm-unification`
(`botserver/migrations/6.5.33-tickets-itsm-unification/up.sql`) a ticket carries
`record_type` (`ticket`, `problem`, `change`) and the crate owns two ITSM tables.
Both JSON families live in `itsm/configure_itsm_routes.rs:3-9` and
`itsm/list_kb_articles.rs`.

| Method | Path | Body | Answer |
|---|---|---|---|
| GET | `/api/tickets/cis` | — | `CiRow[]`, at most 100, ordered by name |
| POST | `/api/tickets/cis` | `{name, ci_type?, description?, status?}` | `CiRow` |
| GET | `/api/tickets/cis/:id` | — | `CiRow`, or `404` |
| PUT | `/api/tickets/cis/:id` | `{name, ci_type?, description?, status?}` | `CiRow`, or `404` |
| DELETE | `/api/tickets/cis/:id` | — | `204`, or `404` |
| GET | `/api/tickets/kb` | — | `KbArticleRow[]`, at most 100, ordered by title |
| POST | `/api/tickets/kb` | `{title, body, category?, tags?, is_published?}` | `KbArticleRow` |
| GET | `/api/tickets/kb/:id` | — | `KbArticleRow`, or `404` |
| PUT | `/api/tickets/kb/:id` | the create body | `KbArticleRow`, or `404` |
| DELETE | `/api/tickets/kb/:id` | — | `204`, or `404` |

`CiRow` is `id`, `name`, `ci_type`, `description`, `status`. A create defaults
`status` to `operational`, ignores the `metadata` and `owner_id` columns, and
inserts `org_id` as the nil UUID (`configure_itsm_routes.rs:115-125`) — a defect,
not a contract. `PUT` and `DELETE` are 404 on a missing row; a create only
validates that `name` is non-blank.

`KbArticleRow` is `id`, `title`, `body`, `category`, `tags`, `is_published`;
`is_published` defaults to `true`. The list does **not** filter unpublished rows
(the UI fragment does), and `author_id` is never written. A create with a blank
`title` is `400`.

`ITSM` tabs in the app read the two HTML fragments instead of the JSON:
`GET /api/ui/tickets/cis` and `GET /api/ui/tickets/kb`
(`itsm/render_kb_list.rs:60-64`). They render a `tickets-table` and a
`kb-articles-list` respectively, with an `empty-state` block when there are no
rows.

## Dashboard fragments

These paths answer **HTML**, not JSON, and exist for the Tickets app's HTMX
regions (`botserver/crates/bottickets/src/ui/html_escape.rs:114-131`):

| Path | Query | Renders |
|---|---|---|
| `/api/ui/tickets` | `status`, `priority`, `category`, `record_type` (each optional, `all` means no filter) | the ticket table, at most 50 rows |
| `/api/ui/tickets/:id` | — | ticket detail |
| `/api/ui/tickets/:id/comments` | — | comment list |
| `/api/ui/tickets/cards` | `status` | ticket cards, at most 20 |
| `/api/ui/tickets/search` | `q` | matching cards, at most 20 |
| `/api/ui/tickets/count`, `/open-count`, `/overdue-count` | — | single counters |
| `/api/ui/tickets/stats/by-status`, `/by-priority`, `/avg-resolution`, `/open`, `/urgent`, `/resolved-today`, `/ai-resolved` | — | stat cards |
| `/api/ui/tickets/ai-suggest` | `POST` form with `subject`, `description` | triage suggestion card |

`/api/ui/tickets/ai-suggest` is the only UI route that takes a POST: it reads the
two form fields `subject` and `description` (`ui/mod.rs:22-25`,
`ui/handle_ai_suggest.rs`) so the new-ticket modal can suggest a category before
the ticket exists.

## Not present

| Claim | Reality |
|---|---|
| `GET /api/tickets/` (trailing slash) | The route is `/api/tickets`; Axum matches trailing slashes literally |
| Paginated envelope `{tickets, pagination}` | A bare array; `limit`/`offset` only |
| `commentCount`, `categoryId`, `reporterId`, `assignee.name`, `history[]` | None of these fields exist on the row or in any handler |
| `PUT /:id/assign {assigneeId}` | The field is snake_case: `assignee_id` |
| `DELETE` answering `{deleted: true}` | `204 No Content` |
| Soft delete / reopen counter / resolution text | `DELETE` removes the row; `reopen` stores no counter; `resolution` is unread |
| `GET /api/tickets/tags` returning counts | Rows carry `name` and `color`; no usage count is computed |
| Category `color` update, canned-response update/delete | No such routes |
| SLA rules with `responseTimeHours`, compliance percentage | The policy row is `first_response_hours` / `resolution_hours`; nothing evaluates them |

## See also

- [API / tickets](./generated/api-tickets.md) — generated route inventory
- [Tasks API](./tasks-api.md) — task management linked to tickets through the CRM
- [Notifications API](./notifications-api.md) — delivery of ticket notifications
- [CRM API](./crm-api.md) — contact timeline that receives ticket events
