# Time-Series Database Module 🟡 BETA

InfluxDB-backed metrics for operational data. The crate and the component exist;
the client has no production caller today, and the analytics routes that look
like its query API read PostgreSQL instead.

## What exists

| Piece | Where |
|---|---|
| Client crate: `TimeSeriesClient`, `MetricPoint`, line protocol, Influx CSV decoding | `botserver/crates/bottimeseries/src/timeseries/` |
| Server-side re-export, behind the `timeseries` feature | `botserver/src/timeseries/mod.rs`, `botserver/src/main.rs:165` |
| Installable component `timeseries_db`: binary `influxd`, declared ports 8086 and 8083 | `botserver/crates/botcorepkg/src/installer_regs/register_databases.rs` |

The pinned build is **InfluxDB 2.10.1** (`influxdb2-2.10.1_linux_amd64.tar.gz`
in `botserver/3rdparty.toml`), not InfluxDB 3. The installer provisions it with
org `system` and bucket `metrics` and sets only its own process variables
(`INFLUXD_ENGINE_PATH`, `INFLUXD_BOLT_PATH`, `INFLUXD_HTTP_BIND_ADDRESS`,
`INFLUXD_REPORTING_DISABLED`).

```bash
botserver install timeseries_db
```

## Configuration

`TimeSeriesConfig` (`botserver/crates/bottimeseries/src/timeseries/mod.rs`) has
`url`, `token`, `org`, `bucket`, `batch_size`, `flush_interval_ms` and
`verify_tls`. `TimeSeriesConfig::default()` supplies org `system`, bucket
`metrics`, batch size 1,000, flush interval 1,000 ms and TLS verification on;
`url` and `token` default to empty.

The struct is built by the caller. Nothing in the crate reads an environment
variable, a `config.csv` entry or a Vault path, so there is no key to set today —
`config.csv` was retired in #3240 and no `INFLUXDB_*` name is read anywhere in
`botserver/`.

## Status: library without a caller

`TimeSeriesClient` is constructed nowhere outside its own crate; the only call
sites are its unit tests (`botserver/crates/bottimeseries/src/timeseries/*_tests.rs`).
Treat the module as an available library API, not as a running pipeline, until
something in `pipeline/` writes points.

## Metric helpers

| Helper | Measurement | Tags | Fields |
|---|---|---|---|
| `Metrics::message` | `messages` | `bot_id`, `channel`, `direction` | `count` |
| `Metrics::response_time` | `response_time` | `bot_id` | `duration_ms` |
| `Metrics::llm_tokens` | `llm_tokens` | `bot_id`, `model` | `prompt_tokens`, `completion_tokens`, `total_tokens` |
| `Metrics::active_sessions` | `active_sessions` | `bot_id` | `count` |
| `Metrics::error` | `errors` | `bot_id`, `error_type` | `count`, `message` |
| `Metrics::storage_usage` | `storage_usage` | `bot_id` | `bytes_used`, `file_count` |
| `Metrics::api_request` | `api_requests` | `endpoint`, `method` | `status_code`, `duration_ms`, `count` |
| `Metrics::system` | `system_metrics` | — | `cpu_percent`, `memory_percent`, `disk_percent` |

There is no `kb_queries` measurement in the crate.

## Analytics routes are not this client

`GET /api/analytics/timeseries/messages` and
`GET /api/analytics/timeseries/response`
(`botserver/crates/botanalytics/src/routes.rs:24-25`) aggregate
`message_history` in PostgreSQL for the last 24 hours and return an HTML chart:
a bar by default, a line with `?chart_type=line`
(`handlers_charts.rs:55`). `/api/analytics/timeseries/response_time` does not
exist; that spelling is only published under the UI prefix,
`GET /api/ui/analytics/timeseries/response_time` (`routes.rs:38`).

## See Also

- [Analytics app](../07-user-interface/apps/analytics.md)
- [Observability](../02-architecture-packages/observability.md)
