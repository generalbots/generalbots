# Tasks

Use **New task** to enter a title, choose an assignee and set a deadline.
Open the task to edit its details, add a comment or review reminders. Logged
hours are a cumulative total. Entering 1.5 sets the total to 90 minutes.

Task comments are available to the authenticated reporter or assignee when
their active organization membership and verified branch match the task.
An explicit viewer grant permits reading only. Task relationships do not grant access across organizations or
branches.

## Work assigned from Goals

Select **Assigned to me** to see published work. Completing a task sets its
progress to 100%. Reopening it returns it to **To do**, clears its completion
date and resets progress to 0%. The assignee and task ID stay the same.
Closing a task does not count as revenue.

Department redistribution uses the active People directory, weekly working
hours, approved leave and scheduled Tasks and Project work. Missing weekly
hours leave availability unknown. An owner can review uncovered hours in
Goals before approval. If capacity changes before publication, refresh the
assignment preview and review the revised plan.

## AutoTask items

Enter a description and choose **Create for review** to save a request in
**Awaiting approval**. This action creates a pending approval in the active
workspace without generating a script or running the automation.

An empty list means the request returned an empty array. A failed request,
invalid response or 15-second timeout shows a load error. If access is denied,
check the signed-in account and its permissions. Reopen Tasks to retry.
An item offers **Edit source** only when it reports a source path.
Awaiting approval and failed items can appear without any generated source.

## Sample workspace

The optional [Tasks SQL fixture](../../../../botserver/crates/bottasks/tests/tasks_4779.sql)
runs in one PostgreSQL session after sample provisioning and the Goals pack.
It checks the sample tenant, organization, branch, bot and user membership.
The standard startup seed does not run this file automatically.

Open **Launch review** to see its comment, paused reminder policy and 1.5
logged hours. The fixture also stores a 90-minute time entry. A goal link
requires an unarchived sample objective owned by the sample user.
**Check launch copy** is an overdue subtask that depends on the completed
**Review brief**. Deadlines are relative to first insertion. Replaying the
fixture preserves edits and dates, so Launch review becomes overdue after
two hours.

The two manual AutoTask records have no program. They illustrate a pending
approval and a failure without running an automation or sending reminders.

The branch common pack also seeds a deterministic redistribution scenario in
`botserver/crates/botsampledata/src/fixtures/tasks.rs` (#4311, #4532):
**Sample six-hour task with two hours logged** (4h remaining, `skill:safety`,
overdue by three days) assigned to the sample actor, plus four directory
candidates: `Sample Backup Five` (5h weekly capacity, `safety`),
`Sample Backup Three` (3h, `safety`), `Sample On Leave` (approved leave
covering today) and `Sample Unskilled` (`design` only). The sample actor is
linked to Time Clock's first synthetic employee (`employee-link-1`) by the
`bottimeclock` fixture, so starting/switching/stopping task allocation in the
inspector works live. The task is recorded in `tasks`, people/skills/leave
rows in `people*` tables, and every row is idempotent and branch-scoped.

## Reviewing AutoTasks

The summary counts all runs for the selected bot in the active branch.
The list shows the latest 100. A session without a verified branch needs
a single active branch in its organization. Without a selected bot, Tasks
uses the session bot or the branch default.

Organization owners and admins, and administrators with membership in the
organization, can approve a waiting run with a current pending approval.
Approval moves it to Ready. Cancel marks an active run as cancelled and
closes pending approvals and decisions. Cancellation does not undo work
already performed. Refresh the list if another reviewer changed the run.
