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
Timed deadlines are saved as local wall-clock times; a time skipped by a
daylight-saving transition is rejected so the saved deadline does not shift.

The task editor includes a cumulative **Time logged (hours)** value alongside
the estimate. It is stored on the branch-scoped task row and survives reloads;
blank clears the logged total, while negative, non-finite and unreasonably
large values are refused. This records the task total, not a per-person or
per-session time-entry history.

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
task.

The task inspector also shows the reminder policy and its next action. The rule
defines an advance notice, a post-deadline grace period, maximum attempts with
retry backoff, business hours, time zone, holidays, an optional escalation lead
and a pause or expiry instant. Preview computes the send times without writing;
approving, pausing or resuming the rule saves the policy and reconciles its
pending jobs in the same transaction (`deadline_handlers.rs`,
`deadline_store.rs`). Tasks without an assignee or deadline are called out and
send nothing.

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
**Blocked / Issues** or **Paused** rather than disappearing. The AutoTask run list uses the shared localized date formatter when available, falls back to the browser locale when it is not, and omits malformed dates.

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
