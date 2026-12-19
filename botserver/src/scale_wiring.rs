//! Runtime wiring for the durable scale coordination adapters.
//!
//! `--role all` keeps local behavior; this relay only drains the committed
//! PostgreSQL outbox and bridges `chat.*` frames into the local bus so a
//! restarted or another connected process can replay committed run events.

use std::sync::Arc;
use std::time::Duration;

use botcore::shared::state::AppState;
use botscale_pg::outbox::PgOutboxLog;

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// Wire the request middleware to the shared PostgreSQL rate-limit and CSRF
/// authorities (#4560). Single-machine requests keep the same local quotas;
/// auth/signup/scale operations additionally share one window across replicas.
#[cfg(feature = "security")]
pub fn install_shared_auth_hooks(state: &Arc<AppState>) {
    let rate_pool = state.conn.clone();
    botsecurity_auth::rate_limiter::set_shared_rate_limit_hook(Box::new(
        move |tenant, identity, route| {
            let limit = if route == "/api/cloud/auth/signup" {
                2
            } else if route.starts_with("/api/auth") || route.starts_with("/api/cloud/auth") {
                10
            } else {
                100
            };
            let request = botcontracts::auth::RateLimitRequest {
                tenant_id: tenant.to_string(),
                identity: identity.to_string(),
                route: route.to_string(),
                window_seconds: 60,
                limit,
                now_ms: now_ms(),
            };
            let decision = botscale_pg::auth::PgAuthStore::new(rate_pool.clone())
                .check_rate_limit(&request)
                .map_err(|error| format!("shared rate limit: {error}"))?;
            if decision.allowed {
                Ok(None)
            } else {
                Ok(Some(decision.retry_after_seconds.max(1)))
            }
        },
    ));

    let csrf_verify = botscale_pg::auth::PgAuthStore::new(state.conn.clone());
    let csrf_issue = botscale_pg::auth::PgAuthStore::new(state.conn.clone());
    botsecurity_auth::csrf::set_shared_csrf_store(botsecurity_auth::csrf::SharedCsrfStore {
        verify: Box::new(move |session_id, token_hash, now_ms_value| {
            csrf_verify
                .check_csrf(session_id, token_hash, now_ms_value)
                .map_err(|error| format!("shared csrf: {error}"))
        }),
        issue: Box::new(move |session_id, token_hash, now_ms_value, ttl_ms| {
            csrf_issue
                .issue_csrf(session_id, token_hash, now_ms_value, ttl_ms)
                .map_err(|error| format!("shared csrf issue: {error}"))
        }),
    });
}

/// Spawn the durable outbox relay. Best-effort and bounded: errors are logged
/// with queue/age context and retried without blocking request handling.
pub fn spawn_outbox_relay(state: Arc<AppState>) {
    let pool = state.conn.clone();
    tokio::spawn(async move {
        let log = PgOutboxLog::new(pool);
        let owner = std::env::var("GB_REPLICA_ID")
            .map(|value| format!("outbox-relay-{value}"))
            .unwrap_or_else(|_| "outbox-relay-local".to_string());
        loop {
            let log_for_claim = log.clone();
            let owner_for_claim = owner.clone();
            let claimed = tokio::task::spawn_blocking(move || {
                log_for_claim.claim_batch(&owner_for_claim, 64, 5_000)
            })
            .await;
            match claimed {
                Ok(Ok(events)) if !events.is_empty() => {
                    for event in events {
                        if event.event_type.starts_with("chat.") {
                            crate::core::bot::runs::bus::bus()
                                .publish(&event.stream_id, event.payload.clone());
                        }
                        let log_for_ack = log.clone();
                        let event_id = event.event_id;
                        let ack = tokio::task::spawn_blocking(move || {
                            log_for_ack.acknowledge(&event_id)
                        })
                        .await;
                        match ack {
                            Ok(Ok(_)) => {}
                            Ok(Err(error)) => {
                                log::warn!("scale outbox acknowledge failed: {error}");
                            }
                            Err(error) => {
                                log::warn!("scale outbox acknowledge task failed: {error}");
                            }
                        }
                    }
                }
                Ok(Ok(_)) => {}
                Ok(Err(error)) => log::warn!("scale outbox relay claim failed: {error}"),
                Err(error) => log::warn!("scale outbox relay task failed: {error}"),
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    });
}
