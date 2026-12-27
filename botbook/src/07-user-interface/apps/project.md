# Project 🟡 PREVIEW - Project Management

> **Gantt charts, tasks, and resources**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/project-screen.svg" alt="Project Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Project is the comprehensive project management module in General Bots Suite. Plan, track, and deliver projects with Gantt charts, task dependencies, resource allocation, and milestone tracking. Project provides everything teams need to manage projects from initiation to completion.

### Import

**Open** accepts Microsoft Project XML (`.xml`), CSV and JSON files. Native
Microsoft Project (`.mpp`) files written by Project 2010 and later (the MPP14
binary generation) are read directly from the separate **Microsoft Project
(.mpp)** menu entry. Project 2007 and earlier write MPP12, MPP9 or MPP8: open
those in Microsoft Project and choose **File > Save As > XML**, then import the
saved `.xml` file here. Password-protected plans and damaged or truncated
containers are refused inline with **Choose XML** and **Cancel**; the project
you already have open keeps its selection and tasks, and no project is created.

The supported-version matrix is: **MPP14** (Project 2010 and later) read
directly; **MPP12** (Project 2007), **MPP9** (Project 2000–2003) and **MPP8**
(Project 98) recognised by name and refused with the XML alternative. A binary
import reports source UIDs, the summary hierarchy, dependency type and lag,
resources and allocation units. Fields the project model cannot store —
baselines, calendar exceptions, additional or resource calendars, custom
fields, time-phased data, priority, cost and work hours — are listed as import
warnings rather than applied silently.

The XML importer keeps the project's working hours per day and its working week.
A task's exact duration in working minutes and a dependency's exact lag in
working-time ticks are retained and exported, while the day-based task and
dependency fields show whole days. Constructs the project model cannot store —
times of day other than midnight, calendar exceptions (holidays and part-day
weeks), additional or resource calendars, baselines and time-phased data — are
listed in an import warning rather than applied silently.

Import and revision compare first open a preview (`POST
/api/projects/import/preview`; `botui/ui/suite/project/project-import-revision.js`
and `project-import-preview-meta.js`). The preview exposes the source kind,
schedule precision (`minute` or `date`), affected tasks with expected dates,
import warnings, internal save status (`preview_only_not_saved` or
`already_applied`), the exact regenerated XML output filename, blocking issues
and every conflict row and pending decision. Nothing is stored until **Create
project** or **Apply revision**; a stale base revision or stale approval token
is refused and the preview itself never writes.

### Export and native `.mpp` save

**Export Project XML** writes the standard Microsoft Project XML (`.xml`) file.
The export endpoint also accepts `format=capabilities`, which reports read,
write and Project XML capabilities separately per build and format, and
`format=mpp-preflight`, which lists every field a native save would drop with
affected counts and task links.

Native Microsoft Project (`.mpp`) save is **not advertised in this build**.
`format=mpp` returns an explicit `unsupported_format` result (HTTP 501) and
never returns XML or the original bytes renamed to `.mpp`. Documented legacy
consumers that still send the old XML fallback can use the versioned
`format=mpp-legacy-xml` (or `mpp_xml_v1`) transition alias: it returns an XML
file with `Content-Disposition` naming `.xml` and
`x-gb-export-format: ms-project-xml-legacy-v1`. The native save contract
defaults to **save a copy**, preserves the original bytes, and refuses a
destructive overwrite unless native fidelity is established; cancellation or
a write failure leaves the source untouched.

`format=original-info` and `format=original` expose metadata or the exact
retained uploaded bytes with the original filename and content type only for an
authorized project whose source was retained; absent or corrupt retained sources
are refused with `original_source_not_retained` or `retained_source_corrupt`.
`format=preserved` serves only a fresh byte-preserving task-rename candidate
whose revision matches the current project; stale, missing or non-XML sources
are refused with `fallback_format=xml` and `fallback_is_regenerated=true`.
`format=xml` is always the regenerated Project XML copy, and the browser uses
the server `Content-Disposition` filename rather than synthesizing one.

Host requirements for the writer candidates:

| Host | Requirement | Current behavior |
|------|-------------|------------------|
| Windows | Licensed Microsoft Project 2010 or later desktop with COM automation on the same host | Candidate only; native write stays unavailable until a recorded create/reopen/compare/recalculate desktop round trip passes for this build |
| Linux | No supported Microsoft Project desktop integration or verified licensed local writer | Native `.mpp` write unavailable; use Project XML export. A read-only MPP parser cannot establish write support |
| macOS | No supported Microsoft Project desktop integration or verified licensed local writer | Native `.mpp` write unavailable; use Project XML export. A read-only MPP parser cannot establish write support |

