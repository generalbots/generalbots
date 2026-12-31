# Goals 🟢 AVAILABLE - OKR Management

> **Objectives & Key Results that run themselves: import, live metrics, alerts
> and AutoTasks on the org's own stack**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/goals-screen.svg" alt="Goals Interface Screen" width="960" height="600"></div></figure>

---


A linked private objective stays private. The link picker checks your access
each time it loads and displays the current title. If you lose access or the
objective is deleted, the picker hides the link and its saved title.

## Overview

Goals is the OKR module in General Bots Suite. It stores objectives, key
results and check-ins in PostgreSQL, exposes a REST API, and renders the
dashboard, tree, list, templates, activity and Runs views. The module also
executes work: an AutoTask is a BASIC program in the bot's git-owned
`.gbdialog`, and a goal run executes it on a cron and writes a check-in with
`source=auto`.

The app is no longer a tracker-only preview. Import, metric sources, alerts,
grading, archive/restore, periods, hierarchy, templates, AI suggestions,
cross-app links and the run engine are implemented; the status column below
names the remaining UI limits honestly.

### Sample workspace

The sample tenant ships the clothing-retailer launch pack with its unit tree,
aligned objectives, measurable key results and template, plus a deterministic
MVP fixture: check-in history for every key result, comments on an objective and
a key result, task and project links, and one off-track overdue key result that
the Weekly review surfaces. The fixture is scoped to the sample organization and
branch; rerunning the seed keeps the same rows instead of duplicating them.

---

## Features

### Objectives

| Capability | Status | Notes |
|---|---|---|
| Create objective | Available | Title, description, owner, period, dates, visibility, level, weight and tags from the form or `POST /api/goals/objectives`. |
| Edit and delete objective | Available | `PUT`/`DELETE /api/goals/objectives/:id`. |
| Archive and restore | Available | `POST …/archive` and `POST …/restore`; archived objectives are hidden from the active views and read-only. |
| Period presets | Available | `q1-<year>` … `q4-<year>`, `h1`/`h2`, `annual` and registered custom periods. |
| Custom and rolling periods | Available | `POST/PUT /api/goals/periods` defines a range or rolling rule; `/roll` carries an objective into the next period with a dry-run report. |
| Hierarchy | Available | Company → department → team → individual objectives, with `okr_org_units` and membership; `/api/goals/alignment/by-level` reads the forest per level. |
| Assign owner | Available | Owner is selected from the deployment's `users`; an empty selection defaults to the caller. |
| Filtered reads | Available | Period, level, status and owner compose into one `GET /api/goals/objectives` request; **All periods** clears the period. Only the latest selection updates the sidebar, dashboard cards, list table and detail panel — a slower earlier response is discarded. A detail selection that is no longer in the filtered list is closed. A failed read explains itself in all three surfaces and offers **Retry** with the same filters. The search box filters what is already loaded and issues no request. |

### Key Results

| Capability | Status | Notes |
|---|---|---|
| Add key result | Available | Title, metric type, start/target, unit, weight and due date; `POST /api/goals/objectives/:id/key-results`. |
| Check in | Available | The modal reads `GET /api/goals/key-results/:id/check-in` and posts the value; human check-ins keep `source=manual`. |
| Check-in history | Available | `GET /api/goals/key-results/:id/history` plus the recent-check-ins panel. |
| Live metric source | Available | A read-only SQL source (`PUT …/source`, `POST …/refresh`) updates `current_value`; the source and an AutoTask are mutually exclusive per key result. |
| Grade results (0–1) | Available | `GET/PUT /api/goals/objectives/:id/grade`, `GET /api/goals/key-results/:id/grade`; pace-derived suggestion with a validated manual override. |
| Scoring lifecycle | Available | Objective and key-result statuses are derived from pace and values, not only stored strings. |
| Link key result to objective | Available | Key results are created under the objective route and stay branch-scoped. |

### Approved commitments

A key result's **Commitment** panel freezes the baseline, target, unit,
measurement method, direction, tolerance, weight, deadline, owner, evidence
source and linked project revision when approved, storing the approver and
effective time. It shows a compact **Original / Approved / Current** comparison.
For an approved result, changing any definition field requires a proposed
revision with reason and evidence; the preview shows the grade under both
definitions, affected parent rollup, due dates, milestone links and reporting
impact. A pending or rejected revision never moves the score. Approved edits
update the revision history and Weekly Review as separate target-change events,
keep check-ins attached to the measurement revision that scored them, and
preserve historical reports, pinned grades and manual overrides. Reason and
evidence are shown only to permitted viewers, and archived goals stay read-only.

### Alignment

