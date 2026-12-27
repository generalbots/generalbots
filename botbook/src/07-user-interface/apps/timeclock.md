# Time Clock 🟡 PREVIEW - Time Tracking

> **Employee time clock with GPS tracking, overtime management, and attendance reports**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/timeclock-screen.svg" alt="Timeclock Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Timeclock provides accurate employee time tracking with GPS verification, overtime management, and comprehensive attendance reports. Employees can clock in/out, request overtime, and managers can approve entries and generate payroll-ready reports.

---

## Features

### Clock In/Out

| Capability | Description |
|------------|-------------|
| Clock In | Start work session with GPS verification |
| Clock Out | End work session |
| Break | Start/end break periods |
| GPS Tracking | Location verification on clock events |
| Geofence | Configurable work zone boundaries |

### Next Valid Punch and Workday Timeline

The dashboard reconciles the employee's punches for the current day instead of
showing every action at once:

| Behaviour | Description |
|-----------|-------------|
| Next punch | The dashboard names and highlights the only valid next action (clock in, clock out, start break or end break) for the selected employee |
| Alternatives | A legal alternative is offered next to the primary action (for example, starting a break after clocking in) |
| Server validation | `/api/timeclock/clock` rejects a punch that does not follow the employee's last punch with `409 Conflict` |
| Workday timeline | Entry, break start/end and exit are rendered chronologically with the minutes since the previous punch |
| Live totals | Worked and break minutes exclude each other and include the currently open interval |
| Reconciliation | Every punch rewrites the day's `timeclock_records` row so the dashboard and Records tab agree |

The employee selector on the dashboard uses the same `/api/hr/employees` list
as the overtime dialog and keeps the manual employee-id fallback when the list
is empty or unavailable. Choosing an employee from the initial empty state loads
the dashboard fragment for that employee immediately, so the next valid punch
and timeline appear without pressing Refresh first.

### Records

| Capability | Description |
|------------|-------------|
| History | Complete work session history |
| Edit | Manager corrections with notes |
| Filters | Filter by date, employee, or status |
| Export | CSV and Excel export |

### Overtime

| Capability | Description |
|------------|-------------|
| Request | Employee overtime requests |
| Approve | Manager approval workflow |
| Policies | Configurable overtime rules |
| Tracking | Cumulative overtime tracking |

The Request Overtime dialog keeps the draft it is showing independent of a
request that is already being sent. When an earlier answer arrives after the
operator reopened the dialog or edited another draft, the app acknowledges that
request in the background with its employee and date and leaves the visible
draft intact; only the unchanged draft that produced the submission is closed
and reset. Closing a submitted dialog states that the send continues and that
closing only hid the form (`botui/ui/suite/timeclock/timeclock.js`).

A submit is coalesced while it is in flight: a second click, Enter or a repeated
submit event reuses the one pending request, and the dialog announces that the
send is in progress. A definite refusal keeps every value for correction; a lost
or unconfirmed reply is never reported as success and the same values are not
posted again until they change. A confirmed request clears the form for a new one.

### Workday intervals and reconciliation

Timeclock reconciles accepted punches into one workday per employee, keeping an
overnight run on the day it clocked in:

| Rule | Behaviour |
|------|-----------|
| Half-open intervals | Working and break intervals are `[start, end)` in UTC, so adjacent segments share a boundary without overlapping |
| Source identity | Every interval carries the stable source event ids of its start and end punches |
| Open shifts | An interval without an exit stays open and is bounded by the reconciliation time; its time is provisional only |
| Breaks | Break intervals are excluded from worked time and never contribute allocated minutes |
| Exact aggregation | Durations are summed in exact seconds and converted to whole minutes once (`seconds / 60`), avoiding per-segment rounding drift |
| Overnight and timezone | A shift that crosses midnight or a timezone transition stays one workday and is not split at UTC midnight |

### Task allocations and employee identity

`/api/timeclock/allocations` (`GET` lists the caller branch's allocations,
optionally filtered by `workday`; `POST` creates or revises one allocation) is
the confirmed-workday boundary consumed by Project. Each allocation carries
`source_task_id`, `employee_id`, `workday`, whole `minutes`, `revision` and a
`status` of `confirmed`, `open_shift`, `break` or `unassigned`. Validation
requires non-nil source and employee ids, whole minutes between 0 and 1440, and a
revision of at least 1; the default revision is 1 and the default status is
`confirmed`. Re-sending the same revision with the same values returns the
stored allocation, while a stale revision or a reused revision with different
values returns `409 Conflict`.