A writer is advertised only after a recorded round trip proves that Microsoft
Project opens the generated file without repair or manual conversion, compares
tasks by unique ID (including renamed tasks, changed duration, signed lag,
hierarchy, shifts, resource assignments, actuals, baselines and custom field
values), recalculates with matching options to the same driving path and
finish, reopens in General Bots, and an independent reader confirms a native
OLE/CFB container rather than XML or a byte-for-byte copy of the source. The
capability response publishes `version_results` per MPP generation (MPP12
through MPP19 are currently `unavailable` with `write: false`). The executable
verification contract lives in `export/mpp_roundtrip.rs`: an independent
container reader, the unique-ID comparison, and the save-copy delivery seam
that rejects renamed XML, non-project containers and unchanged source bytes.

---

## Features

### Projects

Create and manage projects with full lifecycle support.

| Action | Description |
|--------|-------------|
| **Create Project** | Define project with name, description, and dates |
| **Archive Project** | Move completed projects to archive |
| **Set Status** | Mark as planning, active, on-hold, or completed |
| **Assign Team** | Add team members with roles and permissions |
| **Set Budget** | Define project budget and track expenses |

### Phone layout

Below 768 CSS pixels the three desktop columns become touch surfaces. The
project picker opens from a drawer, task details open as a bottom sheet, and
**Open** (import) and **Export** live in a **More** menu. A view picker replaces
the segmented toggle and starts on the task-list view. Dependencies are linked
with the named predecessor, type and lag controls in the task-detail sheet,
never by dragging. The import preview dialog becomes a full-width phone dialog
with locally scrolling metadata, conflict table, affected-task and decision
lists. Every control keeps a 44 px target
(`botui/ui/suite/project/project-mobile.css`,
`botui/ui/suite/project/project-mobile.js`).

### Gantt Charts

Visual timeline view with dependency management.

| Feature | Description |
|---------|-------------|
| **Timeline View** | Interactive Gantt chart with drag-and-drop |
| **Dependencies** | Link tasks with finish-to-start, start-to-start, etc. |
| **Critical Path** | Highlight tasks affecting project completion |
| **Baselines** | Compare current progress against planned schedule |
| **Zoom Levels** | Day, week, month, quarter views |
| **Scheduling** | Projects run from project start or finish; tasks are auto or manual, with ASAP/ALAP and start/finish no-earlier/no-later, must-start/must-finish constraints plus separate deadlines (`botui/ui/suite/project/project-schedule.js`, `botserver/crates/botproject/src/analysis/schedule.rs`) |
| **Constraints and blockers** | Both CPM passes use the working calendar, actuals, all four link types and signed lag. Negative float, infeasible constraints and cycles are listed with conflicting dates; dependency states distinguish upcoming, satisfied and blocking links (`project-status-panel.js`) |
| **Task Inspector** | The Task Inspector action shows the driving predecessor, controlling restriction or calendar, remaining float, conflicts and downstream milestone impact using the same schedule calculation as the Gantt (`project-task-inspector.js`) |

### Tasks

Detailed task management with priorities and assignments.

| Action | Description |
|--------|-------------|
| **Create Task** | Define task with title, description, start/finish dates, mode, constraint, deadline and type (task or zero-duration milestone) |
| **Set Priority** | Mark as critical, high, medium, or low |
| **Assign Resources** | Allocate the project resource pool to a task with units and work hours from the task details panel |
| **Track Time** | Log time spent on tasks |
| **Set Dependencies** | Link tasks that must be completed in sequence |

### Timeclock actuals

**Review Timeclock hours** in the project toolbar (and the review panel inside the
actuals dialog; `botui/ui/suite/project/project-tracking-timeclock.js`) previews
confirmed Timeclock workdays through `GET /api/projects/:id/timeclock-actuals`
(alias `GET /api/projects/:id/timeclock`). Only confirmed allocations whose Tasks
record has an explicit reviewer-confirmed link to a work activity are eligible.
Open shifts, breaks and unassigned time stay out, and attendance or employee data
never enters the Project payload. Reviewers see each workday/activity row with
current hours, confirmed contribution, proposed total and review state
(`ready`, `no_change`, `conflict`), plus unmapped work staying in Tasks and
unresolved conflicts; read-only project viewers see only non-conflict rows.

Linking is explicit through `POST /api/projects/:id/timeclock-links` with
`source_task_id`, `activity_id` and optional `base_revision`. The server never
guesses a mapping, refuses summary rows, milestones and non-work rows, treats
reusing the same active link as an idempotent no-op, and moving a link to another
activity deactivates the previous record so its history and applied
contributions remain intact. A Tasks record with multiple active links, a missing
or ineligible target row, or an unreconciled prior contribution is reported as a
conflict.

