# People API 🟡 BETA

> **The HTTP contract behind the People app.** The route list is generated from
> the router — [API / people](./generated/api-people.md) — and this page
> documents the bodies, answers and record model.

The code is `botserver/crates/botpeople/`, mounted by
`botserver/src/main_module/server/server_layers.rs:287-294` under the `people`
feature (`botserver/Cargo.toml:75`). `configure_people_routes()` is in
`botserver/crates/botpeople/src/list_time_off.rs:178-197`; a second router serves
the HTML fragments (`botserver/crates/botpeople/src/ui/html_escape.rs:9-22`).

> **The generated page over-reports methods.** `scripts/gen_api_reference.py`
> reads every verb in the 400 characters after a `.route(` call
> (`scripts/gen_api_reference.py:113-116`), so adjacent registrations lend their
> methods to the path above (for example `PUT /api/people/export`). The route
> tables below are authoritative.

## Table of Contents

- [Two record sets, one prefix](#two-record-sets-one-prefix)
- [Authentication and tenant scope](#authentication-and-tenant-scope)
- [Error envelope](#error-envelope)
- [Directory](#directory)
- [Directory export](#directory-export)
- [People (HR)](#people-hr)
- [Teams](#teams)
- [Departments](#departments)
- [Skills](#skills)
- [Time off](#time-off)
- [Statistics](#statistics)
- [Not present](#not-present)
- [See also](#see-also)

## Two record sets, one prefix

The People app and the `/api/people` prefix do not share a single table. This is
the first thing to understand before calling any route:

| Surface | Backing table | Routes |
|---|---|---|
| **Directory** shown by the app (contacts grid, letter strip, CSV/ZIP export) | `crm_contacts` | `GET /api/people/directory`, `GET /api/people/export[.csv|.zip]` |
| **HR records** (people, teams, departments, skills, time off) | `people`, `people_teams*`, `people_departments`, `people_skills*`, `people_time_off` | the remaining `/api/people/*` routes |

The directory deliberately reads `crm_contacts`: the suite grid is the CRM
contact table, so exporting the HR `people` table would hand the administrator a
file that contradicts the rows on screen
(`botserver/crates/botpeople/src/directory.rs:1-13`). The app's API base is
`/api/xrm/contacts` for create, update and delete
(`botui/ui/suite/people/modules/people-state/01_state_helpers.js:3`), and only
the grid and the exports go to `/api/people`
(`modules/people-state/02_contacts.js:14-32`,
`modules/people-io.js:45-79`). Contact bodies are therefore the ones in
[XRM API](./crm-api.md), not the HR requests below.

The HR routes have **no UI consumer in the People app**: nothing in
`botui/ui/suite/people/` calls `/api/people/teams`, `/departments`, `/skills`,
`/time-off` or `/stats`, and no suite page references the crate's own
`/api/ui/people/*` fragments (`botserver/crates/botpeople/src/ui/html_escape.rs:9-22`).
They are API-only today.

## Authentication and tenant scope

| Method | Rule | Source |
|---|---|---|
| `GET /api/people/**` | Any authenticated caller | `botserver/crates/botsecurity-auth/src/rbac_middleware/routes_admin.rs:266` |
| `POST`, `PUT`, `DELETE` | `Admin` or `SuperAdmin` | same file, lines 267-272 |

The tenant branch is resolved from the verified bearer token
(`crate::scope::branch_from_jwt`); without a branch claim the handlers fall back
to the process default bot (`botserver/crates/botpeople/src/request_scope.rs:13-19`).
Every by-id query carries `id` **and** `branch_id`, so a record from another
branch answers `404`, including nested managers, reports, team members and
skills (`list_people.rs:54-139`).

## Error envelope

Unlike the Tickets and CRM crates, People answers every error as JSON with a
stable machine code plus a translated message
(`botserver/crates/botpeople/src/errors.rs:1-73`):

```json
{ "code": "error-person-not-found", "message": "Person not found.", "error": "Person not found." }
```

`message` is localized from `X-Locale` / `Accept-Language`; `error` mirrors it
for older clients. Internal failures are logged and answered as
`error-db-unavailable`, never with the driver cause. Successful deletes are
`204 No Content` with no body.

## Directory

`GET /api/people/directory` is the app's grid source of truth
(`botserver/crates/botpeople/src/directory.rs:252-279`).

| Parameter | Meaning |
|---|---|
| `search` | `ILIKE` over first name, last name, email, company and job title |
| `email`, `company`, `title` | Per-field `ILIKE`, `%` and `_` escaped |
| `tags` | Comma separated; a row matches when it carries **every** listed tag |
| `source`, `status` | Exact match |
| `letter` | A–Z or `#`; matches the first letter of the last name (first name, then `#`, as fallback) |
| `limit`, `offset` | Page; `limit` defaults to 50 and is clamped to 1–500 |

The answer is a bare array — the app reads it directly
(`02_contacts.js:20-26` sends `limit=200`) — with the total row count in the
`X-Total-Count` response header. A row is the directory projection of
`crm_contacts`, which never includes `pass_hash`:

```json
{
  "id": "9a8b7c6d-5e4f-4a3b-8c2d-1e0f9a8b7c6d",
  "first_name": "Ana",
  "last_name": "Costa",
  "email": "ana@example.com",
  "phone": null,
  "mobile": null,
  "company": "General Bots",
  "job_title": "Support Lead",
  "source": "manual",
  "status": "active",
  "tags": ["vip"],
  "owner_id": null,
  "address_line1": null,
  "address_line2": null,
  "city": "São Paulo",
  "state": "SP",
  "postal_code": null,
  "country": "BR",
  "notes": null,
  "custom_fields": {},
  "created_at": "2026-11-01T12:00:00Z",
  "updated_at": "2026-11-20T09:30:00Z"
}
```

`status` is a free string on the contact row; the directory has no status
picker, so the `status` parameter that `contactsQuery()` would send is never
populated (`botui/ui/suite/people/people.html:228-272`,
`modules/people-state/01_state_helpers.js:129-145`).

## Directory export

`GET /api/people/export`, `/api/people/export.csv` and `/api/people/export.zip`
accept **the same filters as the grid** and stream every matching row — `limit`
and `offset` do not apply to a download (`export.rs:1-16`).

| Route | Answer |
|---|---|
| `/api/people/export` | CSV, no BOM; `?format=csv` (default) or `?format=zip`; any other value is `400` |
| `/api/people/export.csv` | The same CSV with a UTF-8 BOM, so Excel opens accented names |
| `/api/people/export.zip` | `contacts.zip` holding `contacts.csv` (BOM included) and `people.json` (NDJSON, one directory record per line, `custom_fields` included) |

The archive entries are stored, not compressed, carry a constant timestamp and
appear in a fixed order, so two exports of the same data produce the same pack.
The CSV is RFC 4180 with every field quoted and `\r\n` line endings, in the
fixed column order `id, first_name, last_name, email, phone, mobile, company,
job_title, source, status, tags, owner_id, address_line1, address_line2, city,
state, postal_code, country, notes, created_at, updated_at`; `tags` is joined
with `;` and timestamps are RFC 3339 with `Z` (`export.rs:34-56,281-347`).

All three shapes carry `X-Total-Count`; `Content-Disposition` names the files
`contacts-<YYYY-MM-DD>.csv` and `contacts.zip`. An export above
`PEOPLE_EXPORT_MAX_ROWS` (default 50 000) is refused with `413` and the code
`people-export-too-large`, not truncated. Each export writes one row to
`crm_audit_logs` with action `export_csv` or `export_zip`, the actor e-mail and
`{rows, format}`; an audit failure is logged and never fails the download
(`export.rs:151-157`, `audit.rs`).

## People (HR)

`botserver/crates/botpeople/src/list_people.rs` and `org_chart_entry.rs`.

| Method | Path | Body / query | Answer |
|---|---|---|---|
| GET | `/api/people` | `search`, `department` (free text), `manager_id`, `is_active`, `limit` (50), `offset` | `Person[]`, ordered by last then first name |
| POST | `/api/people` | `CreatePersonRequest` | `Person` |
| GET | `/api/people/:id` | — | `PersonWithDetails` |
| PUT | `/api/people/:id` | `UpdatePersonRequest` | `Person` |
| DELETE | `/api/people/:id` | — | `204` |
| GET | `/api/people/:id/reports` | — | `Person[]`, active direct reports |
| POST | `/api/people/:id/skills` | `{skill_id, proficiency_level?, years_experience?}` | `PersonSkill` |
| GET | `/api/people/stats` | — | `PeopleStats` |

`CreatePersonRequest` is `first_name` (required), `last_name`, `email`, `phone`,
`mobile`, `job_title`, `department`, `manager_id`, `office_location`,
`hire_date`, `birthday`, `avatar_url`, `bio`, `skills[]`, `timezone`, `locale`
(`botserver/crates/botpeople/src/org_chart_entry.rs:83-100`). There is no `name`,
`role`, `department_id` or `status` field — the active flag is the boolean
`is_active` — and `department` is a free-text string, not a foreign key.
`hire_date` and `birthday` are `YYYY-MM-DD`, and an unparsable value is dropped,
not rejected (`org_chart_entry.rs:239-245`).

`UpdatePersonRequest` (`org_chart_entry.rs:102-115`) is `first_name`, `last_name`,
`email`, `phone`, `mobile`, `job_title`, `department`, `manager_id`,
`office_location`, `bio`, `skills[]`, `is_active`. It has no `hire_date`,
`birthday`, `avatar_url`, `timezone` or `locale`: those are creation-only. Note
that `JSON null` cannot clear a field — the handler writes only the fields that
are present (`list_people.rs:140-233`).

`Person` (`botserver/crates/botpeople/src/get_default_bot_fn.rs:42-70`) is the
row: `id`, `org_id`, `bot_id`, `branch_id`, `user_id`, `first_name`, `last_name`,
`email`, `phone`, `mobile`, `job_title`, `department`, `manager_id`,
`office_location`, `hire_date`, `birthday`, `avatar_url`, `bio`, `skills`,
`social_links`, `custom_fields`, `timezone`, `locale`, `is_active`,
`last_seen_at`, `created_at`, `updated_at`.

`GET /api/people/:id` returns `PersonWithDetails`
(`org_chart_entry.rs:186-192`), not a flat person:

| Key | Contents |
|---|---|
| `person` | The `Person` row |
| `manager` | The manager `Person`, or `null` |
| `direct_reports` | Active people whose `manager_id` is this person |
| `teams` | `Team[]` the person belongs to |
| `skills` | `Skill[]` linked through `people_person_skills` |

`proficiency_level` defaults to `1`; `years_experience` is an optional decimal.
`GET /:id/reports` answers the flat `Person[]` instead of the nested object.

`GET /api/people` also accepts a `team_id` parameter that **no filter reads**
(`ListQuery` in `org_chart_entry.rs:167-175`, `list_people.rs:18-50`).

## Teams

| Method | Path | Body | Answer |
|---|---|---|---|
| GET | `/api/people/teams` | — | `Team[]`, active only, ordered by name |
| POST | `/api/people/teams` | `{name, description?, leader_id?, parent_team_id?, color?, icon?}` | `Team` |
| GET | `/api/people/teams/:id` | — | `TeamWithMembers` |
| DELETE | `/api/people/teams/:id` | — | `204`, or `404` |
| POST | `/api/people/teams/:id/members` | `{person_id, role?, is_primary?}` | `TeamMember` |
| DELETE | `/api/people/teams/:team_id/members/:person_id` | — | `204` |

`Team` is `id`, `org_id`, `bot_id`, `name`, `description`, `leader_id`,
`parent_team_id`, `color`, `icon`, `is_active`, `created_at`, `updated_at`,
`branch_id` (`get_default_bot_fn.rs:73-87`). There is no `departmentId`,
`memberCount` or `leadName`, and the leader field is `leader_id`, not `leadId`.

`TeamWithMembers` nests `team`, `members: Person[]` and `leader: Person | null`
(`org_chart_entry.rs:194-198`). This is the only way to list a team's members —
there is no `GET /teams/:id/members`.

Both ends of a membership must belong to the caller's branch; a foreign team or
person is `404` (`get_team.rs:53-107`). Removing a membership checks only the
team, so removing a non-member answers `204` rather than `404`
(`get_team.rs:108-141`). There is no `PUT /teams/:id` and no team-member role
update: a membership is created and deleted, never edited.

## Departments

| Method | Path | Body | Answer |
|---|---|---|---|
| GET | `/api/people/departments` | — | `Department[]`, active only, ordered by name |
| POST | `/api/people/departments` | `{name, description?, code?, parent_id?, head_id?, cost_center?}` | `Department` |

`Department` is `id`, `org_id`, `bot_id`, `name`, `description`, `code`,
`parent_id`, `head_id`, `cost_center`, `is_active`, `created_at`, `updated_at`,
`branch_id` (`org_chart_entry.rs:22-36`). No route reads, updates or deletes a
single department, and no counts are returned.

## Skills

| Method | Path | Body | Answer |
|---|---|---|---|
| GET | `/api/people/skills` | — | `Skill[]`, active only, ordered by name |
| POST | `/api/people/skills` | `{name, category?, description?}` | `Skill` |

`Skill` is `id`, `org_id`, `bot_id`, `name`, `category`, `description`,
`is_active`, `created_at`, `branch_id` (`org_chart_entry.rs:39-49`). There is no
`personCount`, no skill update, no skill delete and no unlink route for a
person's skill.

## Time off

| Method | Path | Body | Answer |
|---|---|---|---|
| GET | `/api/people/time-off` | `limit` (50), `offset` | `TimeOff[]`, ordered by start date, newest first |
| POST | `/api/people/time-off` | `{person_id, time_off_type, start_date, end_date, hours_requested?, reason?}` | `TimeOff` |
| PUT | `/api/people/time-off/:id/approve` | `{approved, notes?}` | `TimeOff` |

`TimeOff` is `id`, `org_id`, `bot_id`, `person_id`, `time_off_type`, `status`,
`start_date`, `end_date`, `hours_requested`, `reason`, `approved_by`,
`approved_at`, `notes`, `created_at`, `updated_at`, `branch_id`
(`org_chart_entry.rs:64-81`). `status` is `pending` on create; approval writes
`approved` or `rejected`. There is no computed `days` field and no `personName`.

The list uses the shared `ListQuery` and therefore **cannot filter by person or
status** — `personId`, `status`, `startDate` and `endDate` are not parameters
(`list_time_off.rs:3-27`). Dates are parsed as `YYYY-MM-DD` and an invalid value
is `400` with `error-people-invalid-start-date` /
`error-people-invalid-end-date`; the person must exist in the caller's branch
(`get_team.rs:332-391`).

Approval sets `approved_at` and writes `notes` verbatim — an omitted `notes`
clears it — but **never writes `approved_by`** (`list_time_off.rs:28-68`). An unknown or
foreign request id is `404`. The People UI fragment renders Approve and Reject
buttons (`botserver/crates/botpeople/src/ui/handle_time_off_list.rs:52-53`); the
Reject button targets `PUT /api/people/time-off/{id}/reject`, which is not
mounted, and Approve sends no JSON body, which the `Json` extractor requires.

## Statistics

`GET /api/people/stats` takes no query and answers `PeopleStats`
(`org_chart_entry.rs:177-184`, `list_time_off.rs:69-136`):

| Field | Meaning |
|---|---|
| `total_people` | People rows in the branch |
| `active_people` | Same, `is_active = true` |
| `total_teams` | Active teams in the branch |
| `total_departments` | Active departments in the branch |
| `pending_time_off` | Time-off rows with status `pending` |
| `new_hires_this_month` | People with `hire_date` on or after the first of the current month |

There is no `byDepartment` breakdown, no `lastUpdated` and no
`pendingTimeOffRequests` key.

## Not present

| Claim | Reality |
|---|---|
| `GET /api/people/` (trailing slash) | The route is `/api/people`; Axum matches trailing slashes literally |
| `{people, pagination}` / `totalPages` | A bare array; paging is `limit`/`offset`, with `X-Total-Count` only on the directory |
| `role`, `departmentId`, `teamIds`, `status`, `avatar` on a person | The fields are `job_title`, `department` (string), teams/skills via nested details, `is_active` and `avatar_url` |
| `POST /api/people/teams {departmentId, leadId, description}` | The body is `{name, description?, leader_id?, parent_team_id?, color?, icon?}` |
| `memberCount`, `leadName`, `departmentName` | Not computed or stored |
| Department/skill `ticketCount`/`personCount` aggregates | No aggregate query exists |
| `GET /api/people/teams/:id/members` | Only `POST` on that path; members come from `GET /teams/:id` |
| Time-off filters `personId`, `status`, `startDate`, `endDate` | Not read; the list ignores all filters except paging |
| Approval body `{approved, comment}` | The field is `notes` |

## See also

- [API / people](./generated/api-people.md) — generated route inventory
- [XRM API](./crm-api.md) — `crm_contacts`, the table the People directory reads
- [Users API](./users-api.md) — user accounts, the identity behind `crm_contacts.owner_id`
- [Calendar API](./generated/api-calendar.md) — events and scheduling
