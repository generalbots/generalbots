# Vibe Metrics 🟡 PREVIEW

<img src="../../../assets/suite/vibe-metrics-screen.svg" alt="Vibe metrics screen">

<img src="../../../assets/guides/desktop-map.svg" alt="Where the metrics view appears in the desktop">

## What it is

Vibe Metrics is a toolwindow inside [Vibe](./vibe.md) for the workspace's telemetry.

## Open it

Open **Vibe** from **Start** (with **Preview mode** on) and choose **Metrics** on Vibe's toolbar. There is no `vibe-metrics` tile in **Start**.

## Do this

| Task | Label you will see |
|---|---|
| Open the view | **📊 VIBE METRICS**, **Loading metrics…** |
| Refresh the data | **Refresh** |
| Read the graph | [Knowledge Graph](./vibe-graph.md) — **KNOWLEDGE GRAPH** |
| Check capacity | [Compute Metering](./vibe-metering.md) |

1. Open [Vibe](./vibe.md) and choose the **Metrics** tool window.
2. Wait for **Loading metrics…** to clear, then choose **Refresh** for newer data.
3. Use [Knowledge Graph](./vibe-graph.md) to see where a metric came from.

## Limits

- The registry has no `vibe-metrics` entry; this is a Vibe toolwindow (`vibeMetricsPanel`) with no launcher visibility or status of its own.
- The shipped view declares **Refresh** and the loading state; no other button is present in its markup.

## Related

- [Vibe](./vibe.md)
- [Compute Metering](./vibe-metering.md)
- [Knowledge Graph](./vibe-graph.md)
- [Suite apps](./README.md)
