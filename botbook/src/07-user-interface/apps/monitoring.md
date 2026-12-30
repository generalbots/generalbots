# Monitoring

Monitoring shows live health probes, current resource readings, service
activity, logs and alert rules. Open a service or resource tile to inspect its
recent readings, status transitions, trace and available actions. A collector
error or missing reading is shown as unknown or an error; it must not be read
as a healthy zero.

## Live health and resources

Open **Live** to review service and resource tiles. Use the view tabs to switch
between live and grid presentations. Select a tile for its reading history and
summary. Refresh after a service recovers to check the latest probe result.

## Logs, alerts and activity

Open **Logs** to inspect the available stream and use its service and severity
filters. Open **Alerts** to search and filter rules and alert history. Actions
such as acknowledge and silence report errors when the server denies or cannot
complete them; confirm the resulting status in the list or history.

## Tile markers

The drilldown can show SLO, cost and deploy markers. Markers whose source is
`monitoring fixture` are deterministic examples, not live measurements or
persisted telemetry history. The drilldown labels them as illustrative. Live
health and resource readings come from the monitoring collector and remain
distinct from those fixture markers.

## Current sample-data limits

The sample fixture supplies scope-specific SLO, cost and deploy examples in
memory. The branch sample pack includes a disabled sample alert rule; it does
not provide a seeded firing/resolved alert timeline, persisted snapshots, or
sample log stream. Those views depend on collector and runtime data. No marker
value should be presented as a real deployment, cost or SLO result.
