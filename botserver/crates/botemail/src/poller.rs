//! Background IMAP sync worker for the unified inbox.
//!
//! The worker polls every active `user_email_accounts` row on a fixed
//! interval, connects to each mailbox over IMAPS, fetches INBOX messages
//! newer than the last synced UID and writes them into `email_messages`.
//! Inserts are UID-deduped per account so a repeated pass is idempotent even
//! if the mailbox changes between passes.

use diesel::prelude::*;
use diesel::sql_types::{Integer, Text, Uuid as SqlUuid};
use log::{debug, info, warn};
use std::time::{Duration, Instant};
use uuid::Uuid;

use crate::backoff::{is_due, record_failure, record_success, CIRCUIT_OPEN_AFTER};
use crate::models::DbPool;
use crate::poller_fetch::fetch_and_store;

/// Delay between full sync passes over all active accounts.
const SYNC_INTERVAL_SECS: u64 = 300;

/// Registers the background poller with the tokio runtime. The spawned task
/// keeps running for the lifetime of the process and never blocks request
/// handling.
pub fn spawn_imap_sync_worker(pool: DbPool) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(SYNC_INTERVAL_SECS));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            interval.tick().await;
            if let Err(e) = sync_all_accounts(&pool).await {
                warn!("IMAP sync pass failed: {e}");
            }
        }
    });
    info!("IMAP sync worker started (interval {SYNC_INTERVAL_SECS}s)");
}

#[derive(Debug, QueryableByName)]
pub(crate) struct SyncAccount {
    #[diesel(sql_type = SqlUuid)]
    pub(crate) id: Uuid,
    /// Owner of the mailbox: the only source of the tenant scope an inbound
    /// scheduling reply is applied in (#3117).
    #[diesel(sql_type = SqlUuid)]
    pub(crate) user_id: Uuid,
    #[diesel(sql_type = Text)]
    pub(crate) imap_server: String,
    #[diesel(sql_type = Integer)]
    pub(crate) imap_port: i32,
    #[diesel(sql_type = Text)]
    pub(crate) username: String,
}

/// One-shot mailbox synchronization for the standalone Mail role / retry path.
pub async fn sync_accounts_once(pool: &DbPool) -> Result<(), String> {
    sync_all_accounts(pool).await
}

async fn sync_all_accounts(pool: &DbPool) -> Result<(), String> {
    let closure_pool = pool.clone();
    let accounts = tokio::task::spawn_blocking(move || {
        let mut conn = closure_pool
            .get()
            .map_err(|e| format!("DB pool error: {e}"))?;
        diesel::sql_query(
            // The stored credential is not read here: the worker authenticates
            // through `imap_auth::resolve_imap_auth`, which resolves a password
            // or a bearer token and refreshes the latter when it has expired.
            "SELECT id, user_id, imap_server, imap_port, username \
             FROM user_email_accounts WHERE is_active = true",
        )
        .load::<SyncAccount>(&mut conn)
        .map_err(|e| format!("Failed to load email accounts: {e}"))
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))??;

    let now = Instant::now();
    let (due, parked): (Vec<_>, Vec<_>) =
        accounts.iter().partition(|account| is_due(account.id, now));
    if !parked.is_empty() {
        debug!(
            "IMAP sync: {} account(s) waiting out an error backoff",
            parked.len()
        );
    }

    for account in due {
        match sync_account(pool.clone(), account).await {
            Ok(()) => {
                record_success(account.id);
                record_sync_outcome(pool, account.id, None).await;
            }
            Err(e) => {
                let (failures, delay) = record_failure(account.id, Instant::now());
                if failures == 1 || failures == CIRCUIT_OPEN_AFTER {
                    // One line per state change, never one per attempt: the
                    // mailbox is refused / the breaker opened. Later retries
                    // stay at debug level until the account recovers.
                    warn!(
                        "IMAP sync for account {} failed (attempt {failures}, next in {}s): {e}",
                        account.id,
                        delay.as_secs()
                    );
                } else {
                    debug!(
                        "IMAP sync for account {} failed (attempt {failures}, next in {}s): {e}",
                        account.id,
                        delay.as_secs()
                    );
                }
                record_sync_outcome(pool, account.id, Some(&e)).await;
            }
        }
    }
    Ok(())
}

