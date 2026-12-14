//! Observability for chat runs (#1679).
//!
//! Spans are OTel-shaped (`gen_ai.*` attributes) and exported as OTLP/HTTP
//! JSON when `OTEL_EXPORTER_OTLP_ENDPOINT` is configured. The dependency-free
//! exporter keeps the offline desktop build intact; a collector receives the
//! same payload an SDK would send. Spans are also appended to `agent_spans`,
//! the existing usage table, so the admin view can aggregate them without a
//! parallel store.
//!
//! # Persistence and retention contract (issue #2541)
//!
//! - `agent_runs` holds the durable run summary (opened by [`begin_run_row`],
//!   closed by [`finish_run_row`]); `agent_spans` holds finished spans written
//!   by [`finish_run`]. Both survive a restart.
//! - Ordered run frames live in `run_events` with a documented retention
//!   window (`GB_RUN_EVENTS_RETENTION_DAYS`, default 30 days) reclaimed by the
//!   retention task in `main_body.rs`.
//! - The [`traces`] map is the in-memory buffer of *in-flight* spans only. It
//!   is flushed on [`finish_run`] and is intentionally volatile: a restart
//!   loses the buffer but not the durable rows. #2541 bounds it with an LRU/TTL
//!   cache (`GB_RUN_TRACE_CAP` = 1024, `GB_RUN_TRACE_TTL_MS` = 30 min); an
//!   evicted trace loses telemetry only, never user-visible state.
//! - A run left `running` by a restart is reconciled to `interrupted` lazily
//!   on the next run start by [`reconcile_once`], within
//!   `GB_STALE_RUN_MINUTES` (default 15). No daemon loop is started.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use crate::core::bot::bounded::{self, BoundedMap};
use diesel::prelude::*;
use diesel::PgConnection;
use serde::Serialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

#[derive(Debug, Clone)]
struct OpenSpan {
    span_id: String,
    name: String,
    kind: &'static str,
    started_unix_nano: u128,
    attributes: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize)]
struct FinishedSpan {
    trace_id: String,
    span_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    parent_span_id: Option<String>,
    name: String,
    kind: i32,
    kind_name: String,
    start_unix_nano: u128,
    end_unix_nano: u128,
    attributes: Vec<(String, String)>,
}

#[derive(Debug, Default)]
struct RunTrace {
    trace_id: String,
    spans: Vec<OpenSpan>,
    finished: Vec<FinishedSpan>,
}

/// #2541 — in-flight traces are diagnostic only; durable rows live in
/// `agent_runs`/`agent_spans`. The buffer is capped and TTL-bounded so an
/// abandoned run cannot grow it without limit. Defaults: 1024 runs / 30 min.
fn traces() -> &'static Mutex<BoundedMap<String, RunTrace>> {
    static TRACES: OnceLock<Mutex<BoundedMap<String, RunTrace>>> = OnceLock::new();
    TRACES.get_or_init(|| {
        Mutex::new(BoundedMap::new(
            bounded::cap_from_env("GB_RUN_TRACE_CAP", 1024),
            bounded::ttl_from_env("GB_RUN_TRACE_TTL_MS", 30 * 60 * 1000),
        ))
    })
}

fn lock_traces() -> std::sync::MutexGuard<'static, BoundedMap<String, RunTrace>> {
    match traces().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn hex_id(seed: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(seed.as_bytes());
    hasher
        .finalize()
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn trace_hex(seed: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(seed.as_bytes());
    hasher
        .finalize()
        .iter()
        .take(16)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn unix_nanos() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0)
}

/// Maximum age, in minutes, of a `running`/`pending` row that may survive.
const DEFAULT_STALE_RUN_MINUTES: i64 = 15;
/// Lazily reconcile at most once per process per this interval.
const RECONCILE_INTERVAL_SECS: u64 = 15 * 60;

fn stale_minutes() -> i64 {
    std::env::var("GB_STALE_RUN_MINUTES")
        .ok()
        .and_then(|value| value.parse::<i64>().ok())
        .unwrap_or(DEFAULT_STALE_RUN_MINUTES)
}

