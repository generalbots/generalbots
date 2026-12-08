# Monitoring API 🟡 BETA

> **The HTTP contract behind the Monitoring app.** `botmonitoring` exposes one
> shell of health, resource, log and alert routes plus a small JSON alert
> surface. The route list is generated from the router —
> [API / monitoring](./generated/api-monitoring.md) — and this page explains
> which answers are HTML, which are JSON, and where the numbers actually come
> from.

Almost every `/api/monitoring/*` route answers an **HTML fragment**, not JSON.
The earlier version of this page documented a JSON monitoring service: a
`/api/monitoring/health` object with `components[]`, `/api/monitoring/metrics`
with p50/p90/p95/p99 latency, `/api/monitoring/logs` with an `entries[]`
envelope, `/api/monitoring/alerts/rules` CRUD, and `?format=prometheus` on the
monitoring metrics. The health, resource, log and metric routes are fragments;
the Prometheus exposition lives on `/api/metrics` and `/metrics`, in a different
module (`botcore::shared::analytics`).

## Mount and feature

| Item | Value | Source |
|---|---|---|
| Cargo feature | `monitoring` (in `all-apps`, on by default; gates `sysinfo`) | `botserver/Cargo.toml:134,292` |
| Router merge | `merge_governance` under `#[cfg(feature = "monitoring")]` | `botserver/src/main_module/routes/feature_merge_platform/governance.rs:36-190` |
| Crate | `botserver/crates/botmonitoring/` | — |

`MonitoringAppState` supplies the session count (`user_sessions` with no or a
future `expires_at`), the DB probe, the dependency probes and the shared
`MetricsCollector`. A background task seeds the default alert rules and starts
collection at boot (`governance.rs:167-174`). Ten of the routes are built from
`MonitoringUrls` const methods, which the generated page does not list; it lists
the literal paths only.

Dependency probes in `MonitoringAppState::dependencies` run against PostgreSQL,
Valkey, OtterIO and the LLM host, each with a 750 ms TCP timeout, and are only
reachable through the `health/dependencies` fragment (`governance.rs:78-164`).

## Authentication

`GET /api/monitoring/**` in the RBAC registry requires `Admin` or `SuperAdmin`
(`botserver/crates/botsecurity-auth/src/rbac_middleware/routes_admin.rs:65-66`).
There is **no anonymous** monitoring route: the public health checks are
`GET /health` and `GET /api/health`, which answer a liveness body
(`{"status","service","version","tls"}` plus `database` on `/api/health`) and
never the dependency probes — `?deep=1` is downgraded
(`src/main_module/health.rs:112-170`, `routes/api_setup.rs:20-32`). The
dependency map itself is the authenticated `GET /api/ready` (unprefixed alias
`GET /ready`), which is also the only surface that carries build metadata and
admission telemetry; it is mounted under `/api` because a public host proxies
only `/api/*` and `/ws` to botserver.

`/ws/logs` is explicitly denied in the public list so it cannot ride the public
`/ws/:bot_name` pattern (`botsecurity-auth/src/auth_api/public_routes.rs:214`).

## Route inventory

`botmonitoring/src/lib.rs:115-180` mounts 63 routes: 54 HTML fragments, 8 JSON
handlers on 6 paths, and the WebSocket. The **Answer** column is the decisive
fact.

| Route | Answer |
|---|---|
| `GET /api/monitoring/dashboard` | HTML: CPU/memory/session/uptime cards, self-refreshing every 10 s |
| `GET /api/monitoring/services` | HTML table: PostgreSQL, Redis, OtterIO, LLM Server |
| `GET /api/monitoring/resources` | HTML: disk table + network table |
| `GET /api/monitoring/logs` | HTML shell (see “Log stream” below) |
| `GET /api/monitoring/llm` | HTML cards that poll `/llm/*` |
| `GET /api/monitoring/health` | HTML `<div class="health-status">` |
| `GET /api/monitoring/timestamp` | HTML timestamp |
| `GET /api/monitoring/bots` | HTML bot list |
| `GET /api/monitoring/services/status` | HTML status badges |
| `GET /api/monitoring/resources/bars` | HTML usage bars |
| `GET /api/monitoring/activity/latest` | HTML activity list |
| `GET /api/monitoring/metric/sessions` · `messages` · `response_time` | HTML stat cards |
| `GET /api/monitoring/trend/sessions` · `rate/messages` | HTML (inline SVG) |
| `GET /api/monitoring/sessions` · `messages` | HTML panels |
| `GET /api/monitoring/health/status` · `overview` · `uptime` · `uptime-percent` · `last-incident` · `response-time` · `checks` · `dependencies` · `uptime-history` · `incidents` | HTML cards and tables |
| `GET /api/monitoring/system/status` | HTML status block |
| `GET /api/monitoring/metrics` | **HTML metric table** — not the Prometheus export |
| `GET /api/monitoring/metrics/last-sync` | HTML |
| `GET /api/monitoring/logs/services` | HTML |
| `GET /api/monitoring/resources/{cpu,memory,disk,network}` | HTML cards |
| `GET /api/monitoring/resources/disk/partitions` · `network/interfaces` · `processes?sort=` · `system` | HTML tables |
| `GET /api/monitoring/charts/{cpu,memory}` | inline SVG |
| `GET /api/monitoring/alerts` | **JSON** `Alert[]` (active alerts only) |
| `GET /api/monitoring/alerts/:id` | **JSON** `Alert`, or 404 |
| `POST /api/monitoring/alerts/:id/acknowledge` | status code only |
| `POST /api/monitoring/alerts/:id/silence?duration=` | status code only |
| `POST /api/monitoring/alerts/acknowledge-all` | status code only |
| `GET /api/monitoring/alerts/rules` | **JSON** `AlertRule[]` |
| `GET /api/monitoring/alerts/rules/:id` | **JSON** `AlertRule`, or 404 |
| `PATCH /api/monitoring/alerts/rules/:id` | status code only |
| `DELETE /api/monitoring/alerts/rules/:id` | status code only |
| `GET /api/monitoring/alerts/count` · `summary` · `active` · `history` | HTML panels |
| `GET /api/monitoring/alerts/history/export?range=` | **JSON** `Alert[]` (range ignored) |
| `GET /api/monitoring/export?range=` | **JSON** (see below) |
| `GET /api/monitoring/quick/{cpu,memory,disk,network,requests}` | HTML |
| `GET /ws/logs` | WebSocket log stream |

