# Tasks 🟢 GA - Task Management

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/tasks-flow.svg" alt="Task execution flow" width="960" height="524"></div></figure>

> **Task management with AI autotask execution.**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/tasks-screen.svg" alt="Tasks Interface Screen" width="960" height="600"></div></figure>

Tasks is the suite's task board and run console. It holds ordinary to-dos and
also tracks the multi-step runs an AI intent starts. It is not a separate app
builder: an `APP_CREATE` intent is executed by the agent/autotask pipeline, and
the resulting app is opened in Vibe.

## The board

| Filter | Shows |
|---|---|
| **All Tasks** | every task in the current scope |
| **Complete** | finished tasks |
| **Active Intents** | runs that are currently executing |
| **Awaiting Decision** | runs paused on a choice only a person can make |
| **Paused** | runs stopped without being finished |
| **Blocked / Issues** | runs that need attention |

The header also shows due-today and overdue counts, tasks assigned to the
signed-in user, and an "Active Time Saved" counter. The list is scoped to the
current bot database and the shared resources the caller can see.

## Creating a task

**New Task** takes a title, description, assignee, due date and priority
(urgent, high, medium or low), and supports subtasks. A task can be marked
complete or incomplete and deleted after confirmation.

The assignee picker previews the remaining week before anything is saved.
Capacity is the person's working hours minus approved leave; known remaining
effort (estimated hours minus actual hours) counts as committed, blocked work is
called out with its policy, and tasks without an estimate are listed separately
instead of being counted as free time. A proposed estimate can be previewed across
this week and the next. Switching candidates only refreshes the preview — it
never assigns — and an edit confirms against the revision the editor opened with,
keeping the draft in place on a conflict (`tasks-assignees-capacity.js`,
`tasks-assignees-capacity-view.js`, `tasks-edit-save.js`).

**Repeat** turns the task into a manual series without starting an automated
run. Choose Daily, Weekly or Monthly, a start date, a wall-clock time and a
named time zone, then an ending rule: never, on a date, or after a number of
occurrences. The form previews the next three dates, states the rule before
saving, and lets each preview row be skipped or moved. Monthly series skip a
month that does not contain the selected day; a time skipped by a daylight-saving
change moves to the next valid time, and a repeated time uses its first
occurrence. Every materialized occurrence is an ordinary task with its own
progress, owner and discussion, and creation is keyed by the series and the
original slot so a retry does not add a duplicate to the assigned queue.

The quick input accepts natural language — for example "remind me to call John
tomorrow" — and the server classifies it into an intent type. `TODO` creates a
task; `APP_CREATE` starts the agent run and shows its progress; `MONITOR`,
`ACTION`, `SCHEDULE`, `GOAL` and `TOOL` route to their own mechanisms.

## Task detail

The detail panel carries the type and description, assignee and due date,
priority and subtasks, plus:

| Section | What it shows |
|---|---|
| Goal progress | current value, target value and percent for a goal-linked task |
| Actions | the actions recorded for the task; "no actions yet" until one runs |
| Pending info | the missing information a run is waiting for |
| Scheduler info | the schedule that will run the task, when one is attached |
| Monitor info | the monitor condition that wakes the task |
| Comments | threaded collaboration comments, with the shared share dialog |
| Task hours | today's reconciled worked, assigned and unassigned minutes, running task and Start/Switch/Resume/Stop controls (`tasks/tasks-allocation.js`) |

The task-hours panel reads `GET /api/timeclock/workday` for the signed-in
worker's verified employee and posts `POST /api/timeclock/workday/task`.
Starting never clocks the worker in; outside an open working interval or on a
break the Start control explains why it is unavailable and after a break the
worker must explicitly choose a task. Stopping never clocks out, changes
progress or completes the task. A missing or archived running task can still be
stopped, a retried action reuses its `source_event_id`, a stale
`expected_revision` reloads the current workday, and a late response never
applies to a different selected task or employee. Another open Timeclock pane
refreshes through the shared broadcast key (`tasks/tasks-allocation.js`,
`timeclock/timeclock-allocation-bus.js`).

A task with recorded steps shows a **Step timeline** in place of the empty
detail pane. Completed steps fold into a summary and the first blocked step is
pinned with its reason, dependencies and next allowed action. **Preview change**
shows what an approve or retry would do before the request is sent; a preview
refused as stale reloads the current step, and a second retry cannot start while
one is running. The selected task and step are stored, so a refresh returns to
the same step. **What is blocking this step?** opens Chat with a removable
context referencing only the task and step (`tasks/tasks-step-timeline.js`).

An occurrence from a manual series shows its readable **Repeats** rule in the
editor. Saving applies to this occurrence only, or to this and the following
occurrences; **Cancel future occurrences** removes the remaining non-completed
ones. Completed occurrences are excluded from a following edit, so their
original owner, discussion and dates stay intact.

The same inspector edits the inter-task prerequisite graph. **Blocked by
(upstream)** lists the tasks this task waits for and **Blocks (downstream)**
lists the tasks that wait for it. A searchable picker finds a candidate by
title or task ID and previews the link before it is added. A self-link, a
duplicate or a link that would close a path is refused, and a cycle is shown in
reading order (for example `Design → Review → Build → Design`) with a shortcut
to the offending dependency. Editing keeps going while you inspect that task,
and a failed save leaves the draft in place. The server re-reads the latest
graph inside the same transaction before writing, so two simultaneous edits
cannot together form a cycle. Manual links change readiness only; they never
start an automation retry (`tasks/tasks-dependencies.js`).