| Capability | Status | Notes |
|---|---|---|
| Parent objective | Available | Set on create/update; cycles are refused. |
| Alignment tree | Available | `GET /api/goals/alignment` returns the full forest with children and weighted rollup. |
| Weighted rollup | Available | Child progress rolls into the parent by `weight`; the tree view renders it. |
| Company / department / team / individual levels | Available | Backed by `okr_org_units` and unit membership; unit-scoped RBAC uses the subtree rule. |

### Dashboard and Runs

| Capability | Status | Notes |
|---|---|---|
| Objective counters | Available | Total, active, at-risk and completed counts. |
| Average progress and pace | Available | Dashboard reports pace-derived status, not only manual labels. |
| Goal runs | Available | A real run executes a repository program or a metric source, writes `source=auto` check-ins, supports `interval` or `cron`, pause/resume/stop/tick and a database-backed checkpoint ledger. |
| Autopilot badges | Available | ✋ manual, ⚡ running, ⏸ paused, ⚠ failing, ✓ completed across Goals surfaces. |
| Conversational AutoTask authoring | Available | `goals.authorize_automation` drafts a BASIC program; the consent card shows the code and Approve binds the run. The Runs tab offers the same pipeline as a wizard. |
| AI suggestions | Available | `POST /api/goals/ai/suggest` asks the configured model and returns a draft with provenance; the sidebar button renders the typed JSON draft and typed refusals, falling back to manual objective creation. |
| Templates | Available | `GET/POST /api/goals/templates`, edit/delete on the row, `POST …/apply` copies the skeleton into a period. |
| Comments and activity feed | Available | `okr_comments` and `okr_activity_log` back `GET/POST /api/goals/comments` and `GET /api/goals/activity`. |
| Import and export | Available | `POST /api/goals/import` (dry-run default, idempotent, `undo_token`), `POST /api/goals/import/undo`, `GET /api/goals/export` (JSON round-trip or flat CSV). |
| Alerts and reminders | Available | `GET/PUT /api/goals/alert-rules`, `POST /api/goals/alerts/evaluate`, `GET /api/goals/alerts`, ack and a weekly digest. |
| Cross-app goal links | Available | The goal picker stores `entity_links` rows from CRM contacts, deals, tickets, tasks, mail, calendar, docs, sheets, projects and Retail/POS products; the Related panel reads the same rows. |
| Keyboard shortcuts and accessibility | Available | Arrow/Home/End tab navigation, roving focus, list navigation, live regions and focus traps in modals. |

---

### Weekly review

The **Weekly review** tab answers what needs an owner this week in one list:
overdue check-ins, off-track key results, outcomes waiting for review and
failed automations. Each row shows the baseline, current value, target, trend,
last evidence date and the next action. Filters narrow the list by period,
owner and team, and survive opening a check-in, saving it and returning. Rows
are keyboard reachable (arrow keys move, Enter opens the primary action).
A key result with no evidence reads **No data**, which is different from a
measured zero.

### AutoTask outcomes

A key result row has an **Outcome** button beside **Check in**. It opens the
bound task, the last and next run, the ledger evidence, the responsible owner
and, when a checkpoint measured a value, the proposed check-in. **Apply as
check-in** persists it with the run/slot marker; **Reverse** restores the
previous value with a new audited row. A run only updates the key result
automatically when the consent card granted that measurement policy; otherwise
the owner reviews every measured change.

### Growth plan

**Plan from a goal** turns a growth request such as “aumente o faturamento em 30%”
or “increase revenue by 30%” into one editable cross-department draft in the
**Growth plan** view. The preview shows the interpreted metric, relative change,
comparison and target periods, organizational scope, provisional baseline when
absent, unresolved inputs, department contributions, initiatives and work items.
It is editable and preview-only: approval and publication are separate actions,
so opening or saving the draft creates no objectives, projects, assignments,
messages or active AutoTasks. The same draft accepts detail refinements such as
“detalhe apenas Marketing” and cancellation by `plan_id`; read-only questions
such as “quanto faturamos?” use the revenue query and write nothing. The
selected draft, revision, period, branch and unit survive reloads and app
switches through the Goals deep link (`tab=growth-plan&plan_id=…`).

The **Review** view is backed by `POST /api/goals/growth-plan/:draft_id/review`
(a recomputed preview that writes nothing), with separate `/approve`,
`/publish`, `/reject` and `/cancel` actions. Approval binds the current revision,
plan hash, diff hash and financial source revision to the approver. Editing,
changing scope or source revision, branch rejection, cancellation, or changed
role, membership, dates or availability invalidates that approval; publish
revalidates all of them before writing. Subset selection and branch rejection
are applied and financial gaps recomputed before approval validation; if the
scope change alters the plan graph, publish returns
`plan_changed_during_publish` and requires a recomputed revision with fresh
approval. Starting a publication requires explicit publish consent; resuming an
incomplete record does not require it again. Notification-send
authorization (`notification_send_consent`) is a separate checkbox from
`autotask_consent` and `outreach_consent`, and the notification preview never
sends (`notifications_sent` stays `0`).