Task reconciliation follows these rules:

| Rule | Behaviour |
|------|-----------|
| Verified identity | Allocation writes require an explicit, active user ↔ employee link inside the validated branch; a matching UUID, name or email alone is insufficient. Allocation reads stay inside the validated branch scope |
| Attendance stays available | When the link is missing, ambiguous or delegated, punching remains usable and the allocation response explains why task credit is unavailable |
| Delegation | A delegated punch relationship can record punches but never grants task credit to the delegate |
| Branch scope | Missing branch claims fail closed for allocations; cross-branch employees and tasks are rejected without changing punches or disclosing another worker's data |
| Task switches | A switch closes the previous allocation and starts the next task at the same instant; at most one allocation is open |
| Breaks and clock-out | A break start or clock-out ends the active allocation at the accepted punch; after a break, time stays unallocated until the worker explicitly resumes or picks a task |
| Bounds | Every allocation is intersected with actual worked intervals, so breaks, unallocated time and unworked gaps never count |
| Idempotent replay | A retried punch or switch with the same source event id reproduces the original outcome; concurrent switches at the same instant serialize deterministically |
| Downstream failure | Accepted punches and attendance totals are retained independently; failed downstream updates remain pending and recover from their source event id |
| Revisions | Confirmed work derives the next allocation revision from the stored task/employee/workday rows; a source change recomputes affected time without editing attendance |

Scheduled shifts and breaks come from the employee's effective `hr_schedules`
row through the branch-scoped HR lookup (`bothr::employee_schedule`), including
overnight shifts and explicit break windows. Schedule breaks are advisory; the
allocation boundary always follows accepted punches.

The runtime endpoints drive the same rules from the existing Timeclock and
Tasks panes:

| Endpoint | Behaviour |
|----------|-----------|
| `GET /api/timeclock/workday` | Returns the reconciled workday view for the signed-in worker (or a scoped `employee_id`): worked, assigned and unassigned minutes, the running task, task rows with status and pending-sync state. No notes, location or attendance details leave Timeclock |
| `GET /api/timeclock/workday/tasks` | Lists branch-scoped assignable tasks for the verified worker; same-named tasks are distinguished by id and project reference, and standalone tasks are included |
| `POST /api/timeclock/workday/task` | Starts, switches or stops the worker's task allocation. A missing or null `task_id` stops without clocking out. The response confirms the previous and new task plus the refreshed workday; a stale `expected_revision` returns `409` and a replayed `source_event_id` is idempotent |
| `POST /api/timeclock/workday/reconcile` | Retries a pending downstream allocation sync for the verified worker |

Starting a task requires an open working interval: before clock-in or during a
break it returns `409` with a localized explanation, and after a break the
worker must explicitly choose a task to resume. The Timeclock dashboard renders
the workday allocation section (`/suite/timeclock/fragments/workday` with worked,
assigned and unassigned totals and its start/stop/reconcile forms) and links
each task row back to the Tasks inspector. The Tasks inspector renders the same
workday summary with Start, Switch, Resume and Stop controls
(`tasks-allocation.js`), keeping both open panes consistent through broadcast
storage events, focus/poll refresh and the revision check.

Every accepted punch and task action reconciles the workday into
`timeclock_allocations`, the confirmed-workday boundary Project consumes.
Allocation rows keep a deterministic id per employee/workday/task and only
increment their revision when minutes or status change, so a replay is a no-op
and a correction replaces only its own contribution. Task `actual_hours` is
derived from confirmed slices while preserving distinct manual or imported
work; open shifts stay provisional and do not count. A failed downstream sync
marks the view `pending` and is retried from the stored source events without
blocking clock-out.

Only `confirmed` allocations cross into Project, and only when a reviewer has
explicitly linked the Tasks record to a Project activity. Open shifts stay
provisional, and breaks and unallocated time are excluded. Project previews and
applies those linked workdays once, preserves manual actual entries, versions
corrections and leaves open shifts, breaks and unassigned time out; see
[Project](./project.md) for the link and apply contract.

The `bottimeclock::reconcile_fixture` module provides deterministic, branch-keyed
scenarios for the reference day, zero-allocation day, open shift, overnight
shift with a break across midnight and short adjacent segments across a
timezone transition. The `epic_reference_day` fixture covers the 08:00–17:00
day with a task switch, break/resume and an optional 30-minute unassigned tail.
Every fixture id is a UUID v5 of the branch and a stable logical key.

### Reports