/// Records the outcome of a sync pass on the account row.
///
/// Without this the Mail application cannot tell an unreachable mailbox from an
/// empty one: the failure existed only as a warning in the server log.
pub(crate) async fn record_sync_outcome(pool: &DbPool, account_id: Uuid, error: Option<&str>) {
    let pool = pool.clone();
    let error = error.map(str::to_string);

    let handle = tokio::task::spawn_blocking(move || -> Result<(), String> {
        let mut conn = pool.get().map_err(|e| format!("DB pool error: {e}"))?;
        let outcome = match error {
            Some(message) => diesel::sql_query(
                "UPDATE user_email_accounts SET last_error = $1, last_error_at = now() \
                 WHERE id = $2",
            )
            .bind::<Text, _>(message)
            .bind::<SqlUuid, _>(account_id)
            .execute(&mut conn),
            None => diesel::sql_query(
                "UPDATE user_email_accounts SET last_sync_at = now(), last_error = NULL, \
                 last_error_at = NULL WHERE id = $1",
            )
            .bind::<SqlUuid, _>(account_id)
            .execute(&mut conn),
        };
        outcome
            .map(|_| ())
            .map_err(|e| format!("Failed to record the sync outcome: {e}"))
    })
    .await;

    match handle {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            botlog::safe_warn!("Sync outcome for account {account_id} was not recorded: {e}")
        }
        Err(e) => botlog::safe_warn!("Sync outcome task for account {account_id} failed: {e}"),
    }
}

pub(crate) async fn sync_account(pool: DbPool, account: &SyncAccount) -> Result<(), String> {
    // INBOX is the mandatory folder: its failure means the account is
    // unreachable and has to be reported on the account row.
    let inserted = sync_folder(pool.clone(), account, "INBOX", "INBOX", true).await?;
    if inserted > 0 {
        info!(
            "IMAP sync for account {} inserted {inserted} inbox messages",
            account.id
        );
    }

    // #3075 — Sent mail lives in its own mailbox. It was never read, so a
    // message sent from another client stayed invisible in the Mail app. A
    // failure here must not fail the pass: the inbox sync already succeeded.
    // Sent copies are outbound, so they carry no guest answer to apply.
    let inserted = sync_folder(
        pool,
        account,
        crate::imap_folders::SENT_MAILBOX,
        crate::imap_folders::SENT_FOLDER,
        false,
    )
    .await;
    match inserted {
        Ok(sent) if sent > 0 => {
            info!(
                "IMAP sync for account {} inserted {sent} sent messages",
                account.id
            );
        }
        Ok(_) => {}
        Err(e) => botlog::safe_warn!(
            "IMAP sync of {} for account {} failed: {e}",
            crate::imap_folders::SENT_MAILBOX,
            account.id
        ),
    }
    Ok(())
}

/// Reads one mailbox into `email_messages`, storing it under the canonical
/// `folder` id (the Sent view queries `Sent`, not the IMAP mailbox name).
///
/// `apply_replies` makes inbound scheduling answers effective: the inbox carries
/// the guest's `METHOD:REPLY` message, Sent copies carry none (#3117).
async fn sync_folder(
    pool: DbPool,
    account: &SyncAccount,
    mailbox: &str,
    folder: &str,
    apply_replies: bool,
) -> Result<usize, String> {
    let owned = SyncAccount {
        id: account.id,
        user_id: account.user_id,
        imap_server: account.imap_server.clone(),
        imap_port: account.imap_port,
        username: account.username.clone(),
    };
    let mailbox = mailbox.to_string();
    let folder = folder.to_string();
    tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|e| format!("DB pool error: {e}"))?;
        fetch_and_store(&mut conn, &owned, &mailbox, &folder, apply_replies)
    })
    .await
    .map_err(|e| format!("IMAP task join error: {e}"))?
}