Applying confirmed hours (`POST /api/projects/:id/timeclock-actuals/apply`;
alias `POST /api/projects/:id/timeclock-actuals`) stores each allocation's hours
on the linked activity's actual-work row with its allocation id and source
revision. Every confirmed allocation is applied once: a replay is a no-op even
with an older revision, a corrected allocation revision replaces only its own
contribution while preserving manual entries on the same date, and changing the
link after an apply requires review before reallocating the historical
contribution. Validation or reconciliation issues (for example a missing project
status date, a workday after the status date, or a missing task actual start)
return `422` with code `timeclock_review_required` and leave the project
unchanged. A stale `base_revision` for a real change returns `409` with code
`revision_conflict`. Unavailable allocation storage returns `503` with code
`transient_storage` and nothing is applied. The apply request can also store the
project status date.

### Resources

Resource allocation and capacity planning.

| Feature | Description |
|---------|-------------|
| **Resource Pool** | View all available team members |
| **Add / Remove Resources** | Create work, material or cost resources with max units and rates, and remove them with their assignments (`project-resources.js`) |
| **Allocation** | Assign resources to tasks and remove individual assignments; repeating an assignment updates the existing row rather than creating a duplicate |
| **Capacity** | Track available hours and assigned hours per resource |
| **Utilization** | Monitor resource usage across projects |
| **Conflicts** | Identify over-allocated resources |

The Project app seeds a deterministic demo project for an
organization/branch scope through `ProjectService::seed_demo_fixture`
(`botserver/crates/botproject/src/fixture.rs`); repeated calls return the same
project, tasks, milestone, dependencies, resources and assignments without
bumping the project revision.

### Milestones

Track significant project achievements and deadlines.

| Action | Description |
|--------|-------------|
| **Create Milestone** | Define key project checkpoint |
| **Set Date** | Assign target completion date |
| **Link Tasks** | Associate tasks with milestone |
| **Track Progress** | Monitor milestone completion status |
| **Notifications** | Alerts for upcoming milestone deadlines |

### Reports

Project performance and status reporting.

| Report | Description |
|--------|-------------|
| **Status Report** | Current project health and progress |
| **Resource Report** | Team allocation and utilization |
| **Budget Report** | Expense tracking vs. budget |
| **Timeline Report** | Schedule adherence and delays |
| **Risk Report** | Identified risks and mitigation status |

---

## Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `N` | Create new project |
| `T` | Create new task |
| `G` | Toggle Gantt view |
| `L` | Toggle list view |
| `F` | Filter tasks |
| `/` | Focus search |
| `?` | Show shortcuts |

---

## Project via Chat

### Creating a New Project

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Create a new project: Website Redesign</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>✅ Project created:</p>
      <p>📁 Website Redesign</p>
      <p>📅 Start: Today</p>
      <p>👥 Team: Unassigned</p>
      <p>Would you like to add tasks or set a deadline?</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
</div>

### Showing Project Timeline

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Show project timeline</p>
      <div class="wa-time">14:30</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>📅 Project Timeline (Website Redesign):</p>
      <p>Phase 1: Planning (Week 1-2) ✅ Complete</p>
      <p>Phase 2: Design (Week 3-4) 🔄 In Progress</p>
      <p>Phase 3: Development (Week 5-8) ⏳ Pending</p>
      <p>Phase 4: Testing (Week 9-10) ⏳ Pending</p>
      <p>📊 Overall: 35% complete</p>
      <div class="wa-time">14:30</div>
    </div>
  </div>
</div>

---

## API Reference

Project operations are available via REST API:

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/projects` | GET | List all projects |
| `/api/projects` | POST | Create new project |
| `/api/projects/:id` | GET | Get project details |
| `/api/projects/:id` | PUT | Update project |
| `/api/projects/:id` | DELETE | Delete project |
| `/api/projects/:id/tasks` | GET | List project tasks |
| `/api/projects/:id/tasks` | POST | Create task in project |
| `/api/projects/:id/gantt` | GET | Get Gantt chart data |
| `/api/projects/:id/resources` | GET | Get resource allocation |
| `/api/projects/:id/milestones` | GET | List project milestones |
| `/api/projects/:id/timeclock-actuals` | GET | Preview Timeclock workdays linked to project activities |
| `/api/projects/:id/timeclock-actuals` | POST | Apply confirmed linked Timeclock hours once (alias of `/apply`) |
| `/api/projects/:id/timeclock-actuals/apply` | POST | Apply confirmed linked Timeclock hours once |
| `/api/projects/:id/timeclock` | GET | Alias of the Timeclock actuals preview |
| `/api/projects/:id/timeclock-links` | POST | Confirm or move an explicit Tasks record → activity link |

---

## Related Pages

- [Tasks App](./tasks.md) — Task management and execution
- [Goals App](./goals.md) — Align projects with strategic objectives
- [Calendar App](./calendar.md) — Schedule project meetings and deadlines
- [Drive App](./drive.md) — Store project documents and files
- [Time Clock](./timeclock.md) — Daily hours allocations linked to project activities
- [Suite Manual](../suite-manual.md) — Full Suite overview