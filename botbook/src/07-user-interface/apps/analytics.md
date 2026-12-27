# Analytics 🟡 PREVIEW - Dashboards

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/analytics-flow.svg" alt="Analytics pipeline flow" width="960" height="524"></div></figure>

> **Business intelligence and operational visibility for the workspace**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/analytics-screen.svg" alt="Analytics Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Analytics is the suite's reporting surface for workspace activity, document
usage and platform operations. The app ships three top-level tabs: **Product**,
**Operations** and **Documents** (`botui/ui/suite/analytics/analytics.html`).
The Product tab opens with the workspace's **Executive dashboard**, followed by
the product charts, the AI Analytics assistant, and **Business reports**.

All user-facing labels use the suite i18n catalogs; the analytics keys live in
`botlib/locales/<locale>/analytics.ftl` (all ten locales).

---

## Executive dashboard and widgets

Opening Product calls `GET /api/analytics/executive`
(`botserver/crates/botanalytics/src/executive/`). The handler resolves the
caller's workspace branch from verified credentials and looks for a dashboard
named `Executive Overview` in `dashboards`, scoped to that branch.

If the workspace has no executive dashboard yet, the first open inserts one
deterministically, keyed by branch (`sample_row_id(branch, "analytics",
"dashboard-executive")`). If that dashboard has no widgets, five deterministic
default widgets are inserted into `dashboard_widgets` with
`ON CONFLICT (id) DO NOTHING`. Existing dashboards, edits and non-empty widget
lists are left untouched, so repeated opens are idempotent and tenant/branch
scoped.

Each widget is stored in `dashboard_widgets` with:

- `widget_type` (`kpi`, `line_chart`, `bar_chart`, `area_chart`, `table`);
- a `data_query` JSON object whose `table` is the metric key and whose
  `filters` array carries `{"field":"period","operator":"equals","value":...}`;
- layout coordinates (`position_x`, `position_y`, `width`, `height`).

The Executive view returns each widget with its computed value for the selected
period. Metrics are whitelisted in
`botserver/crates/botanalytics/src/executive/metrics.rs`:

| Metric key | Value | Scope |
|---|---|---|
| `messages` | Messages sent in the period | Caller's branch via `user_sessions` |
| `active_sessions` | Distinct sessions with messages | Caller's branch via `user_sessions` |
| `response_time` | Average assistant processing time (ms) | Caller's branch via `user_sessions` |
| `conversations` | Distinct user sessions with user turns | Caller's branch via `user_sessions` |
| `llm_tokens` | Sum of message token counts | Caller's branch via `user_sessions` |
| `ops_requests` | Request counter total | `ops_request_metrics` |
| `ops_error_rate` | Share of 5xx requests (%) | `ops_request_metrics` |

Supported periods are `1h`, `6h`, `24h`, `7d`, `30d` and `90d`. The dashboard
toolbar **Dashboard period** selector overrides the per-widget period; leaving
it on **Widget periods** uses each widget's saved period.

### Create and edit a widget

The Executive section exposes **Add widget** and per-widget **Edit** controls.
The form edits title, widget type (create only), metric and period. Changes are
saved through the shared dashboards API:

- create: `POST /api/dashboards/:id/widgets` with `widget_type`, `title`,
  `position`, `config` and `data_query`;
- edit: `PUT /api/dashboards/:id/widgets/:widget_id` with `title` and
  `data_query`.

The request sends the CSRF double-submit header from the `csrf_token` cookie
and uses `credentials: "same-origin"`. After a save the view reloads
`/api/analytics/executive` so shown values match the stored query. Editing
does not change a widget's type through the update endpoint; the type selector
is disabled for existing widgets. Widgets cannot be deleted from the Executive
view.

---

## Product charts

The Product tab keeps its lifestyle charts and supporting panels:

- **Messages Over Time** and **Response Time Distribution** panels use
  `/api/ui/analytics/timeseries/*` with the header period selector
  (`data-analytics-range`). Each panel keeps its selected period on manual or
  timer refresh, shows the last successful period, keeps stale data on a failed
  refresh and exposes Retry (`botui/ui/suite/analytics/analytics-periods.js`).
- **Brush and drill-down:** the timeseries payload embeds an inert JSON series
  (`botserver/crates/botanalytics/src/series_payload.rs`). Dragging or keyboard
  selection in the chart cross-filters the table and CSV export. Table view
  requests `GET /api/ui/analytics/drilldown` for records in the UTC window
  (31 days or less shows individual records). Message text stays encrypted at
  rest and is not rendered in the drill-down.
