# Plan 🟡 PREVIEW

> **Preview application.** Usable today, not yet part of the supported surface.


<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/plan-screen.svg" alt="Plan Interface Screen" width="960" height="600"></div></figure>

Plan is a board for tracking work in flight: what is being done, by whom, at what priority and how far along. It keeps a local copy per tenant and user and synchronises tasks with the Plan server.

## What it does

| Capability | Detail |
|---|---|
| **Planning board** | A plan containing its work items |
| **Status** | Items move through four columns: To do, In progress, In review and Done (`todo`, `inprogress`, `review`, `done`) |
| **Priority** | Items are ranked Low, Medium, High or Urgent (`low`, `medium`, `high`, `urgent`) |
| **Responsibility** | Each item has an assignee |
| **Progress** | Items carry start and end dates and a completion percentage (0–100) |
| **Dates** | Dates are stored as civil dates at noon UTC; a new item opens on today with a seven-day window |
| **New item draft** | **New task** opens an unsaved editor; cancel, close, backdrop dismissal or Escape leave the board and the stored plan unchanged, and only **Create task** sends the create request. A rejected create keeps the entered values and provisional identifier for an idempotent retry |
| **Views** | The same items as a Kanban board, a Gantt timeline or a list. The timeline scrolls on its own, prints each row's start and end dates, and keeps the previous view when a redraw fails, offering **Retry** |
| **Comments** | Discussion attached to the plan or an item rather than to a separate thread |
| **Import and export** | **Export** downloads the plan as JSON. **Import** parses a chosen JSON file, validates every task (title, identifier, dates, progress, status, priority and lists) and previews the incoming task count before replacing the board; a malformed file, a malformed task (named by position) or a cancelled confirmation leaves the current plan, its local cache and pending sync unchanged. After confirmation the browser keeps an existing server plan id, creates the plan on the server if needed, deletes the previous server tasks when replacing that same plan and creates the imported tasks one by one |
| **Empty plan** | A deliberately empty plan reopens empty; no sample work is generated. The empty board offers a first-task action and a separate **Add sample tasks** action that only runs on request |
| **Recovery** | Unreadable saved data is reported and left in place, without seeding or overwriting it; the user can **Try again** or explicitly **Start a new plan** |

## Server sync and requests

Plan works locally first. The local cache is keyed by tenant and signed-in user. On boot, when the local plan has no tasks, the app calls `GET /api/plan` and adopts the newest visible server plan if one exists; otherwise it calls `POST /api/plan` (title from the board or **My Plan**) and syncs existing local tasks into the newly created plan (`modules/03c_server_state.js`, `botplan/src/handlers.rs`).

Task creates and updates post JSON to `/api/plan/task` and `/api/plan/task/update`, and deletes post to `/api/plan/task/delete`; each request has a 15-second timeout. Successful sync shows **All saved**. A failed sync marks **Not saved — changes are kept here. Check your connection and try again.** (with the HTTP status when present) and leaves the change in local storage. A failed update restores the previous values and reports **Could not save the task. The previous values were restored.** A new-task draft shows the auth/permission or retry message and keeps its values. The server assigns the task id; the client replaces the provisional id and rewrites dependency references to the server id.

Server-side validation returns `400 invalid_plan_request` with `title_required`, `invalid_status` or `invalid_priority` for blank titles or unknown board values; titles and assignees are trimmed, a blank assignee becomes null, and progress is capped at 100. Anonymous callers receive `401`; a plan outside the caller's owner/members/branch is reported as `404`. The server state banner distinguishes:

| State | Message and actions |
|---|---|
| Unauthenticated | **Sign in to save this plan on the server. Your changes are kept on this device.** with **Sign in** and **Retry connection** |
| Forbidden | **You do not have permission to save this plan on the server. Your changes are kept on this device.** with **Retry connection** |
| Unavailable | **Can't reach the server. Your plan is kept on this device.** with **Retry connection** |

