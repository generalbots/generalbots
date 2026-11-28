# Monitoring Dashboard 🟡 BETA

**What it is.** The operations window of the suite. It reads botserver's monitoring endpoints and shows live sessions, messages, resource use and service health.

**Open it.** Choose **Monitoring** from **All Apps** in the launcher. The locale catalog names the views **Live View** and **Grid View**.

**Do this.** Read sessions first, then service status, then alerts. Keep the terminal log for process errors.

**Limits.** Values are live reads, not stored snapshots. The illustration below is artwork, not a measurement.

## Live System Architecture

![Live monitoring dashboard artwork](../../assets/suite/live-monitoring-organism.svg)

| Surface | Source file | Shows |
|---|---|---|
| Live dashboard | `monitoring.html` | Sessions, messages, resources, services |
| Health | `health.html` | Checks, incidents, uptime |
| Metrics | `metrics.html` | CPU and memory charts |
| Logs | `logs.html` | System log stream |
| Alerts | `alerts.html` | Rules, active alerts, history |

## Accessing the Dashboard

1. Open the suite shell.
2. Choose **All Apps**.
3. Select **Monitoring**.

A direct URL to the app's HTML fragment skips shell bootstrapping; open it through the launcher.

## Real-Time Metrics

### Active Sessions Panel

Reads the current session count and last activity. Use it to decide whether anyone is talking to the bot.

### Messages Panel

Reads message throughput from the monitoring endpoints. Compare against the airtime you expect, not against an invented baseline.

### Resource Utilization

The quick endpoints cover CPU, memory, disk, network and requests; the resource endpoints add processes, partitions and interfaces.

## Service Health Status

The health page reads status, overview, incidents, response time and uptime endpoints under `/api/monitoring/health/*`.

### Status Indicators

The catalog defines **Running**, **Warning**, **Stopped**, **Healthy**, **Degraded** and **Down**. Read the label as authority; colour is only an indicator.

## Live Data Endpoints

| Family | Examples |
|---|---|
| System | `/api/monitoring/system/status` |
| Health | `/api/monitoring/health/status`, `/api/monitoring/health/overview` |
| Quick | `/api/monitoring/quick/cpu`, `…/memory`, `…/requests` |
| Resources | `/api/monitoring/resources/processes`, `…/disk/partitions` |
| Charts | `/api/monitoring/charts/cpu`, `…/charts/memory` |

## API Access

### Full Status Endpoint

`GET /api/monitoring/system/status` gives the combined status. The generated API reference is the authority for the exact payload.

### Active Bots Endpoint

The dashboard's bot panel reads the active-bots route; see the generated reference for the route spelling.

### Historical Data

Use the health uptime-history and metrics endpoints rather than a screenshot. Export is available through the monitoring API.

### Prometheus Export

A canonical Prometheus scrape route exists alongside the legacy `/api/metrics` route. Confirm its path in the endpoint catalog before configuring a scraper.

## View Modes

### Live View (Default)

The default view shows the four live panels and the animated status graphic.

### Grid View

**Toggle View** switches to a compact grid of the same data.

## Keyboard Shortcuts

Use the shell shortcuts in the [Suite User Manual](./suite-manual.md). The monitoring app defines no separate shortcut set.

## Alert Configuration

Rules, active alerts and history are under `/api/monitoring/alerts/*`. Create a rule for a named condition, then verify it in the active list.

## Console Mode Monitoring

The terminal log is for process errors; it is not a second dashboard. See [Console Mode](./console-mode.md).

## Component Health Details

Check the dependency and incident endpoints when a service is degraded. A failed dependency reports a label, not a guess from a colour.

## Best Practices

1. Check sessions before health so you know whether users are affected.
2. Read labels, not colours.
3. Escalate with endpoint output and log lines attached.

## Troubleshooting

### Dashboard Not Loading

Confirm the API service is reachable and the launcher opened the app through the shell.

### Metrics Showing "--"

The endpoint has not answered yet, or the field is absent in this build. Check the route directly.

### Animations Stuttering

The artwork is decorative; a slow animation does not mean a service fault. Check the numeric panels.

### Service Showing Red

Read the corresponding status label and the dependency endpoint, then inspect the log. Do not restart to clear a red indicator.

## See Also

- [Analytics](./apps/analytics.md)
- [HTMX Architecture](./htmx-architecture.md)
- [Suite User Manual](./suite-manual.md)