Publication is idempotent per draft revision and sorted subset. Repeating a
request for a `complete` or `partial` publication returns the stored record
without creating new live records; retrying or resuming an `incomplete`
publication skips created, reused and skipped items and runs only the missing
work. A publication reports `complete`, `partial` (all items done but
contribution gaps or over-allocation remain) or `incomplete` (failed or pending
items, shown in the review with their app and error, with a resumable action).
The review offers **Retry publish (idempotent)**, **Resume missing work** and
**Cancel plan**, validates recipient UUIDs and keeps failed items visible.
Project records are merged idempotently into the Project app's durable
`project_snapshots.payload` under an advisory lock: stable project and task ids
already present are kept untouched, only missing ids are appended, and the
snapshot revision increments only when something was added. Cancellation keeps
existing live records and prevents further publication.

#### Allocate incremental revenue

Open **Goals → Growth plan** to turn a revenue goal into a draft. Enter a period, currency and baseline. For example, a 30% increase on BRL 10 million means a BRL 13 million target and BRL 3 million of incremental revenue.

Review the department tree beside the contributions. A repeated team name has a badge with its slug or ID. Check the manager and the attribution rule for each contribution. Missing managers need an accountable owner. A reuse badge identifies an existing objective proposed for the same period and unit.

Changing an amount shows an **unsaved allocation** above the table. Only incremental revenue closes the gap. Selecting a shared Sales and Marketing initiative keeps the pipeline indicator visible while counting only the Sales contribution as revenue. Pipeline, bookings, avoided losses and completed work are separate indicators. Sales of BRL 1.5 million, expansion of BRL 900,000 and pricing of BRL 300,000 leave BRL 300,000 uncovered. Increasing pipeline alone leaves that gap unchanged.

Choose **Save changes** to record an edit and review the server’s duplicate coverage, gap and over-allocation checks. Save before refining a draft. Approval and publication are separate actions. A preview does not create live OKRs, assign work or send messages.

If no authorized units appear, check the organization and membership with the workspace administrator. A read-only view does not allow edits, approval or publication.

#### Confirm a revenue baseline

Enter the amount and currency, then expand **Manual baseline**. Choose net invoiced revenue, recognized revenue or collected cash. Record the confirmer and report, the source revision and the local verification time. Select the same period last year for a comparable annual, half-year or quarterly target. Confirm only after checking the report. Leave confirmation unchecked for a provisional preview.

Check both date ranges, the branch filter and the treatment of returns, cancellations and taxes. A missing filter does not establish a branch-specific total. A BRL 10 million base with 30% growth gives a BRL 13 million target. The department split covers the BRL 3 million increase. An actual BRL 11.5 million over the same full period means 15% growth and 50% of that increase achieved.

Company editors can confirm a manual source on the draft and choose **Save changes**. Saving keeps the existing entity and branch filters. For the same metric it also preserves the treatment of returns, cancellations and taxes. Refresh the verification time and review the resulting allocation and approval before publication. A partial-period comparison keeps the annual forecast separate.

Enter monetary values as decimals such as `10.000.000,00` or `10,000,000.00`. Use `30,0%` in the growth field. A percent sign in a money amount or inconsistent thousands grouping makes the value invalid.

To use a synced value, leave the amount blank and enter the **Synced key result ID**. Choose a company-wide currency metric shared with the organization for the same branch and comparison period. Goals reads the latest successful sync for the selected source. A failed sync or a change to the source configuration requires a fresh sync. Review the baseline again if its revision changes before publication.

#### Review and recover a growth plan

Open **Review** to check the calculation, department owners, missing capacity, costs and proposed changes in each app. Recompute the split after selecting a subset. Review its uncovered amount and dependent work before approving the new revision. Approval applies to that revision and its displayed changes.

When redistributing one department, Goals subtracts existing bookings and leave before allocating hours. Other departments keep their shares and any uncovered hours. For example, 40 weekly hours minus 32 booked hours and four hours of leave gives four hours for new work. A second person with six free hours brings capacity to ten. A 12-hour request leaves two hours in the manager queue. Filling the last available hour does not invalidate the allocation.

Regenerating initiatives uses the hours available before draft assignments. Two tasks for one person do not double the department’s capacity. Older drafts without this information need a fresh capacity calculation.

Previewing a notification sends nothing. Publication, notification delivery, outreach and executable automations have separate controls. If the publication response is lost, use **Retry publish** to check for the existing publication. Retry cannot start a new publication. If no publication was recorded, reload and review the current revision before explicitly authorizing it.

If you switch drafts while publishing, reopen the original draft to check its result. An incomplete publication lists failed items. Check a failed parent project before its dependent tasks. **Resume missing work** keeps successful records and their IDs. If a retry finds the project already saved under the same ID, it reports the project as reused and preserves later edits. Partial publication indicates limited coverage even when the selected items succeeded.