Write requests use same-origin credentials and JSON headers. `authHeaders()` sends the bearer token from `GBSecurity`, `GBSession` or the stored `gb-access-token` when available, and the `X-CSRF-Token` header from `GBSecurity.getCsrfToken()` or the `csrf_token` cookie for the double-submit CSRF check (`modules/01_state_helpers.js`). The page loads htmx, when absent, from the absolute suite path `/suite/js/vendor/htmx.min.js` and then `/suite/js/vendor/htmx-json-enc.js`.

### Server routes

`botserver/crates/botplan/src/routes.rs` mounts:

| Endpoint | Method | Description |
|---|---|---|
| `/api/plan` | GET, POST | List visible plans newest first or create a plan |
| `/api/plan/:plan_id` | GET, DELETE | Read a visible plan or owner-delete it |
| `/api/plan/task` | POST | Create a task (provisional `task_id` makes retries idempotent) |
| `/api/plan/task/update` | POST | Patch a task |
| `/api/plan/task/delete` | POST | Delete a task |
| `/api/plan/task/depends` | POST | Replace a task's dependency list |
| `/api/plan/ai/assist` | POST | Ask the configured model for task suggestions |
| `/api/plan/:plan_id/members` | POST, DELETE | Owner adds or removes a collaborator |
| `/api/plan/:plan_id/collaborators`, `/presence`, `/typing` | GET | Collaboration presence and typing views |
| `/ws/plan/:plan_id` | WebSocket | Authenticated collaboration channel |

## Import validation and fixtures

Import checks the selected JSON before touching the board. Rejections are shown in an in-app dialog (or the shared modal when available): unreadable file, invalid JSON, missing `tasks` list, or **Task {index} cannot be imported: {reason}.** The reason is one of: not a task object; no title; missing or duplicated identifier; invalid date; end date before start date; progress not a number from 0 to 100; unknown status; unknown priority; tags or dependencies not lists of text. The confirmation dialog states **Import {count} task(s)? This replaces the current plan and its {current} task(s). Cancel keeps the current plan.** Cancelling reports **Import cancelled. The current plan was kept.** After confirmation, a fully saved import reports **Plan imported with {count} task(s).**; a server-plan failure reports **Plan imported on this device, but it could not be saved to the server.**; a partial task failure reports **Plan imported on this device, but {count} task(s) could not be saved to the server.**

Two deterministic JSON fixtures live under `botserver/crates/botplan/fixtures/`: `seed_plan_4764.json` (one plan with four tasks covering every status and priority, one completed at 100%, one overdue) and `import_plan_4764.json` (**Sample project plan**, four tasks with unique ids). The crate exports `seed_sample_plan(plan_id, owner_id, org_id, branch_id)`: it rewrites the fixture's owner/org/branch to the supplied scope, returns the existing plan unchanged for the same id/owner/branch, and refuses an id already owned by another scope. No production caller invokes it in this repository (only tests), so it is available to a sample bootstrap rather than run automatically. Separately, the empty board's **Add sample tasks** action inserts a browser-side four-task fixture (`sample-4764-*`) with stable ids, one task per status and priority, one completed task and one overdue task.

> **Localization.** Board labels, statuses, priorities, empty/server states and import dialogs use shared locale catalogs (`botlib/locales/en/plan-import.ftl` plus existing suite catalog keys) with English fallbacks; the default title is **My Plan**. Dates format with the active locale using UTC civil dates. The hardcoded Portuguese labels previously shown on the board have been removed.

## Choosing between the planning apps

| App | Shape |
|---|---|
| **Plan** | A board of work items with status, priority and progress |
| [Goals](./goals.md) | Objectives and key results |
| [Project](./project.md) | Projects with phases and deliverables |
| [Tasks](./tasks.md) | Individual tasks, including AI execution |

## Opening it

Plan is a **preview** application. Turn on the **Preview** switch in the left sidebar, then open **Plan** from the app menu.

## See Also

- [Goals](./goals.md) - OKR tracking
- [Project](./project.md) - Phases and deliverables
- [Apps overview](./) - Stability classification for the whole suite