- **Compare similar periods:** matches the same weekday/hour in the reporting
  time zone over earlier complete days and reports typical value, observed
  value, difference, change, excluded buckets and segment contributions. It
  reports insufficient history instead of synthesizing a typical value.
- **Sidebar and activity:** the metrics sidebar, recent activity and top
  queries load from `/api/ui/analytics/*` fragments.
- **AI Analytics assistant:** posts questions to `/api/ui/analytics/chat` and
  renders the returned answer, metrics and insight. It is a formula/API
  front-end, not an offline model.

The Operations, Documents and Product tabs are accessible from the top tablist
with arrow/Home/End keyboard navigation (`analytics-ops.js`,
`analytics-docs-06-controller.js`).

---

## Business reports

The **Business reports** section on Product loads
`/suite/analytics/partials/business-reports.html`, which embeds the XRM,
Billing and Support report cards. Those cards request HTML fragments from
`/api/reports/*` (`botserver/crates/botanalytics/src/reports/`):

- XRM pipeline, conversion, won/lost and forecast;
- Billing aging, monthly payments, recent payments, revenue and receipts;
- Support AI resolution rate, tickets by category, tickets by priority and
  average resolution time.

Report handlers resolve the workspace branch from the verified request
credentials (JWT claim, opaque session organization binding, or the
first-active-branch fallback for desktop-local/super-admin callers); legacy
callers with no tenant resolve to the nil branch and see no rows. Empty
workspaces show the cards' empty states; no numbers are synthesized.

---

## Operations metrics

The **Operations** tab renders the operational console
(`botui/ui/suite/analytics/analytics-ops-templates.js`,
`analytics-ops.js`). It has its own window selector (last hour through last 7
days), refresh control, 60-second timer while visible, and one panel per
signal:

| Panel | Endpoint | Source |
|---|---|---|
| SLO burn / error budgets | `/api/ui/analytics/ops/slo` | `ops_request_metrics`, `llm_metrics`, `ops/slo.yaml` |
| Traffic | `/api/ui/analytics/ops/traffic` | `message_history`, `ops_request_metrics`, `bots`, `ops_deploy_markers` |
| Endpoint classes | `/api/ui/analytics/ops/endpoints` | `ops_request_metrics` |
| Queues | `/api/ui/analytics/ops/queue` | `agent_runs`, `handoff_queue`, `email_offline_queue`, `subagent_runs` |
| LLM cost & tokens | `/api/ui/analytics/ops/cost` | `llm_metrics`, `llm_budget` |
| Runbooks | static links | `botbook/src/10-configuration-deployment/operations/` |

Every cell is measured or an explicit empty/no-data state. Switching away from
Operations stops its timer; each open Analytics window owns its own controller
and request generation guard.

---

## Documents tab

The Documents tab groups office analytics into adoption, process, risk and
compliance, and content/storage areas
(`analytics-docs-0*.js`). It uses the shared date-range selector and requests
`/api/analytics/documents/summary`; aggregates only, with small values
suppressed before rendering and in CSV export. When the aggregation API returns
no response the tab shows its no-data state instead of synthesizing figures.

---

## Permissions and transport

- The analytics JSON/HTML endpoints (`/api/analytics/**`,
  `/api/ui/analytics/**`) are admin/moderator routes in the shared RBAC table.
- Widget writes use `/api/dashboards/**`, whose shared RBAC rules allow
  authenticated users and whose handlers enforce caller branch scope.
- Browser requests use `credentials: "same-origin"` with the CSRF double-submit
  cookie/header for state-changing calls.
- The app loads htmx, security bootstrap and htmx auth itself when opened
  directly without the desktop shell (`analytics-bootstrap.js`).

---

## Current limitations

| Capability | Status |
|---|---|
| Executive dashboard + default widget seed + per-widget period | Implemented |
| Add/edit widget title, metric and period | Implemented (type fixed after creation) |
| Business reports XRM/Billing/Support fragments | Implemented |
| Operations SLO/traffic/endpoint/queue/cost panels | Implemented |
| PDF/Excel/PowerPoint export, email delivery and scheduled reports | Not implemented in the app |
| Dashboard sharing UI, data-source connection UI and conversational query execution UI | Not implemented in the Analytics app |
| BASIC `GET METRIC` / `GENERATE REPORT` / `ADD WIDGET` keywords | Not implemented |

---

## See Also

- [Research App](./research.md) - Deep dive into data questions
- [Paper App](./paper.md) - Create reports from insights
- [How To: Monitor Your Bot](../how-to/monitor-sessions.md)
- [Talk to Data Template](../../02-architecture-packages/templates.md)