## Goals via chat

The command catalog exposes the module to the same agent used by Chat and
WhatsApp: `goals.okrs.list`, `goals.objective.create`,
`goals.key_result.check_in` and `goals.authorize_automation`. The last one is
the conversational AutoTask door: the model drafts the program, the answer
carries the consent card, and approval is the only write. Growth planning uses
typed commands: `goals.plan.draft` returns the scoped `draft_id`/revision and
opens the Growth plan view, while `goals.plan.revenue.query` answers read-only
revenue questions. Simple objective creation stays on `goals.objective.create`.

---

## API reference

| Endpoint | Method | Description |
|---|---|---|
| `/api/goals/objectives` | GET / POST | List and create objectives |
| `/api/goals/objectives/:id` | GET / PUT / DELETE | Read, update and delete one objective |
| `/api/goals/objectives/:id/archive` · `/restore` | POST | Reversible lifecycle |
| `/api/goals/objectives/:id/key-results` | GET / POST | List and create key results |
| `/api/goals/key-results/:id` | GET / PUT / DELETE | Read, update and delete a key result |
| `/api/goals/key-results/:id/check-in` | GET / POST | Check-in form and write |
| `/api/goals/key-results/:id/history` | GET | Check-in history |
| `/api/goals/key-results/:id/commitment` · `/approve` | GET / POST | Approved commitment comparison and initial freeze |
| `/api/goals/key-results/:id/commitment/revisions` · `/:revision/approve` · `/:revision/reject` | POST | Propose, preview, accept or reject a definition revision |
| `/api/goals/key-results/:id/source` · `/refresh` | PUT / DELETE / POST | Metric source lifecycle |
| `/api/goals/objectives/:id/grade` · `/api/goals/key-results/:id/grade` | GET / PUT | Grading |
| `/api/goals/dashboard` | GET | Dashboard payload |
| `/api/goals/alignment` · `/alignment/by-level` | GET | Alignment forest |
| `/api/goals/org-units` · `/:id` · `/:id/members` | GET / POST / PUT / DELETE | Unit registry and membership |
| `/api/goals/templates` · `/:id` · `/:id/apply` | GET / POST / PUT / DELETE | Template library |
| `/api/goals/periods` · `/:key` · `/:key/roll` | GET / POST / PUT | Period registry and rollover |
| `/api/goals/import` · `/import/undo` · `/export` | POST / GET | Import, undo, export |
| `/api/goals/comments` · `/api/goals/activity` | GET / POST | Collaboration and audit trail |
| `/api/goals/links` | GET / POST / DELETE | Goal picker links on suite activities |
| `/api/goals/alert-rules` · `/alerts` · `/alerts/evaluate` · `/digest` | GET / PUT / POST | Alerts and digest |
| `/api/goals/ai/suggest` | POST | Model-backed objective suggestion |
| `/api/goals/growth-plan/draft` | POST | Typed growth-plan draft, detail or cancel request |
| `/api/goals/growth-plan/:draft_id` | GET / PUT | Read or edit the editable growth-plan preview |
| `/api/goals/growth-plan/:draft_id/review` | POST | Recompute the review preview without writing |
| `/api/goals/growth-plan/:draft_id/approve` · `/publish` · `/reject` · `/cancel` | POST | Bind approval, publish idempotently, reject a branch or cancel the plan |
| `/api/goals/growth-plan/revenue/query` | GET | Read-only revenue query (writes nothing) |
| `/api/goals/runs` | GET / POST | List and start a run |
| `/api/goals/runs/:id` | GET | Run status |
| `/api/goals/runs/:id/checkpoints` | GET | Run ledger |
| `/api/goals/runs/:id/{tick,pause,resume,stop}` | POST | Run control |
| `/api/goals/runs/:id/schedule` | PATCH | Change the cadence while paused |
| `/api/goals/automation/draft` · `/approve` | POST | Conversational authoring |
| `/api/goals/review` | GET | Weekly review: overdue, off-track, pending outcomes, failed automations |
| `/api/goals/key-results/:id/autotask` | GET | Bound run, evidence, proposal, task and owner |
| `/api/goals/key-results/:id/autotask/apply` · `/reverse` | POST | Confirm or reverse a measured outcome |

---

## Related Pages

- [Tasks App](./tasks.md) — restock and human tasks opened by an AutoTask
- [Calendar App](./calendar.md) — schedule OKR review meetings
- [Goal Runs](../../13-ai-os/goal-runs.md) — execution model and checkpoint ledger
- [Clothing retailer launch pack](../../13-ai-os/clothing-retailer-launch-pack.md) — the vertical demo
- [Suite Manual](../suite-manual.md) — Full Suite overview
