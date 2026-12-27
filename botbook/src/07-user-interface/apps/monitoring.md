# Monitoring 🟡 PREVIEW

> **System observability for one deployment**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/monitoring-screen.svg" alt="Monitoring app screen" width="960" height="600"></div></figure>

## Overview

Monitoring is the system-health app of the suite
(`botserver/src/apps/registry/entries_extra.rs`, id `monitoring`). The desktop
opens `/suite/monitoring/monitoring.html`; every panel is an `hx-get` against
`/api/monitoring/*`, so the app keeps no state of its own.

The shell is small: a title, view tabs, a live-updates pause button and a
"last updated" label that polls `/api/monitoring/timestamp` every 5 s. The view
tabs load one of the app fragments into `#monitoring-panel-body`:

| Tab | Fragment |
|---|---|
| Overview | `partials/01_live_view.html` (which then loads the grid partial) |
| Health | `health.html` |
| Resources | `resources.html` |
| Logs | `logs.html` |
| Alerts | `alerts.html` |
| Metrics | `metrics.html` |
| Services | `services.html` |

The body of the Overview tab is one of two partials.

## Live and grid view

| View | Partial | What it draws |
|---|---|---|
| Live | `partials/01_live_view.html` | The deployment as an SVG topology — services on both sides, botserver in the middle — with the session, message and response-time counters and a resource bar strip |
| Grid | `partials/02_grid_view.html` | The same data as panels: sessions, messages, resources, services with per-service status, and the bot list |

The toolbar button toggles the views; the app binds two keys
(`botui/ui/suite/monitoring/monitoring.js`):

| Key | Action |
|---|---|
| `R` | Refresh the current view |
| `V` | Toggle live and grid view |

## Live-view feeds

The live partial polls a single snapshot endpoint, so every tile in one drawing
comes from the same observation moment
(`botui/ui/suite/monitoring/live-telemetry.js`,
`botserver/crates/botmonitoring/src/live_snapshot.rs`):

| Endpoint | Refresh | Feeds |
|---|---|---|
| `/api/monitoring/live/snapshot` | 5 s | Sessions, messages, response time, CPU/memory/disk bars, service probes and the activity ticker |
| `/api/monitoring/live/tile/{id}` | on tile open and 5 s refresh while open | Current sample, reading history, status changes, SLO/cost/deploy markers, source trace and actions |
| `/api/monitoring/live/fixture` | on demand | Tenant/branch-scoped deterministic marker fixture |

Each tile carries its own provenance in that payload: `source`, `scope`,
`observed_at`, `age_seconds` and a `status` of `live`, `stale`, `unknown` or
`offline`. A missing sample stays "—"; it is never rendered as a zero. The
snapshot only counts as `live` when the four core tiles (sessions, CPU, memory,
disk) are inside the 90-second freshness window; otherwise the view is marked
stale or offline and keeps the last value visible.

The grid view uses the coarser panel endpoints: `/api/monitoring/sessions`,
`/messages`, `/resources`, `/services`, `/bots` and `/services/status`.

## Tile drilldown

Clicking (or pressing Enter/Space on) a tile or service node opens the panel in
`partials/01_live_view.html`. `live-drilldown.js` requests
`GET /api/monitoring/live/tile/{id}` and renders five sections:

| Section | Source |
|---|---|
| Summary | Counts per status and the min/max/average of the readings in the window |
| Readings | The last 180 timestamped readings (15-minute window); metric tiles merge the collector's data points, so their history does not depend on the browser being open |
| Status changes | Transitions between `live`, `stale`, `unknown` and `offline` with the moment each happened |
| Markers | SLO, cost and deploy markers for the tile: kind, value, target, detail, status (`ok`, `at-risk`, `breached`, `info`) and timestamp |
| Source trace | The current sample's source, scope, value, age, freshness-window classification and any probe error, each with a timestamp |

