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

A goal-linked task also opens the goal picker, and a task can carry links to
other resources through the shared links surface.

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
