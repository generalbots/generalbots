//! One-shot mailbox sync triggered from the Mail app (#3206).
//!
//! The background poller runs every five minutes, so a user who just fixed an
//! account would wait for the next pass. The list banner's Retry button runs
//! exactly one pass for that account and records the outcome on the row, so the
//! banner either disappears or states the remaining failure.

use diesel::prelude::*;
use diesel::sql_types::{Integer, Text, Uuid as SqlUuid};
use uuid::Uuid;

use crate::poller::{record_sync_outcome, sync_account, SyncAccount};
use crate::models::DbPool;

/// Syncs one account now: INBOX, then the Sent mailbox (fail-soft), and records
/// success/failure on `user_email_accounts`.
pub(crate) async fn sync_account_now(pool: &DbPool, account_id: Uuid) -> Result<(), String> {
    let pool_for_load = pool.clone();
    let account = tokio::task::spawn_blocking(move || {
        #[derive(QueryableByName)]
        struct AccountRow {
            #[diesel(sql_type = SqlUuid)]
            id: Uuid,
            #[diesel(sql_type = SqlUuid)]
            user_id: Uuid,
            #[diesel(sql_type = Text)]
            imap_server: String,
            #[diesel(sql_type = Integer)]
            imap_port: i32,
            #[diesel(sql_type = Text)]
            username: String,
        }

        let mut conn = pool_for_load
            .get()
            .map_err(|error| format!("DB pool error: {error}"))?;
        diesel::sql_query(
            "SELECT id, user_id, imap_server, imap_port, username \
             FROM user_email_accounts WHERE id = $1 AND is_active = true",
        )
        .bind::<SqlUuid, _>(account_id)
        .get_result::<AccountRow>(&mut conn)
        .optional()
        .map_err(|error| format!("Failed to load the mail account: {error}"))?
        .map(|row| SyncAccount {
            id: row.id,
            user_id: row.user_id,
            imap_server: row.imap_server,
            imap_port: row.imap_port,
            username: row.username,
        })
        .ok_or_else(|| "The mail account does not exist".to_string())
    })
    .await
    .map_err(|error| format!("Account load task failed: {error}"))??;

    match sync_account(pool.clone(), &account).await {
        Ok(()) => {
            record_sync_outcome(pool, account_id, None).await;
            Ok(())
        }
        Err(error) => {
            record_sync_outcome(pool, account_id, Some(&error)).await;
            Err(error)
        }
    }
}
