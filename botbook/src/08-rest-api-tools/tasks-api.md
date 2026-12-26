# Tasks API 🟡 PREVIEW

Three unrelated task models share the `/api/tasks` prefix: the canonical
`tasks` table served by the `bottasks` crate, project tasks owned by the
`botproject` crate, and a contact-task integration owned by `botcontacts`. The
Tasks app's own list is an HTML fragment under `/api/ui/tasks`, and the app's
"Create & Run" button talks to the AutoTask API, not to `/api/tasks`.

The earlier version of this page described a single REST design — `tsk_` string
ids, comments, attachments, templates, workflows, automation rules, analytics
and per-operation quotas. None of those routes exist in either router
(`botserver/crates/bottasks/src/lib.rs:35-56`,
`botserver/crates/bottasks/src/task_api/handlers.rs:1-416`); they are listed
under [Not present](#not-present).

## Table of Contents

- [Where it runs](#where-it-runs)
- [The generated reference is incomplete here](#the-generated-reference-is-incomplete-here)
- [Authentication and tenant scope](#authentication-and-tenant-scope)
- [Route inventory (canonical `tasks` table)](#route-inventory-canonical-tasks-table)
- [Redistribution preview and execution](#redistribution-preview-and-execution)
- [The `tasks` table](#the-tasks-table)
- [Create a task](#create-a-task)
- [List and read](#list-and-read)
- [Update, complete, reopen, delete](#update-complete-reopen-delete)
- [Execute, cancel and the manifest](#execute-cancel-and-the-manifest)
- [Manifest, cards, terminal and log](#manifest-cards-terminal-and-log)
- [The Tasks app fragments](#the-tasks-app-fragments)
- [Contact-task integration](#contact-task-integration)
- [Project-task routes that share the prefix](#project-task-routes-that-share-the-prefix)
- [What the Tasks app actually calls](#what-the-tasks-app-actually-calls)
- [BASIC keywords](#basic-keywords)
- [Error shape](#error-shape)
- [Not present](#not-present)

## Where it runs

| Item | Value | Source |
|---|---|---|
| Cargo feature | `tasks` (pulls in `automation`, `drive`, `cache`, `cron`, `bottasks`) | `botserver/Cargo.toml:92` |
| Router mount | merged into the office sub-router with a hand-built `TasksState` | `botserver/src/main_module/routes/feature_merge_office/sub_routes.rs:104-127` |
| Canonical prefix | `/api/tasks` | `bottasks/src/lib.rs:21-31` |
| App fragments | `/api/ui/tasks`, `/api/ui/tasks/stats` | `bottasks/src/lib.rs:54-55`, `task_api/ui_fragments.rs:143-381` |

`TasksState` is assembled from the app pool, but three of its callbacks are
stubs: `run_command` returns an empty `Ok`, `call_llm` returns an empty `Ok`,
and `get_config` always returns an empty string
(`sub_routes.rs:109-124`). Those stubs decide what "execute" means below.

## The generated reference is incomplete here

`generated/api-tasks.md` lists 46 routes, yet none of `/api/tasks/:id/execute`,
`/cancel`, `/complete`, `/reopen`, `/manifest`, `/cards`, `/terminal`, `/log`
appears in it. The `bottasks` router is assembled from `const` path strings
(`bottasks/src/lib.rs:37-52`), and the generator only reads literal
`.route("…")` calls, so a constant-built router is invisible to it. The same
file over-lists methods: it shows `GET`, `POST`, `DELETE` for paths that mount
only one verb, because the generator does not read the method chain.

The route inventory below is therefore the authority for `bottasks`; the
generated page remains correct for the `botproject` and `botcontacts` rows it
does list (`generated/api-tasks.md:12-57`, `generated/api-contacts.md:12-18`).

## Authentication and tenant scope

| Caller | What happens | Source |
|---|---|---|
| No `x-session-id` header and no `session_id=` cookie, `GET /api/tasks` | 401 `{"error":"authentication required"}` | `handlers_read.rs:41-52`, `task_api/utils.rs:7-43` |
| Any other `/api/tasks` route | no session lookup at all — only the branch scope below | `handlers.rs:82-409` |
| Authenticated, any role | allowed; the RBAC table lists the prefix with an empty role list for GET/POST/PUT/PATCH/DELETE | `botsecurity-auth/src/rbac_middleware/routes_user/app_routes.rs:172-176` |
| `GET /api/ui/tasks*` | anonymous allowed (`.with_anonymous(true)`) | `botsecurity-auth/src/rbac_middleware/routes_user/ui.rs:7-11` |

Branch resolution is a four-step fallback, and only the first two can ever
succeed in the assembled server:

1. the `branch_id` claim of a verified token (`tenant::branch_from_claims`);
2. a JWT looked up in the pool (`scope::branch_from_jwt_pool`);
3. the `default_branch_id` bot config — dead, because `get_config` is the stub
   returning `""` (`sub_routes.rs:120-122`);
4. `Uuid::nil()`.

(`handlers.rs:29-38`.) A caller whose token carries no branch therefore reads
and writes branch `00000000-…`, and every mutation is additionally constrained
by `WHERE branch_id = $caller` (`task_api/engine.rs:110-143`, `:192-203`), so a
foreign task id is reported as not found rather than modified.

## Route inventory (canonical `tasks` table)

| Method | Path | Answer | Source |
|---|---|---|---|
| GET | `/api/tasks` | `{"tasks":[…]}` — every column, no pagination | `handlers.rs:60-80` |
| GET | `/api/tasks/stats` | `{"total","completed","active","overdue","due_soon"}` | `task_api/stats.rs` |
| POST | `/api/tasks` | `{"task":{…}}` | `handlers.rs:82-120` |
| GET | `/api/tasks/:id` | `{"task":{…}}` or `{"error":"…"}` | `handlers.rs:122-138` |
| PATCH | `/api/tasks/:id` | `{"task":{…}}` | `handlers.rs:226-244` |
| DELETE | `/api/tasks/:id` | `{"status":"deleted"}` | `handlers.rs:284-301` |
| POST | `/api/tasks/:id/execute` | `{"status":"completed","manifest":{…}}` | `handlers.rs:140-190` |
| POST | `/api/tasks/:id/cancel` | `{"status":"cancelled"}` | `handlers.rs:192-224` |
| POST | `/api/tasks/:id/complete` | `{"task":{…}}` | `handlers.rs:246-263` |
| POST | `/api/tasks/:id/reopen` | `{"task":{…}}` | `handlers.rs:265-282` |
| GET | `/api/tasks/:id/manifest` | `{"manifest":{…}}` | `handlers.rs:303-325` |
| GET | `/api/tasks/:id/cards` | HTML cards | `handlers.rs:327-349`, `html_renderers_cards.rs:1-184` |
| GET | `/api/tasks/:id/terminal` | HTML terminal | `handlers.rs:351-373`, `html_renderers_terminal.rs:1-83` |
| GET | `/api/tasks/:id/log` | `{"log":[{"text","type"}]}` | `handlers.rs:375-409` |
| GET | `/api/ui/tasks` | HTML task cards | `task_api/ui_fragments.rs:143-317` |
| GET | `/api/ui/tasks/stats` | HTML stat bar | `task_api/ui_fragments.rs:334-354` |
| POST | `/api/tasks/:id/redistribution-preview` | Revision-checked proposal, eligible/excluded candidates and capacity preview; zero writes | `task_api/redistribution_preview.rs` |
| POST | `/api/tasks/:id/redistribution-execute` | Approved or delegated automatic move with idempotency, audit, notifications and reminder reconciliation | `task_api/redistribution_handlers.rs` |

There is no `/api/tasks/:id/status`, no `/assign`, no `/priority` and no
`/comments` route in this router. Those paths exist in the `botproject` router
in a different shape (see below).

## Redistribution preview and execution

Overdue human work can move to a qualified backup by skills, capacity and
dependencies (#4311). The preview endpoint re-reads the branch task, its
dependencies, recent owners and authoritative people/leave/skill/team/project
membership plus parallel workload; it returns the reason intervention is due,
last owner response, original deadline, remaining effort, capacity
before/after and every candidate's exclusion code without writing anything.
A blocking predecessor, unknown effort/availability, no eligible backup or a
circular handoff preserves the owner and leaves the exception visible to the
lead.

The execute endpoint requires `expected_updated_at`. Inside one branch
advisory-lock transaction it revalidates the revision, reply state, policy
delegation, dependencies, workload and selected backup. Explicit approval or an
active unexpired delegation moves only `assignee_id`/`updated_at`, cancels the
old owner's pending reminders, reconciles the new owner's reminders, records
the decision/reason in `task_redistribution_events` and notifies both parties
once. The same `request_id` replays the stored result; lead defer/reject
decisions are recorded without changing the task. The Tasks modal exposes
trigger, grace days, required skills, permitted teams/projects, backup pool,
maximum moves, cooldown and delegation authorization, and lets a lead accept,
change, defer or reject the proposed owner.

## The `tasks` table

| Column | Type | Note |
|---|---|---|
| `id` | `UUID` | primary key, generated by the server |
| `title` | `TEXT NOT NULL` | |
| `description` | `TEXT` | nullable |
| `status` | `TEXT NOT NULL DEFAULT 'todo'` | free text; the API writes `todo`, `running`, `completed`, `pending`, `cancelled`, `failed` |
| `priority` | `TEXT NOT NULL DEFAULT 'medium'` | free text; the UI filters `low/medium/high/urgent` |
| `assignee_id`, `reporter_id` | `UUID` → `users(id)` | `reporter_id` is never written by the API |
| `project_id`, `parent_id` | `UUID` | `parent_id` is the subtask hierarchy (#878) |
| `due_date`, `completed_at` | `TIMESTAMPTZ` | |
| `tags`, `dependencies` | `TEXT[]`, `UUID[]` | never written by the API |
| `estimated_hours`, `actual_hours` | `FLOAT8` | never written by the API |
| `progress` | `INT DEFAULT 0` | read by the UI, never written by this API |
| `created_at`, `updated_at` | `TIMESTAMPTZ` | |
| `branch_id` | `UUID NOT NULL` → `branches(id)` | tenant scope |
| `stage` | `TEXT NOT NULL DEFAULT 'plan'` | CHECK `plan/build/review/deploy/monitor` |

(`botserver/migrations/6.1.9-01-tasks/up.sql:4-21`,
`6.5.23-branch-scope-cleanup/up.sql:1382-1384`, `6.5.93-tasks-stage/up.sql:1-4`,
`6.7.11-tasks-parent-id/up.sql:7-11`, `botschema/src/core/rbac_roles_tables.rs:171-193`.)

## Create a task

`POST /api/tasks` takes `{title, description?, schedule?, enabled?}`
(`types.rs:93-99`).

| Field | Handling |
|---|---|
| `title` | required; stored verbatim |
| `description` | optional |
| `schedule` | a cron expression; also inserts a row into `auto_tasks` via `scheduler::create_auto_task` (`handlers.rs:104-114`, `scheduler.rs:129-161`) |
| `enabled` | parsed and then ignored — nothing reads it |

Two writes happen, neither in a transaction: the `tasks` row (status `todo`,
priority `medium`, no assignee, no due date — `engine.rs:56-67`) and, when
`schedule` is present, the `auto_tasks` row. The response contains only the
`tasks` row: `{"task":{…}}`. A manifest is also written to the cache under
`task_manifest:<task id>` for 86 400 s (`handlers.rs:98-102`,
`engine_persist.rs:24-38`); its `id` field is a fresh random UUID, not the task
id (`types.rs:172-181`).

## List and read

`GET /api/tasks` ignores its only query parameter (`branch_id` is parsed and
never used, `handlers.rs:19-22,70-76`) and returns every row of the caller's
branch with no ordering, limit, offset or total: `{"tasks":[…]}`.

`GET /api/tasks/:id` returns `{"task":{…}}`. An id that does not parse yields
400 with `{"error":"Invalid task ID"}` (`handlers_read.rs:85-88`); an id that
parses but does not resolve yields **404** with `{"error":"Task not found"}`
(`handlers_read.rs:90-93`, `engine.rs:37-42`).

`GET /api/tasks/stats` returns the same five numbers as the Tasks app stat bar —
`total`, `completed`, `active`, `overdue`, `due_soon` — as JSON, computed by the
same two-query implementation the fragment uses (`task_api/stats.rs`).

## Update, complete, reopen, delete

`PATCH /api/tasks/:id` accepts only these fields
(`types.rs:101-119`):

| Field | Semantics |
|---|---|
| `title` | replaces it; a blank or whitespace-only title is ignored |
| `description` | absent = unchanged, `null` = clear, string = set |
| `priority` | replaces it |
| `assignee_id` | absent = unchanged, `null` = clear, uuid = set |
| `due_date` | absent = unchanged, `null` = clear, timestamp = set |
| `parent_id` | absent = unchanged, `null` = clear, uuid = set |

`status`, `stage`, `progress`, `tags`, `estimated_hours` and `actual_hours`
cannot be changed through this route. The merge is read-then-write with the
branch filter re-applied on the `UPDATE` (`engine.rs:151-209`).

- `POST /api/tasks/:id/complete` sets `status='completed'`,
  `completed_at=now` and returns the row (`engine.rs:212-235`).
- `POST /api/tasks/:id/reopen` sets `status='pending'` and clears
  `completed_at` (`engine.rs:238-260`).
- `DELETE /api/tasks/:id` returns `{"status":"deleted"}`; an unknown or foreign
  id affects zero rows and is answered with 404 `{"error":"Task not found"}`
  instead of a false success (`engine.rs:339-347`). The cached manifest is not
  deleted either (`engine_persist.rs:62-73` is never called from a handler).

## Execute, cancel and the manifest

`POST /api/tasks/:id/execute` proves ownership, sets `status='running'`, loads
the manifest (or builds a fresh one titled "Auto-generated task"), runs
`scheduler_exec::execute_task` and returns
`{"status":"completed","manifest":{…}}` (`handlers.rs:140-190`).

The manifest is the unit of work: `items[].steps[]`, a current status, token
and cost counters, and a terminal log (`types.rs:121-170`). A task created
through the API has **no items**, so `execute_task` walks an empty list, marks
the manifest `completed` and returns `Ok` — no tool, script or model is called
(`scheduler_exec.rs:8-52`). Even with items, each step only shells `echo`
through the `run_command` stub (`scheduler_exec.rs:26-36`,
`sub_routes.rs:110-112`). `execute_step_with_llm` exists but no HTTP route
reaches it (`scheduler_exec.rs:54-73`).

`POST /api/tasks/:id/cancel` sets `status='cancelled'`, marks the cached
manifest cancelled when one exists, and returns `{"status":"cancelled"}`
(`handlers.rs:192-224`, `scheduler_exec.rs:54-60`). Neither route cancels a
process: there is no registry of running work.

A foreign or unknown id returns `404 {"error":"Task not found"}` on execute and
cancel (`handlers.rs:42-48`, `:155-157`, `:206-208`). The other JSON task routes
answer the same 404 (`handlers_read.rs:90-93`, `:108-110`, `:184-186`); the
cards/terminal HTML fragments keep their 200 error `<div>` so HTMX still swaps
it into the page.

## Manifest, cards, terminal and log

All four read the same cache entry and first re-check branch ownership
(`handlers.rs:315-325`, `:339-341`, `:363-365`, `:387-389`).

| Route | Answer | Failure answer |
|---|---|---|
| `/manifest` | `{"manifest":{…}}` | 404 `{"error":"Task not found"}` / 404 `{"error":"Manifest not found"}`, 500 on a store error |
| `/cards` | HTML card list rendered from the manifest | 200 HTML `<div class="error">…</div>` |
| `/terminal` | HTML terminal view | same |
| `/log` | `{"log":[{"text","type"}]}`, type taken from the line's `line_type` | 404 JSON error on an unknown task/manifest, 500 on a store error |

The cache key is `task_manifest:<uuid>` with no tenant prefix, which is why each
handler performs the branch check first (`engine_persist.rs:18-23,40-43`).

## The Tasks app fragments

These two routes are what the suite actually reads.

| Query | Effect | Source |
|---|---|---|
| `filter=all` (default) | every status | `ui_fragments.rs:157-173` |
| `filter=complete\|completed\|done` | `status IN ('done','complete','completed','resolved')` | same |
| `filter=active\|running\|in_progress` | `status IN ('active','running','in_progress','in-progress')` | same |
| `filter=awaiting\|blocked` | `status IN ('awaiting','blocked','pending_approval')` | same |
| `filter=paused` | `status = 'paused'` | same |
| `filter=overdue` | not done and `due_date < NOW()` | same |
| `filter=due-soon` | not done and due within 24 h | same |
| `stage=plan\|build\|review\|deploy\|monitor` | validated against the CHECK list, then `AND stage = …` | `ui_fragments.rs:174-183` |
| `priority=low\|medium\|high\|urgent` | `AND priority = …` | `ui_fragments.rs:184-193` |

The list is capped at 100 rows, ordered `created_at DESC`, then reordered in
memory so subtasks follow their parent; orphaned subtasks are appended at the
end (`ui_fragments.rs:194-217`, `:104-130`). An empty result returns one
`div.tw-task-list-empty` with the copy "No tasks yet. Type an intent above and
press RUN to create one." (`ui_fragments.rs:208-214`).

Scope: the fragment prefers the verified JWT branch and otherwise falls back to
the first bot with `is_default_for_branch = true`, oldest first
(`ui_fragments.rs:75-91`, `:152-155`). A pool failure inside the blocking task
is swallowed by `.ok().and_then(Result::ok).unwrap_or_else(Vec::new)`, so the
app shows the empty state instead of an error (`ui_fragments.rs:203-206`).

`/api/ui/tasks/stats` counts rows by status and computes overdue / due-soon in
a single SQL pass, rendering `total`, `active`, `done`, `overdue`, `due soon`
as an HTML stat bar. `GET /api/tasks/stats` serves the same computation as JSON
through `task_api::stats::load_task_stats`, so the fragment and the REST route
cannot drift (`ui_fragments.rs`, `task_api/stats.rs`).

## Contact-task integration

`botcontacts` mounts a second family on the same prefix
(`botcontacts/src/tasks_routes.rs:15-28`):

| Method | Path | Answer |
|---|---|---|
| GET | `/api/tasks/:task_id/contacts?role=&include_contact_details=` | `[TaskContactWithDetails]` |
| POST | `/api/tasks/:task_id/contacts` | the created `TaskContact` |
| POST | `/api/tasks/:task_id/contacts/bulk` | `[TaskContact]` |
| POST | `/api/tasks/:task_id/contacts/:contact_id` | the updated `TaskContact` |
| DELETE | `/api/tasks/:task_id/contacts/:contact_id` | `{"success":true}` |
| GET | `/api/tasks/:task_id/contacts/suggestions` | `[SuggestedTaskContact]` |
| GET | `/api/contacts/:contact_id/tasks` | `ContactTasksResponse` |
| GET | `/api/contacts/:contact_id/tasks/stats` | `ContactTaskStats` |
| GET | `/api/contacts/:contact_id/tasks/workload` | `ContactWorkload` |
| POST | `/api/contacts/:contact_id/tasks/create` | `ContactTaskWithDetails` |

Payload types are in `botcontacts/src/tasks_types.rs:48-73` (assign, bulk,
update) and `:294-304` (create for contact). Roles are a fixed enum:
`assignee`, `reviewer`, `stakeholder`, `collaborator`, `client`, `vendor`,
`consultant`, `approver` (`tasks_types.rs:20-46`).

**Most of this family is a stub.** The service methods that should persist
assignments return `Ok(())` without touching the database
(`botcontacts/src/tasks_service.rs:262-273`):

| Method | What it really does |
|---|---|
| `verify_contact` / `verify_task` | always `Ok(())` — no existence or tenant check |
| `is_contact_assigned` | always `false` |
| `create_task_contact_assignment` | no-op, nothing inserted |
| `delete_task_contact_assignment` | no-op, nothing deleted |
| `get_task_contact` | returns a synthetic row with a fresh UUID |
| `send_task_assignment_notification` | no-op, yet `notified` is set to `true` by default |
| `get_contact_task_stats` / `get_contact_workload` | all-zero / `low` placeholders |
| `create_task_for_contact` | `create_task_in_db` is a no-op; the response describes a task that was never written |

So `POST …/contacts` answers 200 with a plausible row and persists nothing, and
`DELETE …/contacts/:contact_id` answers `{"success":true}` after doing nothing.

Two reads do reach SQL, with defects:

- `GET …/contacts` does not read an assignment table. It takes the task's
  `assignee_id`, resolves `people.email`, then `crm_contacts` by that email and
  returns at most one synthetic assignee (`tasks_service_helpers.rs:50-96`).
  `include_contact_details: false` still returns a `ContactSummary` — with
  empty names (`tasks_service.rs:158-166`).
- `GET /api/contacts/:contact_id/tasks` ignores `contact_id` when selecting
  rows. `fetch_contact_tasks_db` filters only on status and returns the last 50
  tasks in the database, labelling each with the requested `contact_id`
  (`tasks_service_helpers.rs:98-149`). There is no branch filter in that query,
  so it is the one place in this family that can cross tenants.

## Project-task routes that share the prefix

`botproject` mounts `/api/tasks/:task_id/{progress,dependencies,
dependencies/remove,assign,assignments}` (`botproject/src/lib.rs:62-69`, also
mirrored without `/api` at `:35-42`). They operate on a different model
(`ProjectTask`, resource assignments, Gantt data) and require a real
`AuthenticatedUser` extension:

| Method | Path | Body | Answer |
|---|---|---|---|
| PUT | `/api/tasks/:task_id/progress` | `{"percent_complete": u8}` | `ProjectTask` |
| POST | `/api/tasks/:task_id/dependencies` | `{"predecessor_id","dependency_type","lag_days"?}` | `ProjectTask` |
| POST | `/api/tasks/:task_id/dependencies/remove` | dependency payload | `ProjectTask` |
| POST | `/api/tasks/:task_id/assign` | `{"resource_id","units","work_hours"}` | `ResourceAssignment` |
| GET | `/api/tasks/:task_id/assignments` | — | `[ResourceAssignment]` |

(`botproject/src/handlers/forbidden.rs:258-276`,
`botproject/src/handlers/get_timeline.rs:158-180`.) These rows are **not** the
`tasks` table: updating progress here does not change `tasks.progress` that the
Tasks app renders. `#3035` removed the project router's `PATCH /api/tasks/{id}`
alias precisely because it swallowed the canonical handler with a 405
(`botproject/src/lib.rs:70-73`).

## What the Tasks app actually calls

| App action | Request | Server reality |
|---|---|---|
| Task list + filter pills | `hx-get="/api/ui/tasks?filter=…"` | works; HTML cards (`tasks.html:45-80,114`) |
| Stat bar | `hx-get="/api/ui/tasks/stats"` | works; HTML (`tasks.html:42`) |
| Select a task | `htmx.ajax("GET", "/api/tasks/:id", target "#task-detail-content", swap innerHTML)` | the handler answers **JSON**; the fragment is injected as text (`tasks-progress.js:283-292`, `handlers.rs:134-137`) |
| Progress polling | `fetch("/api/tasks/:id")`, then reads `task.status`, `task.progress`, `task.current_step`, `task.total_steps` | response is `{"task":{…}}`, so `task.status` is `undefined`; `current_step`/`total_steps` are not columns of `tasks` (`tasks-scoped-state.js:296-320`, `tasks-state.js:236-268`) |
| Complete / reopen | `POST /api/tasks/:id/complete` · `/reopen` | works (`tasks-scoped-decisions.js:334,360`) |
| Cancel | `POST /api/tasks/:id/cancel` | works, but the app tests `result.success`, which the handler never returns (`tasks-scoped-actions.js:44-70`) |
| Pause | `POST /api/tasks/:id/pause` | **no such route** — 404, then `response.json()` rejects (`tasks-scoped-actions.js:5-36`) |
| Apply a decision | `POST /api/tasks/:id/decide` | **no such route**; the `.catch` branch fakes success and hides the panel (`tasks-scoped-decisions.js:43-90`) |
| Create & Run (intent bar) | `POST /api/ui/autotask/create` with `hx-ext="json-enc"` | handler expects form-encoded `Form<AutotaskRequest>` and returns `{ok,intent,plan}` with 200 (`tasks.html:94`, `misc_handlers/handle_autotask_create.rs:1-47`); the app expects 202 `{status:"running",task_id}` or `{success:true}` (`tasks-scoped-filters.js:160-230`, `tasks-scoped-state.js:216-255`) |

The working intent-to-automation path is `POST /api/autotask/create-and-execute`,
which returns `{success, task_id, status, message, created_resources,
pending_items, error}` and persists a generated `.bas` in the bot's `.gbdialog`
(`botautotask/src/handlers/load_plan.rs:101-163`; route list in
`generated/api-autotask.md`).

The per-task state the app keeps is client-side only: `TasksState.selectedTaskId`
and the filter in `tasks-scoped-state.js:12-21`, with selected-task panels
(progress, log, terminal, decisions) driven by that id. No server resource is
keyed by selection.

## BASIC keywords

Two keywords are registered by `botbasic_system`
(`botbasic_system/src/keywords/create_task.rs:13,105`; both appear in
`botserver/src/basic/keywords/mod.rs:136,180`):

```text
CREATE_TASK "title", "assignee", "due", project
ASSIGN_SMART task_id, team, load_balance
```

`CREATE_TASK` returns the new task id string. Its `INSERT` names `assignee` and
`created_by` and omits `branch_id`
(`create_task.rs:204-224`), but the `tasks` table has `assignee_id`, no
`created_by` and a `NOT NULL branch_id`
(`migrations/6.1.9-01-tasks/up.sql:4-21`,
`6.5.23-branch-scope-cleanup/up.sql:1382-1384`). The statement therefore fails
at runtime with a missing-column or not-null error on every call.

`SET TASK PRIORITY`, `SET TASK DUE DATE`, `GET TASK STATUS` and the spaced form
`CREATE TASK …` that earlier revisions of this page documented are not
registered anywhere. The compiler's multi-word transform table rewrites
`CREATE TASK "x"` to `create_task("x")`, a function no runtime registers
(`botbasic_compiler/src/syntax_transforms/convert_multiword_tests.rs:36-52`).

## Error shape

Every JSON error is `{"error": "<text>"}` with a status that matches the
failure:

| Situation | Status | Body |
|---|---|---|
| Unparseable id | 400 | `{"error":"Invalid task ID"}` |
| Malformed `assigned_to`/`assignee_id` filter | 400 | `{"error":"Invalid assignee filter"}` |
| Unknown/foreign id on GET, PATCH, complete, reopen, manifest, log | 404 | `{"error":"Task not found"}` |
| Missing cached manifest on manifest/log | 404 | `{"error":"Manifest not found"}` |
| Unknown/foreign id on execute, cancel | 404 | `{"error":"Task not found"}` |
| `GET /api/tasks` without a resolvable session | 401 | `{"error":"authentication required"}` |
| Pool, insert/update or store failure | 500 | `{"error":"…"}` |

(`handlers.rs:37-80`, `handlers_read.rs:41-52`, `engine.rs:34-42`.) The
cards/terminal HTML fragments still answer 200 with an error `<div>` so HTMX
swaps the message instead of discarding the response.

## Not present

| Claimed by the earlier page | Reality |
|---|---|
| `tsk_…` string ids | UUIDs from the `tasks` table |
| `status` in `{pending,in_progress,completed,cancelled}` as a controlled set | free text; the UI also matches `done`, `resolved`, `active`, `running`, `paused`, `blocked`, `awaiting` |
| `priority` in `{low,medium,high,critical}` | free text default `medium`; UI filters `low/medium/high/urgent` |
| `progress`, `time_spent_minutes`, `comments_count`, `attachments_count` on read | only `progress` exists, and this API never writes it |
| `assignee` object with `name`/`avatar_url` | `assignee_id` UUID only |
| PATCH `status` / `progress` | rejected as unknown fields |
| Pagination (`page`, `limit`, `total`), `sort`, `order`, `due_before`, `tags` filters | no parameters beyond the ignored `branch_id` |
| `/tasks/{id}/comments` and comment objects | no route, no table |
| `/tasks/{id}/attachments` (multipart) | no route |
| `/templates`, `/tasks/from-template` | no route |
| `/workflows`, `/workflows/{id}/status` | no route |
| `/automations` rules | no route; scheduling is the `auto_tasks` row created by `schedule` on POST |
| `/tasks/analytics` | no route; the aggregates are `GET /api/tasks/stats` (JSON) and the `/api/ui/tasks/stats` HTML bar |
| `/tasks/{id}/pause`, `/tasks/{id}/decide` called by the app | not registered in any router |
| Per-operation rate limits (100/h create, …) | none; only the global limiter applies (`botserver/src/main_module/server/run_axum_server.rs:136-137`) |
| Notifications on assignment/comment | none in this family |

## Related

- [AutoTask API](generated/api-autotask.md) — the intent → compiled automation flow the Tasks app should use
- [Contacts API](generated/api-contacts.md) — contact rows behind the task-contact integration
- [Generated tasks reference](generated/api-tasks.md) — complete for `botproject`/`botcontacts`, incomplete for `bottasks`
- [Notifications API](./notifications-api.md) — what the platform can actually deliver
- [Projects](/standard/en/05-plan/goals-projects.html) — project tasks, Gantt and resources