Markers come from a deterministic in-memory fixture scoped by the
`x-tenant-id` and `x-branch-id` headers (falling back to `default`), in
`botserver/crates/botmonitoring/src/fixture.rs`. The same scope always returns
the same marker ids and values, seeding twice does not duplicate entries, and a
different tenant or branch gets different markers. Every marker carries
`source: "monitoring fixture"` instead of pretending to be a live measurement;
the fixture covers the 12 rendered tiles and is also inspectable at
`GET /api/monitoring/live/fixture`.

The footer offers the actions the reading supports: retry a non-live tile, open
the service logs panel, or open diagnostics when a tile is unknown/offline. A
tile with no probe registered (Qdrant, Vault) still opens and states that no
probe backs it instead of returning an empty 404.

History is in memory only (`botmonitoring/src/tile_history.rs`): 180 readings
per tile over 15 minutes. Restarting botserver discards it, and the panel never
implies a longer retention.

## Panels

The same fragments are also served individually, which is what a dashboard or a
terminal client can embed:

| Fragment | Content |
|---|---|
| `/api/monitoring/dashboard` | CPU, memory, active sessions and uptime cards; refreshes every 10 s |
| `/api/monitoring/services` | Service status grid |
| `/api/monitoring/resources` | System resources overview |
| `/api/monitoring/logs` | Log list with a level filter and a Clear button |
| `/api/monitoring/metrics` | Table of collected metrics (name, type, value, category, updated) |

`/api/monitoring/llm` returns the LLM metrics view: total requests, cache hit
rate, average latency and total tokens.

Metrics are collected on a 60 s cycle; until the first cycle completes the
metrics table says so instead of rendering empty rows.

## Logs

`/api/monitoring/logs` renders the filter and the log container; the container
re-reads `/api/monitoring/logs/stream` every 2 s and appends, so the view tails
without a WebSocket. `/api/monitoring/logs/services` returns the per-service
variant.

## Health and alerts

Health is split into small fragments under `/api/monitoring/health/`: `status`,
`overview`, `checks`, `dependencies`, `uptime`, `uptime-percent`,
`uptime-history`, `response-time`, `last-incident` and `incidents`.
`/api/monitoring/system/status` is the one-line summary ("All Systems
Operational", "System Degraded", "System Unavailable") other surfaces poll.

Alerts are served under `/api/monitoring/alerts/`: `active`, `count`, `summary`
and `history`, plus `history/export`. An operator can acknowledge one alert
(`POST /api/monitoring/alerts/:id/acknowledge`), acknowledge all
(`/acknowledge-all`) or silence one (`/silence`). Rules are read with
`GET /api/monitoring/alerts/rules`, changed by id with `PATCH` and removed with
`DELETE`; the rules themselves live in the metrics collector's memory, and the
router registers no create route on the collection.

## API

The complete, code-derived list is
[API / monitoring](../../08-rest-api-tools/generated/api-monitoring.md). Note that
the generated page is built from the endpoint inventory and therefore shows the
inventory-listed routes; the live-view counters above are registered from the
`MonitoringUrls` constants in `botmonitoring/src/lib.rs`.

## Limits of this page

There is no per-bot threshold configuration in `config.csv` and no Prometheus
endpoint. Historical series are bounded: each tile keeps the last 180 readings
(15 minutes) in memory, and only `/api/monitoring/charts/cpu` and
`/charts/memory` expose the collector's longer CPU and memory series through
the resource cards. Per-tile history is not persisted, so it does not survive a
botserver restart. Alert thresholds are fields of an alert rule, not
configuration keys. SLO, cost and deploy markers are the scoped fixture
described above, not live cost accounting or a deployment database; they keep
their `monitoring fixture` source label so the view never presents them as
measured data.

## See Also

- [Suite Manual](../suite-manual.md) — the rest of the suite
- [Analytics](./analytics.md) — business metrics, including the Operations view
- [Admin](./admin.md) — system administration
- [System Limits](../../10-configuration-deployment/system-limits.md) — the ceilings the gauges can hit
- [Operations runbooks](../../10-configuration-deployment/operations/) — what to do when a service is down
