# Goals 🟡 PREVIEW - OKR Management

> **Objectives & Key Results tracking, with a recurring run surface**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/goals-screen.svg" alt="Goals Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Goals is the OKR (Objectives & Key Results) module in General Bots Suite. It
stores objectives, key results and check-ins in PostgreSQL, exposes a REST API
and renders three views (dashboard, tree, list) plus a Runs view for checkpoint
runs. The app is **Preview**: several capabilities below are explicitly marked
Partial or Not implemented instead of being implied.

---

## Features

### Objectives

| Capability | Status | Notes |
|---|---|---|
| Create objective | Available | Title, description, owner, period, start/end dates and visibility from the form or `POST /api/goals/objectives`. |
| Edit and delete objective | Available | `PUT`/`DELETE /api/goals/objectives/:id`; delete is permanent, there is no recycle bin. |
| Period presets | Available | The form offers `q1-<year>` … `q4-<year>`, `h1`/`h2` and `annual`; the stored `period` is free text. |
| Assign owner | Available | Owner is selected from the deployment's `users` rows; an empty selection defaults to the caller. |
| Custom and rolling periods | Not implemented | The database accepts any period string, but no custom editor or rolling-period semantics exist. |
| Archive objective | Not implemented | There is no archive status or action; the only removal is delete. |

### Key Results

| Capability | Status | Notes |
|---|---|---|
| Add key result | Available | Prompt for title and target, then `POST /api/goals/objectives/:id/key-results`; start value defaults to zero. |
| Metric type and unit | Partial | `metric_type`, `unit`, `weight` and `due_date` exist in the schema and API; the UI prompt asks only for title and target. |
| Check in | Partial | `POST /api/goals/key-results/:id/check-in` writes a check-in and updates `current_value`; the UI check-in modal calls a `GET` on that POST-only route, so the modal does not open. |
| Check-in history | Available | `GET /api/goals/key-results/:id/history` plus the recent-check-ins panel. |
| Grade results (0–1) | Not implemented | `scoring_type` is stored as `linear` but never computed, displayed or used to score an objective. |
| Link key result to objective | Available | Key results carry `objective_id` and are created under the objective route. |

### Alignment

| Capability | Status | Notes |
|---|---|---|
| Parent objective | Partial | `okr_objectives.parent_id` is stored, but the create form has no parent field and no UI sets it. |
| Alignment tree | Partial | `GET /api/goals/alignment` loads root objectives only and returns every node with empty `children`; the Tree view therefore renders a flat list. |
| Weighted rollup | Not implemented | `weight` columns exist (`okr_objectives`, `okr_key_results`, `okr_alignments`), but nothing computes a weighted cascade. |
| Company objectives | Not implemented | There is no organisation-unit model; only owner, visibility and an unused parent pointer. |
| Department objectives | Not implemented | No department entity, membership or permission scope exists. |
| Team objectives | Not implemented | No team entity; objectives cannot be owned or filtered by team. |
| Individual goals | Not implemented | Any user can own an objective, but there is no individual-goal type, privacy model or manager review. |
| Alignment link table | Not implemented | `okr_alignments` is declared and migrated but has no readers or writers. |

### Dashboard and Runs

| Capability | Status | Notes |
|---|---|---|
| Objective counters | Available | Total, active, at-risk and completed counts are read from the `status` column. |
| Average progress | Partial | The percentage is the arithmetic mean of stored objective progress; check-ins do not recompute objective progress. |
| On track / at risk | Partial | These are manual `status` strings counted by the dashboard; there is no pace calculation and no status editor in the UI. |
| Goal runs | Partial | `POST /api/goals/runs` starts a timer that advances a value by a step (fixed or LLM-chosen); pause, resume, stop and tick exist. The run does not execute a bot program, so the progress is simulated. |
| AI suggestions | Partial | `POST /api/goals/ai/suggest` returns one hard-coded objective template; it does not call an LLM. |
| Templates | Partial | `GET /api/goals/templates` lists rows from `okr_templates`; there is no create, edit, apply or delete surface. |
| Comments and activity feed | Not implemented | `okr_comments` and `okr_activity_log` are declared and migrated but have no consumers. |
| Import and export | Not implemented | No CSV, JSON or Sheet import/export for objectives, key results or check-ins. |
| Alerts and reminders | Not implemented | No threshold alert, check-in reminder or digest is produced. |
| Cross-app goal links | Not implemented | Mail, Chat, CRM, Tickets, Tasks, Docs and Calendar cannot reference an objective; there is no entity-level hyperlink. |
| Keyboard shortcuts | Not implemented | No keyboard handler is registered in the Goals UI. |

---

## Goals via chat

The command catalog exposes the app to the same agent used by Chat and
WhatsApp, for example `goals.okrs.list`, `goals.objective.create` and
`goals.key_result.check_in`. Chat can create and read objectives; rich editing
still happens in the app.

---

## API reference

| Endpoint | Method | Description |
|---|---|---|
| `/api/goals/objectives` | GET / POST | List and create objectives |
| `/api/goals/objectives/:id` | GET / PUT / DELETE | Read, update and delete one objective |
| `/api/goals/objectives/:id/key-results` | GET / POST | List and create key results |
| `/api/goals/key-results/:id` | PUT / DELETE | Update and delete a key result |
| `/api/goals/key-results/:id/check-in` | POST | Write a check-in and set the current value |
| `/api/goals/key-results/:id/history` | GET | Check-in history |
| `/api/goals/dashboard` | GET | Dashboard payload |
| `/api/goals/alignment` | GET | Alignment roots (children are currently empty) |
| `/api/goals/templates` | GET | Template list |
| `/api/goals/ai/suggest` | POST | Static objective suggestions |
| `/api/goals/runs` | POST | Start a checkpoint run |
| `/api/goals/runs/:id/{tick,pause,resume,stop}` | POST | Control a checkpoint run |

---

## Related Pages

- [Tasks App](./tasks.md) — Execute tasks related to objectives
- [Calendar App](./calendar.md) — Schedule OKR review meetings
- [Suite Manual](../suite-manual.md) — Full Suite overview
