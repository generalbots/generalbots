//! Periodic expiry/cleanup for durable device pairing rows (#4638).

use std::sync::Arc;
use std::time::Duration;

use botcore::shared::state::AppState;
use botsecurity_auth::device_pairing;

/// Spawns a bounded cleanup loop so idle replicas converge on expired
/// pairing requests and stale device grants.
pub fn spawn_cleanup_task(state: Arc<AppState>) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(60));
        loop {
            interval.tick().await;
            match state.conn.get() {
                Ok(mut conn) => {
                    if let Err(error) = device_pairing::cleanup_expired(&mut conn) {
                        log::warn!("device pairing cleanup failed: {}", error.code());
                    }
                }
                Err(_) => log::warn!("device pairing cleanup: database pool unavailable"),
            }
        }
    });
}
