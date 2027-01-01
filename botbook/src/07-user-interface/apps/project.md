# Project

The Project app plans tasks, dependencies, calendars and Gantt timelines through
the project routes registered by `botserver/crates/botproject/src/lib.rs`.

## Preview a Goals revision

In **Goals → Growth plan**, open the work breakdown and Gantt preview in
Project. The preview uses the selected draft revision and included initiatives.
If the revision has changed, reopen the latest one in Goals. Access is checked
when the preview opens.

Editors can expand **Business Plan** above the initiative list to compare
the proposal with the current strategy in the selected language. The title
and version come from the active workspace. This reference updates when
you reopen the draft. It does not change the approved schedule.

Change a work item's earliest start, deadline or effort to compare dates.
The preview assumes eight hours per weekday and starts successors on the next
weekday after their predecessors finish. Uncovered hours are effort beyond the
hours assigned in this revision. A warning appears when the calculated finish
exceeds the deadline or the plan period.

**Reset preview** restores the draft values. **Return to this Goals draft**
opens the source plan. Changes in this preview are temporary. They create no
projects, tasks or messages.

## Gantt date/drag preview and confirm

Moving a Gantt bar or editing a task date goes through the authenticated,
tenant-scoped and revision-checked schedule-change endpoint:

- `POST /api/projects/:project_id/tasks/:task_id/schedule-change`
- canonical alias `POST /projects/:project_id/tasks/:task_id/schedule-change`

The request body takes `base_revision` (required) plus either:

- `proposed_start_day` / `proposed_end_day` (Gantt day numbers, `0` = Monday
  1970-01-05), or
- `proposed_start_date` / `proposed_end_date` (`YYYY-MM-DD`), or
- `day_delta` to shift the current span.

Optional fields: `task_uid`/`uid` (must match the project task's stable Gantt
UID), `confirm` (default `false`; `true` applies) or its inverse `dry_run`
(`true` previews), and calendar overrides in `calendar.working_weekdays`
(Monday-first `[bool; 7]`), `calendar.holidays` (day numbers) or top-level
`working_weekdays` / `holidays` / `workweek`.

Preview returns `old` and `new` ranges with dates, Gantt days and duration,
`warnings`, `calendar`, `applied: false`, `preview_only: true` and never writes.
Validation uses the same rules as `botooxml::gantt::preview_drag`:

- default calendar is Monday-Friday working, Saturday/Sunday closed;
- starting on a weekend or declared holiday is refused with
  `non_working_start`;
- an end before the start is refused with `invalid_range`;
- tasks with an unsupported scheduling constraint (or `MustStartOn` without a
  `constraint_date`) are refused with `unsupported_constraint`.

Refusals return `refused: true`, `accepted: false`, `code`, `reason` and a
`refusal` object; preview returns HTTP 200 with that typed refusal body and no
task/project mutation.

Confirm (`confirm: true`, or `dry_run: false`) applies the same validation and
then updates the task durably only when `base_revision` matches. Stale
mutations return HTTP 409 with `code: "revision_conflict"` and
`expected_revision` / `current_revision`; missing revisions return
`base_revision_required`; unsafe proposals return HTTP 400 with the typed
refusal code and zero mutation. Successful confirms return `applied: true`,
`durable: true`, `resulting_revision` and the saved `task`.

The Project UI wires Gantt bar drag and `Alt+Left/Right` keyboard nudge to
this flow. Preview prefers the bounded WASM worker client
(`/suite/project/project-gantt-wasm-worker.js`, `gb_gantt_preview_drag`) with a
bounded timeout and fail-closed local parity fallback. Preview performs no
network request and never mutates task dates, actuals or baselines; the review
panel shows old/new dates, warnings and typed refusal codes. Explicit Confirm
posts `confirm: true` with the preview's `base_revision`; refusals and HTTP 409
`revision_conflict` keep the draft and original task untouched. The legacy
direct Gantt nudge `PUT` is replaced by this preview/confirm flow.

The legacy `/api/projects/:project_id/timeline`, Gantt and task update routes
remain unchanged and compatible.

## Clearing optional fields

When editing a resource through the API, omit `email` to keep the current
address. Send `{"email": null}` to remove it or supply a new address to
replace it. The same distinction applies to an optional project description.
For optional rates, use zero to record a free resource and `null` to clear
the rate.

## Large schedule imports

One import accepts up to 10,000 tasks, 1,000 resources and 10,000 assignments.
The upload must also fit within 25 MiB. Check all four limits before uploading.
If Project refuses a file that exceeds a limit, no partial schedule is saved.

## Working with Microsoft Project files

**Download original file** returns the uploaded bytes, excluding later edits.
Use **Project XML** to share a regenerated schedule and review the export
warnings. The Linux build can read supported MPP14 files. Native MPP saving
stays hidden until a writer has passed Microsoft Project desktop verification.
A refused save leaves the original file available for download.

## Native Microsoft Project (MPP14) save contract

Native `.mpp` writing stays disabled until this build records a verified desktop round trip; the API advertises separate read, native-write and Project XML capabilities. `format=mpp` is a native-only request and returns HTTP 501 `unsupported_format` with an Export Project XML action when the writer is unverified, never renamed XML or the original bytes. `format=mpp-preflight` reports the save-copy default, unsupported fields with affected counts and task links, and destructively overwriting the source is refused without established fidelity. `format=xml` and the versioned `mpp-legacy-xml` alias return real Project XML; `format=original` returns retained source bytes only.

The licensed local candidate writer builds an MPP14 OLE/CFB container with task row IDs distinct from unique IDs (sequential display positions after the UID 0 summary row), split calendar shifts, zero-duration milestone instants, preserved MSPDI custom fields (Text, Number, Cost, Date, Flag and Duration) and task/resource ExtendedAttribute values imported from MPP. Its output has been opened by the independent MPXJ/ProjectLibre oracle on Linux, but Microsoft Project desktop create/reopen/recalculate comparison remains the release gate for advertising native save. The Linux documentation must keep that Microsoft Project limitation explicit.
