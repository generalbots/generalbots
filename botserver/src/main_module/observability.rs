//! Per-replica signals on the Prometheus scrape endpoint (#3165, parent #3123).
//!
//! The scrape endpoint (`GET /metrics`, `botcore::shared::analytics`) already
//! renders whatever the process-local collector holds. What it lacked was a way
//! to tell **which replica** a series came from, and the per-replica state a
//! cluster operator needs when one node behaves differently from its peers:
//!
//! - request rate and error ratio for this replica,
//! - local model queue depth and active slots,
//! - the local engine's readiness verdict (loaded model, window, slots),
//! - the background jobs this replica owns (the model-download claims).
//!
//! Every series carries a `replica` label (`host-pid`). The publisher never
//! blocks a request and never fails it: a scrape endpoint that is behind, or a
//! collector that cannot be written, degrades the picture only. Nothing here
//! reads a prompt, a tenant or a credential.

use std::sync::Arc;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use botcore::shared::analytics::MetricsCollector;
use botcore::shared::state::AppState;

/// How often the replica signals are republished. Fast enough for a 15 s scrape
/// interval, slow enough to stay invisible in the CPU profile.
pub const PUBLISH_EVERY: Duration = Duration::from_secs(15);

/// The window the request rate is measured over.
pub const RATE_WINDOW: Duration = Duration::from_secs(60);

static REPLICA: LazyLock<String> = LazyLock::new(replica_identity);

static STARTED: LazyLock<Instant> = LazyLock::new(Instant::now);

/// `host-pid` for this process.
///
/// The host name comes from the kernel's own files, never from the environment
/// (#3241), and it comes from the lease module so that "this replica" in a
/// metric and "the owner of a job claim" in a lock file name the same process.
fn replica_identity() -> String {
    botsettings::on_device_ai::download_lease::owner_id()
}

/// This replica's identity in every series.
pub fn replica_id() -> &'static str {
    REPLICA.as_str()
}

/// Samples seen on the collector since `since`, as `(total, errors)`.
///
/// The HTTP middleware records one duration sample per response
/// (`http_request_duration_ms`, labels `route` and `status`), so counting the
/// samples inside the window *is* the request rate for this replica — no second
/// counter, no divergence between two sources of truth.
pub fn count_requests(
    metrics: &[botcore::shared::analytics::Metric],
    since: chrono::DateTime<chrono::Utc>,
) -> (u64, u64) {
    let mut total = 0_u64;
    let mut errors = 0_u64;
    for metric in metrics {
        if metric.name != botcore::shared::analytics::HTTP_REQUEST_DURATION_MS {
            continue;
        }
        if metric.timestamp <= since {
            continue;
        }
        total += 1;
        let status = metric
            .labels
            .get("status")
            .and_then(|status| status.parse::<u16>().ok())
            .unwrap_or(0);
        if status >= 500 {
            errors += 1;
        }
    }
    (total, errors)
}

/// Publish one snapshot of this replica's signals.
pub async fn publish(state: &AppState) {
    let collector: &MetricsCollector = &state.metrics_collector;
    gauge(
        collector,
        "gb_replica_info",
        1.0,
        &[("replica", replica_id())],
    )
    .await;
    let uptime = STARTED.elapsed().as_secs_f64();
    gauge(
        collector,
        "gb_replica_uptime_seconds",
        uptime,
        &[("replica", replica_id())],
    )
    .await;

    for (name, value) in super::server::pilot_admission::handler_metrics() {
        gauge(collector, name, value, &[("replica", replica_id())]).await;
    }

    let since = chrono::Utc::now() - chrono::Duration::from_std(RATE_WINDOW).unwrap_or_default();
    let metrics = collector.get_metrics().await;
    let (requests, errors) = count_requests(&metrics, since);
    let minutes = RATE_WINDOW.as_secs_f64() / 60.0;
    let rate = requests as f64 / minutes.max(f64::MIN_POSITIVE);
    gauge(
        collector,
        "gb_replica_http_requests_per_minute",
        rate,
        &[("replica", replica_id())],
    )
    .await;
    let ratio = if requests == 0 {
        0.0
    } else {
        errors as f64 / requests as f64
    };
    gauge(
        collector,
        "gb_replica_http_error_ratio",
        ratio,
        &[("replica", replica_id())],
    )
    .await;
    gauge(
        collector,
        "gb_replica_http_errors_per_minute",
        errors as f64 / minutes.max(f64::MIN_POSITIVE),
        &[("replica", replica_id())],
    )
    .await;

    #[cfg(feature = "llm")]
    publish_llm(collector).await;
    publish_jobs(collector).await;
}