All fragments are produced with `Html(format!(…))` in `handlers.rs`,
`panels.rs`, `health_panel.rs`, `metrics_panel.rs`, `resources_panel.rs`,
`alerts_panel.rs` and `quick.rs`; the JSON answers are in `alert_routes.rs`.

`*_panel.rs` fragments are HTMX partials: they render a card whose `hx-get`
points at its own URL, so the browser polls them. Only the 7 routes above
(answer **JSON**) return data; the rest are markup the app swaps into
`#monitoring-content`.

### Log stream

`GET /api/monitoring/logs` returns a shell whose container polls
`/api/monitoring/logs/stream` every 2 s (`handlers.rs:260-269`) — **that route is
not registered**. The only stream is the WebSocket `GET /ws/logs`
(`botmonitoring/src/log_stream.rs:34`), authenticated. The suite app opens
`/ws/logs`; the stale `hx-get` is dead.

## Alert model

`botmonitoring/src/real_time/mod.rs:81-97`.

| Field | Type |
|---|---|
| `id`, `rule_id` | UUID |
| `rule_name`, `metric_name`, `message` | string |
| `severity` | `Info` \| `Warning` \| `Error` \| `Critical` |
| `status` | `Firing` \| `Resolved` \| `Acknowledged` \| `Silenced` |
| `metric_value`, `threshold` | number |
| `labels`, `annotations` | string map |
| `started_at`, `resolved_at`, `acknowledged_at` | timestamp |
| `acknowledged_by` | string? |

`AlertRule` (`:53-66`): `id`, `name`, `description`, `metric_name`,
`condition` (enum: `GreaterThan`, `LessThan`, `Equals`, `NotEquals`,
`GreaterThanOrEqual`, `LessThanOrEqual`, `AbsentFor`, `RateOfChange`),
`severity`, `duration_seconds`, `labels`, `annotations`, `enabled`,
`created_at`, `updated_at`.

`GET /alerts` returns `collector.get_active_alerts()` — resolved and
acknowledged alerts are not in the list. `GET /alerts/:id` searches the last 500
recent alerts, so an older alert answers 404 even though it exists.

### Rule update

`PATCH /api/monitoring/alerts/rules/:id` body (`alert_routes.rs:23-31`):

| Field | Effect |
|---|---|
| `name`, `description`, `metric_name` | replaced |
| `enabled` | replaced |
| `threshold` | replaces `condition` with `GreaterThan(threshold)` — the operator is lost |
| `severity` | `critical` → Critical, `error` → Error, `warning` → Warning, anything else → Info |

The modified rule is stored in the in-memory collector
(`replace_alert_rule`); there is no database write, so a restart loses it.

### Acknowledge, silence, export

| Route | Behaviour |
|---|---|
| `POST …/acknowledge` | marks `Acknowledged` by `"admin"`; 404 if absent |
| `POST …/silence?duration=` | marks `Acknowledged` by `"silenced"`; `duration` is parsed and ignored |
| `POST …/acknowledge-all` | acknowledges every active alert, answers 200 |
| `GET /alerts/history/export?range=` | the last 500 alerts; `range` ignored |
| `GET /export?range=` | `{exported_at, range, health{status,cpu_usage_percent,memory_usage_percent,disk_usage_percent,uptime_seconds}, metrics[{name,value,updated_at}], alerts[]}` |

`export` is the only route that returns the health numbers as data; the
`health/*` fragments format the same `SystemHealth` fields into HTML.