/// Marks `running`/`pending` runs older than `max_age_minutes` as interrupted
/// and stamps `finished_at`, so the admin view never reports a phantom run.
pub fn reconcile_stale_runs(
    conn: &mut PgConnection,
    max_age_minutes: i64,
) -> Result<usize, String> {
    let minutes = max_age_minutes.max(1);
    diesel::sql_query(
        "UPDATE agent_runs SET status = 'interrupted', finished_at = NOW() \
         WHERE status IN ('running', 'pending') \
           AND started_at < NOW() - ($1 || ' minutes')::interval",
    )
    .bind::<diesel::sql_types::BigInt, _>(minutes)
    .execute(conn)
    .map_err(|error| format!("agent_runs stale reconciliation failed: {error}"))
}

/// Throttled reconciliation triggered by the first run after boot. Using a
/// timestamp marker instead of a daemon loop keeps the shutdown path trivial.
/// #2541 — eager boot reconciliation. Unlike the throttled
/// [`reconcile_once`] used by lazy run starts, this always runs exactly once
/// during bootstrap so a stale `running` row cannot survive a restart until
/// the next user action.
pub fn reconcile_on_boot(pool: &botlib::db_pool::DbPool) {
    let Ok(mut conn) = pool.get() else {
        log::error!("run reconciliation at boot: database pool unavailable");
        return;
    };
    match reconcile_stale_runs(&mut conn, stale_minutes()) {
        Ok(0) => {}
        Ok(count) => log::info!("run reconciliation at boot interrupted {count} stale rows"),
        Err(error) => log::warn!("run reconciliation at boot failed: {error}"),
    }
}

fn reconcile_once(pool: &botlib::db_pool::DbPool) {
    static LAST_RECONCILE: OnceLock<AtomicU64> = OnceLock::new();
    let marker = LAST_RECONCILE.get_or_init(|| AtomicU64::new(0));
    let now_secs = unix_nanos() / 1_000_000_000;
    let now = u64::try_from(now_secs).unwrap_or(0);
    let previous = marker.load(Ordering::Relaxed);
    if now.saturating_sub(previous) < RECONCILE_INTERVAL_SECS {
        return;
    }
    if marker
        .compare_exchange(previous, now, Ordering::Relaxed, Ordering::Relaxed)
        .is_err()
    {
        return;
    }
    let mut conn = match pool.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::warn!("run reconciliation: pool error: {error}");
            return;
        }
    };
    match reconcile_stale_runs(&mut conn, stale_minutes()) {
        Ok(removed) if removed > 0 => {
            log::info!("run reconciliation: interrupted {removed} stale agent_runs");
        }
        Ok(_) => {}
        Err(error) => log::warn!("run reconciliation failed: {error}"),
    }
}

/// Creates the `agent_runs` row for a chat turn. `agent_spans.run_id` has a
/// foreign key to this table, so without the row every span insert failed
/// silently and the observability/cost surfaces stayed empty (#1679).
pub fn begin_run_row(
    pool: &botlib::db_pool::DbPool,
    run_id: &str,
    bot_id: Option<Uuid>,
    agent: &str,
) {
    reconcile_once(pool);
    let (Ok(run_uuid), Some(bot_id)) = (Uuid::parse_str(run_id), bot_id) else {
        return;
    };
    let Ok(mut conn) = pool.get() else {
        return;
    };
    let plan = serde_json::json!({ "agent": agent });
    if let Err(e) = diesel::sql_query(
        "INSERT INTO agent_runs (id, bot_id, trigger_kind, status, plan, started_at) \
         VALUES ($1, $2, 'chat', 'running', $3, NOW()) ON CONFLICT (id) DO NOTHING",
    )
    .bind::<diesel::sql_types::Uuid, _>(run_uuid)
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .bind::<diesel::sql_types::Jsonb, _>(plan)
    .execute(&mut conn)
    {
        log::debug!("agent run insert failed: {e}");
    }
}