A goal-linked task also opens the goal picker, and a task can carry links to
other resources through the shared links surface.

## Redistribution

**Redistribute** opens the overdue-work modal for the selected task and calls
`POST /api/tasks/:id/redistribution-preview` and
`POST /api/tasks/:id/redistribution-execute`. The policy selects propose for
approval or delegated automatic handoff, a trigger (overdue beyond grace or
owner unanswered), grace period, required skills, permitted teams and projects,
backup pool, maximum moves and cooldown. Opening the modal and pressing
**Preview** disable **Move task** until a fresh preview returns; each preview
clears the previous preview, request id and timestamp. **Move task** stays
disabled without a selected eligible backup, when the evaluation returns
`blocked` or `exception`, while busy, and after a successful move. Execute sends
the preview timestamp, task `expected_updated_at`, selected backup and a stable
request id; success updates the task revision, reports **Task moved once.** and
keeps **Move task** disabled until a new preview. A failure renders the
server-supplied preview and failure status (or keeps the action disabled when
there is no preview); **Defer** and **Reject** record their decision through the
same execute route (`tasks/tasks-redistribution.js`).

## Deadline reminders

The task inspector also shows a **Deadline follow-up** panel with the original
commitment, current deadline, latest proposed ETA, blocker and next check.
The current owner can acknowledge, give an ETA, report a blocker, request help
or mark the task done; each response carries a stable request id and the task
revision, and duplicate submissions leave one history entry. A proposed ETA is
reviewed separately from the committed date: accepting it changes the deadline
under the configured lead's permission and keeps the original date next to the
new one, rejecting it preserves the original date, and acknowledging receipt
never completes the task (`deadline_handlers.rs`, `tasks/tasks-deadline-response.js`).
A reported dependency blocker is shown with the blocking task, routes one
request to its owner (or the configured lead when no owner is reachable), and
pauses follow-up until the dependency clears. Expired reminder links, replies
from a former owner and replies after closure are refused without mutating the
task. Responses carry a stable request id, the task's `expected_updated_at` and
the latest owner `reminder_id`; if the deadline panel fails to load, it clears
the task summary, disables the response actions and reports the refusal,
including a sign-in message on 401. Closed tasks close an open form and disable
every response action, and a task without an owner disables those actions too.

Task APIs resolve the signed-in user from the verified request identity (email
claim or directory subject folded to the canonical UUIDv5 `users.id`) and the
legacy `session_id` header or cookie, falling back to the opaque suite session
from `Authorization: Bearer` or the HttpOnly `gb-access-token` cookie;
unrelated cookies no longer shadow that session (`task_api/utils.rs`,
`task_api/viewer.rs`). The deadline, reminder and redistribution panels call the
API with same-origin credentials and add `X-CSRF-Token` from the `csrf_token`
cookie when the shared auth helper did not supply one.

The task inspector also shows the reminder policy and its next action. The rule
defines an advance notice, a post-deadline grace period, maximum attempts with
retry backoff, business hours, time zone, holidays, an optional escalation lead
and a pause or expiry instant. Preview computes the send times without writing;
approving, pausing or resuming the rule saves the policy and reconciles its
pending jobs in the same transaction (`deadline_handlers.rs`,
`deadline_store.rs`). Tasks without an assignee or deadline are called out and
send nothing. Reminder-panel actions send the task's `expected_updated_at` and
the latest owner `reminder_id` for acknowledge/ETA replies; a failed load shows
an alert, distinguishes 401/403 as sign-in required and clears on success
(`tasks/tasks-reminders.js`).

Delivery runs in the background scheduler, not in the browser tab. Each job is
keyed by task occurrence, due revision, recipient, policy and stage, claimed
with a worker lease, and rechecked immediately before dispatch for the current
owner, task state, deadline revision, blockers, replies, active policy,
recipient authorization and notification preference. Transient faults retry
with backoff up to the policy limit; invalid destinations and permanent
refusals fail without counting as owner silence, and exceptions route to the
authorized lead. The panel shows queued, provider-accepted, delivered, failed,
suppressed and acknowledged jobs separately with the attempt count, next retry
and reason; a provider replay with the same delivery key never creates a second
visible notice (`deadline_delivery.rs`, `tasks/tasks-reminders.js`).

## Autotask runs

Active intents appear in the board with a live progress tree. The progress
panel shows the run's status, the current step, the progress log and a live
terminal of agent activity; updates arrive over the tasks WebSocket. When a run
reaches a decision point it stops in **Awaiting Decision** and presents the
options — choosing one resumes it. A run that fails or is stopped stays in
**Blocked / Issues** or **Paused** rather than disappearing.

## What Tasks is not

- **Not a project manager.** Phases, deliverables and project timelines belong
  to [Project](./project.md).
- **Not the app builder.** App creation is an agent run; the workspace that
  opens the built app is [Vibe](./vibe.md).
- **Not the automation editor.** Schedules and event triggers belong to
  [Automations](./automations.md).

## See Also

- [Project](./project.md) — phases and deliverables
- [Plan](./plan.md) — OKRs and roadmap boards
- [Goals](./goals.md) — measurable goals a task can advance
- [Vibe](./vibe.md) — the workspace for generated apps
