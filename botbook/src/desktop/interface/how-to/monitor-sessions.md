# How To: Monitor Your Bot 🟡 BETA

**What it is.** The monitoring app shows live sessions, messages, resource use and service health from the server's own endpoints. The suite ships `monitoring.html`, `health.html`, `metrics.html`, `logs.html` and `alerts.html` under `botui/ui/suite/monitoring/`.

**Open it.** Choose **Monitoring** from **All Apps** in the launcher. The locale catalog names the views **Live View** and **Grid View**.

**Do this.** Read sessions first, then service status, then alerts. Escalate with log evidence, not with a restart.

**Limits.** Sample numbers on this page are illustrative. The real values come from the API at the time you open the page.

![Live monitoring overview](../../../assets/suite/live-monitoring-organism.svg)

## Objective

See whether a bot is receiving messages and whether its services are healthy.

## Time Required

Immediate once the shell is open; no waiting period is defined in source.

## Prerequisites

- A running API service and suite.
- An account that can see the monitoring app.

## Understanding the System Architecture

### Component Overview

| Surface | Source | Shows |
|---|---|---|
| Live dashboard | `monitoring.html` | Sessions, messages, resources, services |
| Health | `health.html` | Dependency checks and incidents |
| Metrics | `metrics.html` | Charts such as CPU and memory |
| Logs | `logs.html` | System log stream |
| Alerts | `alerts.html` | Rules, active alerts and history |

## Step 1: Access the Monitoring Dashboard

### 1.1 Open the Apps Menu

Use **All Apps** in the launcher. The app is listed as **Monitoring** in the locale catalog.

### 1.2 Select Monitoring

Open the window; it loads the live view by default.

### 1.3 View the Dashboard

Read the four panels in order: **Sessions**, **Messages**, **Resources**, **Services**. **Toggle View** switches to the grid layout.

## Step 2: View Active Sessions

### 2.1 Navigate to Sessions Panel

Open the sessions panel on the live dashboard.

### 2.2 View Session Details

Each session carries an id, a user and a channel. Open a session only to inspect that conversation's state.

### 2.3 Session Metrics

Watch message counts and the last activity time. Do not infer a fault from a single quiet minute.

## Step 3: Check System Health

### 3.1 View Service Status

Open the health page. Status labels in the locale catalog include **Running**, **Warning**, **Stopped**, **Healthy**, **Degraded** and **Down**.

### 3.2 Understanding Status Colors

Colours are state indicators only. Read the text label as the authority; a colour alone does not say which dependency failed.

### 3.3 Check Resource Usage

The metrics page charts CPU, memory, disk and network. Read the current values from the endpoint, not from a cached screenshot.

### 3.4 Resource Thresholds

Thresholds are configured in the alerts rules. No universal percentage is published in this page; inspect the rule that applies to your deployment.

## Step 4: Set Up Alerts

### 4.1 Access Alert Settings

Open the **Alerts** page to list rules and active alerts.

### 4.2 Configure Alert Rules

Create a rule for a named condition. The API exposes rule, active, summary and history endpoints under `/api/monitoring/alerts/*`.

### 4.3 Configure via config.csv

Alert rules are stored as server data, not as `config.csv` parameters. Do not add an invented alert key to the bot configuration.

### 4.4 Test Alerts

Trigger a known condition and confirm the alert appears in the active list and the history view.

## 🎉 Congratulations!

You can now tell a bot problem from a service problem. Continue with the alert history if a condition recurs.

## Troubleshooting

### Problem: Dashboard shows no data

Confirm the API service is reachable and the monitoring endpoints answer.

### Problem: Sessions show as "Unknown User"

Channel identities may resolve without a directory user. Check the handshake identity line in the log.

### Problem: Alerts not being sent

Check the rule is enabled and that its condition actually fired; read the history endpoint.

### Problem: High CPU but few sessions

Inspect background jobs and the drive monitor before changing bot prompts.

## Monitoring API

### Get System Status

Use the monitoring status and health endpoints; the generated API reference lists the exact routes.

### Get Historical Metrics

The metrics charts read from the monitoring endpoints; export is available through the monitoring API.

### Get Session Details

Session data is scoped by session id. Do not expose a session id in public documentation.

## Quick Reference

### Dashboard Keyboard Shortcuts

Use the shell shortcuts in the [Suite User Manual](../suite-manual.md). The monitoring app does not define a separate shortcut list.

### Important Metrics to Watch

| Metric | Why |
|---|---|
| Active sessions | Is anyone talking to the bot |
| Messages per interval | Is traffic stopping or spiking |
| Service status | Which dependency is down |
| CPU and memory | Whether the host is under pressure |

### Console Monitoring

The terminal log remains the source for process errors; it is not a second dashboard.

```text
# Start with monitoring output
# Output:
# [MONITOR] 2024-01-15 14:32:00
# Sessions: 247 active (peak: 312)
# Messages: 12,400 today (890/hour)
# CPU: 70% | MEM: 60% | GPU: 40%
# Services: 7/7 running
```

The block above is an illustrative shape only — the numbers are not measurements from any deployment.

## Next Steps

Read [Monitoring Dashboard](../monitoring.md) for the full view reference.

## Related

- [How To... Tutorials](./README.md)
- [Monitoring Dashboard](../monitoring.md)
- [Console Mode](../console-mode.md)