/// Closes the `agent_runs` row created by [`begin_run_row`].
pub fn finish_run_row(pool: &botlib::db_pool::DbPool, run_id: &str, status: &str) {
    let Ok(run_uuid) = Uuid::parse_str(run_id) else {
        return;
    };
    let Ok(mut conn) = pool.get() else {
        return;
    };
    if let Err(e) =
        diesel::sql_query("UPDATE agent_runs SET status = $2, finished_at = NOW() WHERE id = $1")
            .bind::<diesel::sql_types::Uuid, _>(run_uuid)
            .bind::<diesel::sql_types::Text, _>(status)
            .execute(&mut conn)
    {
        log::debug!("agent run finish update failed: {e}");
    }
}

pub fn start_run(thread_id: &str, run_id: &str, model: Option<&str>) {
    let trace_id = trace_hex(&format!("{thread_id}|{run_id}"));
    let mut guard = lock_traces();
    let entry = guard.get_or_insert_default(run_id.to_string());
    entry.trace_id = trace_id;
    entry.spans.push(OpenSpan {
        span_id: hex_id(&format!("{run_id}|run")),
        name: "chat.run".to_string(),
        kind: "run",
        started_unix_nano: unix_nanos(),
        attributes: model
            .map(|model| vec![("gen_ai.request.model".to_string(), model.to_string())])
            .map_or_else(Default::default, |v| v),
    });
}

pub fn start_span(run_id: &str, kind: &'static str, name: &str, attributes: Vec<(String, String)>) {
    let mut guard = lock_traces();
    let entry = guard.get_or_insert_default(run_id.to_string());
    let key = format!("{run_id}|{kind}|{name}|{}", entry.spans.len());
    entry.spans.push(OpenSpan {
        span_id: hex_id(&key),
        name: name.to_string(),
        kind,
        started_unix_nano: unix_nanos(),
        attributes,
    });
}

pub fn finish_span(run_id: &str, kind: &'static str, name: &str, extra: Vec<(String, String)>) {
    let mut guard = lock_traces();
    let Some(entry) = guard.get_mut(&run_id.to_string()) else {
        return;
    };
    let trace_id = entry.trace_id.clone();
    let Some(index) = entry
        .spans
        .iter()
        .rposition(|span| span.kind == kind && span.name == name)
    else {
        return;
    };
    let mut span = entry.spans.remove(index);
    span.attributes.extend(extra);
    entry.finished.push(FinishedSpan {
        trace_id,
        span_id: span.span_id,
        parent_span_id: Some(hex_id(&format!("{run_id}|run"))),
        name: span.name,
        kind: 1,
        kind_name: span.kind.to_string(),
        start_unix_nano: span.started_unix_nano,
        end_unix_nano: unix_nanos(),
        attributes: span.attributes,
    });
}

/// Ends the run span, exports the trace and removes it from memory.
pub fn finish_run(run_id: &str, state: &str, pool: Option<&botlib::db_pool::DbPool>) {
    let mut guard = lock_traces();
    let Some(mut entry) = guard.remove(&run_id.to_string()) else {
        return;
    };
    let trace_id = entry.trace_id.clone();
    let mut spans = std::mem::take(&mut entry.finished);
    if let Some(run_span) = entry.spans.pop() {
        spans.push(FinishedSpan {
            trace_id,
            span_id: run_span.span_id,
            parent_span_id: None,
            name: run_span.name,
            kind: 1,
            kind_name: run_span.kind.to_string(),
            start_unix_nano: run_span.started_unix_nano,
            end_unix_nano: unix_nanos(),
            attributes: {
                let mut attributes = run_span.attributes;
                attributes.push(("gb.run.state".to_string(), state.to_string()));
                attributes
            },
        });
    }
    drop(guard);

    if let Some(pool) = pool {
        persist_spans(pool, run_id, &spans);
    }
    export_otlp(&spans);
}

