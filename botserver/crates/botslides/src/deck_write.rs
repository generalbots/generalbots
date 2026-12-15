//! Serialize the deck read-modify-write cycle across nodes sharing PostgreSQL.

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use axum::{http::StatusCode, Json};
use diesel::{prelude::*, sql_types::{BigInt, Bool}};
use tokio::sync::{oneshot, Mutex, MutexGuard};
use uuid::Uuid;

use crate::{storage::DriveOps, SlidesState};

const CLAIM_TIMEOUT: Duration = Duration::from_millis(750);
static LOCAL: LazyLock<[Mutex<()>; 64]> =
    LazyLock::new(|| std::array::from_fn(|_| Mutex::new(())));

type ApiError = (StatusCode, Json<serde_json::Value>);

pub(crate) struct DeckWriteGuard {
    _local: Option<MutexGuard<'static, ()>>,
    _release: Option<oneshot::Sender<()>>,
}

#[derive(QueryableByName)]
struct LockResult {
    #[diesel(sql_type = Bool)]
    acquired: bool,
}

fn busy() -> ApiError {
    (StatusCode::CONFLICT, Json(serde_json::json!({
        "code": "slides_deck_busy", "error": "Another deck update is in progress.", "retryable": true
    })))
}

fn unavailable() -> ApiError {
    (StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::json!({
        "code": "slides_lock_unavailable", "error": "Deck coordination is unavailable.", "retryable": true
    })))
}

fn deck_key(owner: &str, deck: &str) -> i64 {
    let identity = serde_json::json!(["gb.slides.deck-write", owner, deck]);
    let digest = Uuid::new_v5(&Uuid::NAMESPACE_OID, identity.to_string().as_bytes());
    let mut key = [0; 8];
    key.copy_from_slice(&digest.as_bytes()[..8]);
    i64::from_be_bytes(key)
}

pub(crate) async fn acquire<D: DriveOps>(
    state: &SlidesState<D>, owner: &str, deck: &str,
) -> Result<DeckWriteGuard, ApiError> {
    let key = deck_key(owner, deck);
    if !state.drive.as_ref().is_some_and(|drive| drive.uses_shared_deck_storage()) {
        let slot = (key as u64 % LOCAL.len() as u64) as usize;
        return Ok(DeckWriteGuard { _local: Some(LOCAL[slot].lock().await), _release: None });
    }

    let pool = Arc::clone(&state.conn);
    let (ready_tx, ready_rx) = oneshot::channel();
    let (release, release_rx) = oneshot::channel();
    tokio::task::spawn_blocking(move || {
        let mut ready = Some(ready_tx);
        let result = (|| -> diesel::QueryResult<()> {
            let mut conn = pool.get_timeout(CLAIM_TIMEOUT)
                .map_err(|_| diesel::result::Error::NotFound)?;
            conn.build_transaction().run(|conn| {
                // This short-lived transaction holds no application rows.
                // Keep its advisory lock until the Drive operation completes.
                diesel::sql_query("SET LOCAL idle_in_transaction_session_timeout = 0").execute(conn)?;
                diesel::sql_query("SET LOCAL statement_timeout = '700ms'").execute(conn)?;
                let LockResult { acquired } = diesel::sql_query(
                    "SELECT pg_try_advisory_xact_lock($1) AS acquired",
                )
                .bind::<BigInt, _>(key)
                .get_result(conn)?;
                if let Some(signal) = ready.take() {
                    if signal.send(Ok(acquired)).is_ok() && acquired {
                        let _ = release_rx.blocking_recv();
                    }
                }
                Ok(())
            })
        })();
        if result.is_err() {
            if let Some(signal) = ready.take() {
                let _ = signal.send(Err(()));
            }
        }
    });
    let acquired = tokio::time::timeout(CLAIM_TIMEOUT, ready_rx).await
        .map_err(|_| unavailable())?
        .map_err(|_| unavailable())?
        .map_err(|_| unavailable())?;
    if !acquired {
        return Err(busy());
    }
    Ok(DeckWriteGuard { _local: None, _release: Some(release) })
}
