# Monitoring

Monitoring shows live health probes, current resource readings, service
activity, logs and alert rules. Open a service or resource tile to inspect its
recent readings, status transitions, trace and available actions. A collector
error or missing reading is shown as unknown or an error; it must not be read
as a healthy zero.

## Live health and resources

As an administrator, open **Overview** to review service and resource tiles.
**Health** probes PostgreSQL and the cache through the gateway’s configured
connections. **Resources** displays host CPU, memory, disk and network readings. Use the view tabs to switch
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

The sample fixture supplies scope-specific SLO, cost and deploy examples,
baseline metrics, one enabled illustrative rule, firing and resolved timeline
entries, snapshot metadata without an image, and sample logs. It is in memory
and scoped by verified organization and branch. The verified session must
identify the authenticated user and match any organization on their profile.
When the session has no branch claim, Monitoring uses the first active
branch by creation time in that organization. A supplied branch must be
active and belong to the same organization. An invalid branch does not
trigger fallback. Without verified scope, live tile readings remain available and sample
markers and activity are hidden. Direct fixture requests return 401 without
authentication or 403 for missing or conflicting scope. Tenant and branch
headers cannot select a fixture. Its acknowledge and silence actions update
only that synthetic timeline, never the live collector or real alert history.
The fixture activity is included in tile drilldowns and can also be read from
`GET /api/monitoring/live/fixture/activity`; sample alert actions use
`POST /api/monitoring/live/fixture/alerts/{event_id}/action` and require an
authenticated administrator. Restarting the server resets fixture actions.

The branch sample pack still contains its separate disabled camera rule. It
does not create real alerts, images or log records. Live collector data and
synthetic fixture data remain distinct; no sample marker or activity should be
presented as a real deployment, cost, SLO or alert result.