| Capability | Description |
|------------|-------------|
| Hours | Total hours worked per period |
| Attendance | Absence and presence tracking |
| Payroll | Payroll-ready summary reports |
| Analytics | Trend analysis and dashboards |
| Generate | `POST /api/timeclock/reports` with `period: "YYYY-MM"` aggregates the branch's records and approved overtime, then creates or refreshes one report row per period |

The header **Generate report** action requests the current month from
`POST /api/timeclock/reports`. Generation is idempotent for a period: rerunning
it updates the existing branch report instead of adding a duplicate. The
Reports tab is refreshed only when it is the active tab; the status region
announces progress, completion with the period, or the failure reason.

### Sample Fixture

`bottimeclock::fixture` provides deterministic, idempotent sample data for the
dedicated sample tenant/branch. Every row id is a UUID v5 of the branch and a
stable logical key, so rerunning the seed never duplicates rows, and every
query/row stays inside the supplied branch scope.

| Item | Seeded rows |
|------|-------------|
| HR employees | Two neutral sample employees (`@example.com`), no real PII |
| Today's punches | A completed run plus an open run (clocked-in), and an open break (on-break); last week has a complete clocked-out run |
| Records | Today's open records and last week's complete records, matching the punch log |
| Overtime | One pending request and one approved request, tied to the sample employees |
| Schedule and rule | Weekday 09:00–18:00 schedules with a 60-minute break and one 44-hour overtime rule |
| Identity link | When the scope has an actor, one active self link from that actor to the first sample employee (`timeclock_employee_links`) |
| Report | One report for the current month so the Reports tab is usable immediately |

The fixture creates no outbound messages, payments, model calls, secrets or VM
starts. HR employee/schedule/rule rows are created only inside the sample
branch/bot scope; real tenants are never used as a fallback.

---

## Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `Ctrl + I` | Clock in |
| `Ctrl + O` | Clock out |
| `Ctrl + B` | Start/end break |
| `Ctrl + R` | View records |
| `Ctrl + H` | Request overtime |
| `Ctrl + P` | Generate payroll report |
| `Ctrl + F` | Filter records |
| `Esc` | Close current view |

---

## Timeclock via Chat

<div class="wa-chat">

**User:** Clock in

**Bot:** Clocking you in now...

**Clock-in recorded:**
- **Time:** 09:00 AM
- **Location:** Office (verified)
- **Date:** January 16, 2024

You are now clocked in. Have a productive day!

*Tip: Don't forget to clock out or start a break when needed.*

---

**User:** Show my hours this week

**Bot:** Your hours for this week (Jan 15-19, 2024):

| Day | Clock In | Clock Out | Hours |
|-----|----------|-----------|-------|
| Mon | 09:00 | 18:00 | 8.0h |
| Tue | 08:45 | 17:30 | 7.75h |
| Wed | 09:00 | 19:00 | 9.0h |
| Thu | 09:15 | — | In progress |
| Fri | — | — | — |

**Total this week:** 24.75 hours
**Overtime:** 0.75 hours

Would you like to request overtime or generate a report?

</div>

---

## API Reference

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/timeclock/clock` | POST | Clock in, clock out or toggle a break |
| `/api/timeclock/events` | GET | List one employee's punches for a day |
| `/api/timeclock/records` | GET | List time records |
| `/api/timeclock/allocations` | GET | List the branch's confirmed and unconfirmed daily hours allocations |
| `/api/timeclock/allocations` | POST | Create or revise a daily hours allocation |
| `/api/timeclock/workday` | GET | Reconciled assigned/unassigned minutes, running task and task rows for a workday |
| `/api/timeclock/workday/tasks` | GET | Branch-scoped assignable tasks for the verified worker |
| `/api/timeclock/workday/task` | POST | Start, switch or stop the current task allocation |
| `/api/timeclock/workday/reconcile` | POST | Retry a pending downstream allocation sync |
| `/api/timeclock/overtime` | GET | List overtime requests |
| `/api/timeclock/overtime/{id}/approve` | POST | Approve overtime |
| `/api/timeclock/forms/overtime` | POST | Submit an overtime request |
| `/api/timeclock/reports` | GET | Hours, attendance and payroll summaries |
| `/api/timeclock/reports` | POST | Generate or refresh a monthly `YYYY-MM` report |

---

## Related Pages

- [Employees](../../04-basic-scripting/templates/employees.md) — Employee management
- [Attendance Queue](../../06-channels/attendance-queue.md) — Human hand-off queues
- [Project](./project.md) — Review and apply linked Timeclock daily hours