fn persist_spans(pool: &botlib::db_pool::DbPool, run_id: &str, spans: &[FinishedSpan]) {
    let Ok(run_uuid) = uuid::Uuid::parse_str(run_id) else {
        return;
    };
    let mut conn = match pool.get() {
        Ok(conn) => conn,
        Err(_) => return,
    };
    for span in spans {
        let tokens_in = attribute(&span.attributes, "gen_ai.usage.input_tokens")
            .and_then(|value| value.parse::<i32>().ok());
        let tokens_out = attribute(&span.attributes, "gen_ai.usage.output_tokens")
            .and_then(|value| value.parse::<i32>().ok());
        let duration_ms =
            i64::try_from((span.end_unix_nano - span.start_unix_nano) / 1_000_000).unwrap_or(0);
        if let Err(e) = diesel::sql_query(
            "INSERT INTO agent_spans (id, run_id, kind, name, tokens_in, tokens_out, status, started_at, finished_at) \
             VALUES (gen_random_uuid(), $1, $2, $3, $4, $5, 'ok', NOW() - ($6 || ' milliseconds')::interval, NOW())",
        )
        .bind::<diesel::sql_types::Uuid, _>(run_uuid)
        .bind::<diesel::sql_types::Text, _>(&span.kind_name)
        .bind::<diesel::sql_types::Text, _>(&span.name)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Int4>, _>(tokens_in)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Int4>, _>(tokens_out)
        .bind::<diesel::sql_types::BigInt, _>(duration_ms)
        .execute(&mut conn)
        {
            log::debug!("agent span insert failed: {e}");
        }
    }
}

fn attribute<'a>(attributes: &'a [(String, String)], key: &str) -> Option<&'a str> {
    attributes
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}

fn export_otlp(spans: &[FinishedSpan]) {
    let Ok(endpoint) = std::env::var("OTEL_EXPORTER_OTLP_ENDPOINT") else {
        return;
    };
    let endpoint = endpoint.trim().trim_end_matches('/').to_string();
    if endpoint.is_empty() || spans.is_empty() {
        return;
    }
    let url = if endpoint.ends_with("/v1/traces") {
        endpoint
    } else {
        format!("{endpoint}/v1/traces")
    };
    let payload = serde_json::json!({
        "resourceSpans": [{
            "resource": { "attributes": [
                { "key": "service.name", "value": { "stringValue": "general-bots" } }
            ]},
            "scopeSpans": [{
                "scope": { "name": "gb.chat", "version": "1" },
                "spans": spans.iter().map(|span| {
                    serde_json::json!({
                        "traceId": span.trace_id,
                        "spanId": span.span_id,
                        "name": span.name,
                        "kind": span.kind,
                        "startTimeUnixNano": span.start_unix_nano.to_string(),
                        "endTimeUnixNano": span.end_unix_nano.to_string(),
                        "attributes": span.attributes.iter().map(|(key, value)| {
                            serde_json::json!({
                                "key": key,
                                "value": { "stringValue": value },
                            })
                        }).collect::<Vec<_>>(),
                    })
                }).collect::<Vec<_>>(),
            }],
        }],
    });
    tokio::spawn(async move {
        let client = match reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
        {
            Ok(client) => client,
            Err(error) => {
                log::warn!("OTLP client unavailable: {error}");
                return;
            }
        };
        if let Err(error) = client.post(&url).json(&payload).send().await {
            log::warn!("OTLP export failed: {error}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{attribute, hex_id};

    #[test]
    fn ids_are_stable_and_bounded() {
        assert_eq!(hex_id("a"), hex_id("a"));
        assert_eq!(hex_id("a").len(), 16);
    }

    #[test]
    fn attribute_lookup_is_exact() {
        let attributes = vec![("gen_ai.request.model".to_string(), "m".to_string())];
        assert_eq!(attribute(&attributes, "gen_ai.request.model"), Some("m"));
        assert_eq!(attribute(&attributes, "missing"), None);
    }
}