## Analytics and Prometheus — a different family

The suite app also reads `/api/ui/analytics/*`; the JSON underneath is
`botcore::shared::analytics` (`crates/botcore/src/shared/analytics/endpoints.rs:
142-159`):

| Route | Answer |
|---|---|
| `GET /api/analytics/dashboard` | `DashboardData`: `total_users`, `active_users`, `total_messages`, `total_sessions`, `storage_used_gb`, `api_calls_per_minute`, `error_rate`, `response_time_p95`, `charts[{title,chart_type,labels,datasets[]}]` |
| `GET /api/analytics/metric?name=&aggregation=&window_minutes=` | `{metric,value,timestamp}` or `{error:"Metric not found",metric}` |
| `GET /api/activity/recent` | **hard-coded demo array** (four example documents) — `activity.rs:4-45` |
| `GET /api/metrics` | Prometheus text (`text/plain; version=0.0.4`) |
| `GET /metrics` | same handler, canonical scrape path (#2459) |

`aggregation` accepts `p50`, `p95`, `p99`, `rate` (with `window_minutes`,
default 1) and `sum`/anything else/absent, which returns the stored aggregate.
There is no `period`, `granularity` or time-series response: the metric endpoint
answers one scalar.

`export_metrics` writes one `# HELP`/`# TYPE` pair per metric family, then
`name{labels} value timestamp_ms` — with a millisecond epoch timestamp, unlike a
textbook Prometheus exposition (`endpoints.rs:84-140`). Metric names come from
whatever the server records; `describe_metric` knows the `office_*` and
`http_request_duration_ms_*` families. There is no route that lists metric
definitions.

The analytics routes are not `/api/monitoring/*`, and the RBAC registry grants
`GET /api/analytics/**` to Admin, SuperAdmin and Moderator
(`routes_admin.rs:60-63`).

## Governance routes

`botmonitoring/src/governance.rs:259-265`:

| Route | Answer |
|---|---|
| `GET /api/governance/dashboard` | HTML |
| `GET /api/governance/metrics` | HTML |
| `GET /api/governance/incidents` | HTML |
| `POST /api/governance/sessions/kill` | admin-only stub |

## Errors

Fragments never signal failure: a swallowed SQL or `sysinfo` error renders an
empty card or `0`, and the page keeps polling. JSON routes:

| Situation | Status |
|---|---|
| Alert or rule found | 200 JSON |
| Unknown alert/rule id | 404, empty body (`StatusCode` return) |
| Acknowledge/silence unknown id | 404 |
| `PATCH` with a body that is not valid JSON | 400 from the extractor |
| Collector or DB unavailable | 200 with the fallback values |

## Not present

| Claimed by the earlier page | Reality |
|---|---|
| `GET /api/monitoring/health` JSON with `status`, `uptime_seconds`, `components[]` | HTML fragment; no JSON health on this path |
| Public `/api/monitoring/health` | authenticated; `/health` and `/api/health` are the public liveness routes |
| `GET /api/monitoring/metrics` with percentiles, per-second rates, memory totals | HTML metric table; percentiles live on `/api/analytics/metric` |
| `GET /api/monitoring/metrics?format=prometheus` | no such parameter; `/api/metrics` and `/metrics` return Prometheus text |
| `GET /api/monitoring/logs` with `entries[]`, `level`/`search`/`since` filters, `has_more` | HTML shell; the log stream is the authenticated WebSocket `/ws/logs` |
| `GET /api/analytics/dashboard?period=7d` with users/conversations/messages/tools/top_bots | fixed `DashboardData` totals and charts; no `period` |
| `GET /api/analytics/metric` time series with `granularity`, `summary`, `peak_at` | one scalar per request |
| `GET /api/metrics` listing metric names, types, labels | that path exports Prometheus text |
| `GET /api/activity/recent` with `limit`/`type` filters | hard-coded demo array, no parameters |
| Alert `id`/`rule_id` strings like `"uuid"` with `metric_value`, `threshold` | UUIDs, but the real statuses are `Firing/Resolved/Acknowledged/Silenced`, severity `Info/Warning/Error/Critical` |
| Alert rules CRUD with persistence | in-memory collector; lost on restart |
| `POST …/silence?duration=3600` honouring the duration | parsed, ignored |
| `GET …/alerts/history/export?range=24h` filtering by range | last 500 alerts; range ignored |
| `503 Service Unavailable` from monitoring routes | fragments never fail; JSON routes answer 200/404/400 |

## Related

- [API / monitoring](./generated/api-monitoring.md) — generated literal-path table
- [API / analytics](./generated/api-analytics.md) — the analytics endpoints behind the suite app
- [Monitoring app](../07-user-interface/apps/monitoring.md) — screens and polling behaviour
- [Dashboards API](./dashboards-api.md) — stored dashboards and widgets
- [Compliance API](./compliance-api.md) — audit trails for operational events
