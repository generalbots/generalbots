# Time-Series Database Module 🟡 BETA

The `bottimeseries` crate writes `MetricPoint` values to a time-series backend and queries them back; its defaults and query types live in `botserver/crates/bottimeseries/src/timeseries/`.

![The Admin guide path: metrics configuration belongs to Admin.](../assets/guides/admin-map.svg)

## When to use

- Recording GPU, CPU or other numeric measurements over time.
- Reading those measurements back through a query result.
- Checking that a metrics backend is configured before wiring an automation to it.

## Before you start

| Check | Requirement |
|---|---|
| Feature | The `timeseries` Cargo feature is compiled into the server. |
| Config | `TimeSeriesConfig` holds `url`, `token`, `org`, `bucket`, `batch_size`, `flush_interval_ms` and `verify_tls`. |
| Defaults | `org = "system"`, `bucket = "metrics"`, `batch_size = 1000`, `flush_interval_ms = 1000`, `verify_tls = true`; `url` and `token` start empty. |
| Authority | `botserver/crates/bottimeseries/src/timeseries/time_series_config.rs`. |

Use environment variables or Vault for `url` and `token`; never write an internal address or credential into a page or a config file in the repository.

## Steps

1. Set `url` and `token` for the metrics backend; leave the defaults for org and bucket unless the deployment needs different names.
2. Confirm TLS verification is enabled for a remote backend. Disabling it is a deliberate trade-off, not a default.
3. Build `MetricPoint` values with tags and a timestamp, then write them through `TimeSeriesClient`. Batching is controlled by `batch_size` and `flush_interval_ms`.
4. Read values back as `QueryResult`; `FieldValue`, `Metrics` and `TimeSeriesError` are the supporting types.
5. Feed measurements from [NVIDIA GPU Module](./nvidia.md) where GPU utilisation is relevant.

## Verify

| Check | Expected result |
|---|---|
| Config | `url` and `token` resolve; TLS verification remains on for a remote backend. |
| Write | A batch of points is accepted by the backend. |
| Query | The written values are returned in a `QueryResult`. |
| Error path | A backend failure returns `TimeSeriesError` rather than panicking. |
| Health | `curl -s -o /dev/null -w '%{http_code}' http://localhost:8080/health` → `200`. |

## Roll back

1. Remove or rotate the token you added.
2. Stop the automation that writes points; existing metric rows are data and are not removed by a config rollback.
3. Re-run the Verify table. Do not leave a metrics backend pointing at an unverified endpoint.

Observability context is in [Observability](../02-architecture-packages/observability.md) and the UI surface in [Analytics](../07-user-interface/apps/analytics.md).

## Related

- [Observability](../02-architecture-packages/observability.md)
- [Analytics app](../07-user-interface/apps/analytics.md)
- [NVIDIA GPU Module](./nvidia.md)