/// The local engine: capacity, queue and the readiness verdict.
#[cfg(feature = "llm")]
async fn publish_llm(collector: &MetricsCollector) {
    let admission = botllm::admission::snapshot();
    gauge(
        collector,
        "gb_llm_slots_total",
        admission.slots as f64,
        &[("replica", replica_id())],
    )
    .await;
    for (class, snapshot) in [
        ("interactive", &admission.interactive),
        ("agent", &admission.agent),
    ] {
        gauge(
            collector,
            "gb_llm_slots_active",
            snapshot.active as f64,
            &[("replica", replica_id()), ("class", class)],
        )
        .await;
        gauge(
            collector,
            "gb_llm_queue_depth",
            snapshot.queued as f64,
            &[("replica", replica_id()), ("class", class)],
        )
        .await;
        // #3279 — the whole latency budget of a turn, so a saturated engine is
        // visible before it turns into refusals: time spent on the queue, time
        // to the first word, and the pace of the rest of the answer.
        for (stat, value) in [
            ("avg", snapshot.queue_wait_avg_ms),
            ("max", snapshot.queue_wait_max_ms),
        ] {
            gauge(
                collector,
                "gb_llm_queue_wait_ms",
                value as f64,
                &[("replica", replica_id()), ("class", class), ("stat", stat)],
            )
            .await;
        }
        for (stat, value) in [
            ("avg", snapshot.completion_avg_ms),
            ("max", snapshot.completion_max_ms),
        ] {
            gauge(
                collector,
                "gb_llm_generation_ms",
                value as f64,
                &[("replica", replica_id()), ("class", class), ("stat", stat)],
            )
            .await;
        }
        for (stat, value) in [("avg", snapshot.ttft_avg_ms), ("max", snapshot.ttft_max_ms)] {
            gauge(
                collector,
                "gb_llm_ttft_ms",
                value as f64,
                &[("replica", replica_id()), ("class", class), ("stat", stat)],
            )
            .await;
        }
        gauge(
            collector,
            "gb_llm_decode_bytes_per_second",
            snapshot.decode_bytes_per_sec as f64,
            &[("replica", replica_id()), ("class", class)],
        )
        .await;
    }
    gauge(
        collector,
        "gb_llm_refused_queue_full",
        admission.refused_queue_full as f64,
        &[("replica", replica_id())],
    )
    .await;
    gauge(
        collector,
        "gb_llm_refused_wait_timeout",
        admission.refused_wait_timeout as f64,
        &[("replica", replica_id())],
    )
    .await;

    // The verdict is the last one any caller reached (`/ready` or a turn); `1`
    // means "a model is loaded, the window and the slots fit".
    let engine = botllm::local::readiness::last();
    let ready = engine.as_ref().is_some_and(|verdict| verdict.is_ready());
    gauge(
        collector,
        "gb_llm_engine_ready",
        if ready { 1.0 } else { 0.0 },
        &[("replica", replica_id())],
    )
    .await;
    if let Some(engine) = engine {
        if let Some(ctx) = engine.per_slot_ctx {
            gauge(
                collector,
                "gb_llm_engine_ctx_per_slot",
                ctx as f64,
                &[("replica", replica_id())],
            )
            .await;
        }
        if let Some(slots) = engine.slots {
            gauge(
                collector,
                "gb_llm_engine_slots",
                slots as f64,
                &[("replica", replica_id())],
            )
            .await;
        }
        gauge(
            collector,
            "gb_llm_engine_state",
            1.0,
            &[("replica", replica_id()), ("state", engine.state.as_str())],
        )
        .await;
    }
}

/// Job ownership: which model downloads this replica is writing (#3165).
///
/// A series is present (value `1`) only while this process holds the claim. A
/// missing series for a model is the answer to "who is downloading it": nobody
/// on this replica, and the claim file names the peer.
async fn publish_jobs(collector: &MetricsCollector) {
    for (model_file, owner) in botsettings::on_device_ai::download_lease::held() {
        gauge(
            collector,
            "gb_job_lease",
            1.0,
            &[
                ("replica", replica_id()),
                ("job", "model_download"),
                ("model", model_file.as_str()),
                ("owner", owner.as_str()),
            ],
        )
        .await;
    }
}

async fn gauge(collector: &MetricsCollector, name: &str, value: f64, labels: &[(&str, &str)]) {
    let mut scoped = std::collections::HashMap::new();
    for (key, value) in labels {
        scoped.insert((*key).to_string(), (*value).to_string());
    }
    collector.gauge(name.to_string(), value, scoped).await;
}

/// Publish once at boot and then every [`PUBLISH_EVERY`].
pub fn spawn_replica_signals(state: Arc<AppState>) {
    tokio::spawn(async move {
        publish(&state).await;
        let mut ticker = tokio::time::interval(PUBLISH_EVERY);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            publish(&state).await;
        }
    });
}

#[cfg(test)]
#[path = "observability_tests.rs"]
mod observability_tests;
