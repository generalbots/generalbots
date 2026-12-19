//! Runtime wiring for the durable scale coordination adapters.
//!
//! `--role all` keeps local behavior; this relay only drains the committed
//! PostgreSQL outbox and bridges `chat.*` frames into the local bus so a
//! restarted or another connected process can replay committed run events.

use std::sync::Arc;
use std::time::Duration;

use botcore::shared::state::AppState;
use botscale_pg::outbox::PgOutboxLog;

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
