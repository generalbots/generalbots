//! Deployment-wide HTTP slots using transaction-scoped PostgreSQL locks.

use std::time::Duration;

use botcore::DbPool;
use diesel::{prelude::*, sql_types::Integer};
use tokio::sync::oneshot;

const ACQUIRE_TIMEOUT: Duration = Duration::from_millis(250);
// Dedicated namespace on the pilot's shared database.
const LOCK_NAMESPACE: i32 = 0x4742_3775;

pub(super) enum ClaimError {
    Full,
    Unavailable,
}

pub(super) struct Claim {
    // Dropping the sender wakes the background transaction, including when
    // the request is cancelled. PostgreSQL releases the lock on disconnect.
    _release: oneshot::Sender<()>,
}

#[derive(QueryableByName)]
struct Slot {
    #[diesel(sql_type = Integer)]
    slot: i32,
}

pub(super) async fn acquire(pool: DbPool, limit: i32) -> Result<Claim, ClaimError> {
    let (ready_tx, ready_rx) = oneshot::channel();
    let (release, release_rx) = oneshot::channel();
    tokio::task::spawn_blocking(move || {
        let mut ready = Some(ready_tx);
        let result = (|| -> diesel::QueryResult<()> {
            let mut conn = pool.get_timeout(ACQUIRE_TIMEOUT)
                .map_err(|_| diesel::result::Error::NotFound)?;
            conn.build_transaction().read_only().run(|conn| {
                let slot = diesel::sql_query(
                    "SELECT slot FROM generate_series(1, $2) AS slots(slot)
                     WHERE pg_try_advisory_xact_lock($1, slot) LIMIT 1",
                )
                .bind::<Integer, _>(LOCK_NAMESPACE)
                .bind::<Integer, _>(limit)
                .get_result::<Slot>(conn)
                .optional()?;
                if let Some(sender) = ready.take() {
                    match slot {
                        Some(slot) if slot.slot > 0 => {
                            if sender.send(Ok(())).is_ok() {
                                let _ = release_rx.blocking_recv();
                            }
                        }
                        _ => { let _ = sender.send(Err(ClaimError::Full)); }
                    }
                }
                Ok(())
            })
        })();
        if result.is_err() {
            if let Some(sender) = ready.take() {
                let _ = sender.send(Err(ClaimError::Unavailable));
            }
        }
    });
    let acquired = tokio::time::timeout(ACQUIRE_TIMEOUT, ready_rx).await
        .map_err(|_| ClaimError::Unavailable)?
        .map_err(|_| ClaimError::Unavailable)?;
    acquired?;
    Ok(Claim { _release: release })
}
