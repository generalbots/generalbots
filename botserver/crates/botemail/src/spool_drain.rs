//! The periodic drain of the outbound mail spool (#3298).
//!
//! #3163 wrote a message to `data/email/outbound-queue/` when the relay refused
//! it and told the operator (`mail-ui-queued`) that it "will be sent
//! automatically" — but nothing ever called [`drain_due`]. The queue only grew:
//! each retry waited for a pass that did not exist, so a message accepted while
//! the relay was down was lost for good the moment the user closed the composer.
//!
//! This module is the missing caller. [`spawn`] starts a task beside the other
//! boot jobs; every [`TICK_SECONDS`] it runs one pass over the entries whose
//! backoff elapsed and submits each one **through the account that produced
//! it**: the spooled envelope carries `user_email_accounts.id`, the drain resolves
//! that row, builds the same transport `POST /api/email/send` builds
//! ([`crate::smtp_transport::build`]) and hands it to [`drain_due`] through a
//! [`TransportRouter`].
//!
//! The pass is idempotent by construction: it only looks at entries whose
//! `next_attempt_epoch` has elapsed, and a delivered entry leaves the queue, so
//! a second pass over an empty spool sends nothing (asserted in
//! `delivery::tests`).
//!
//! A permanent refusal (`550`, a closed account) is dead-lettered by
//! [`crate::delivery::deliver`] and the pass continues with the remaining messages, so one bad
//! recipient never blocks the rest of the queue.
//!
//! Replicas: the spool is a directory inside the stack, so two nodes that mount
//! the same volume could attempt the same entry in the same window. Nothing is
//! lost when that happens — both submit byte-identical bytes under the same
//! `Message-ID` (the recipient's deduplication key) and the second removal finds
//! the file already gone — but a leader guard is the correct fix once the spool
//! is shared on purpose (#3298, item 2).

use std::time::Duration;

use std::sync::atomic::{AtomicBool, Ordering};

use diesel::prelude::*;
use uuid::Uuid;

use botlib::db_pool::DbPool;

use crate::delivery::{
    drain_due, now_epoch, DeliveryFailure, DeliveryPolicy, DrainSummary, MailSpool, MailTransport,
    OutboundEnvelope, RoutedTransport, TransportRouter,
};
use crate::smtp_transport::{build, AccountMailer};

/// How often the spool is inspected. A queued message is due as soon as its
/// backoff elapsed, so this only bounds how late a retry can be.
pub const TICK_SECONDS: u64 = 60;

/// The first pass waits a minute, so boot work (migrations, Drive sync) is not
/// competing with mail delivery — the same choice the digest job makes.
const FIRST_DELAY_SECONDS: u64 = 60;

static SCHEDULED: AtomicBool = AtomicBool::new(false);

struct ScheduledDrain;

impl Drop for ScheduledDrain {
    fn drop(&mut self) {
        SCHEDULED.store(false, Ordering::Release);
    }
}

pub(crate) fn is_scheduled() -> bool {
    SCHEDULED.load(Ordering::Acquire)
}

/// Start one drain task for the stack's local spool.
pub fn spawn(pool: DbPool, spool: MailSpool) -> Option<tokio::task::JoinHandle<()>> {
    SCHEDULED
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .ok()?;
    let scheduled = ScheduledDrain;
    Some(tokio::spawn(async move {
        let _scheduled = scheduled;
        log::info!(
            "Mail spool drain started (every {TICK_SECONDS}s, spool {})",
            spool.root().display()
        );
        tokio::time::sleep(Duration::from_secs(FIRST_DELAY_SECONDS)).await;
        loop {
            let pool_for_pass = pool.clone();
            let spool_for_pass = spool.clone();
            let pass = tokio::task::spawn_blocking(move || {
                drain_once(
                    &pool_for_pass,
                    &spool_for_pass,
                    now_epoch(),
                    DeliveryPolicy::default(),
                )
            })
            .await;
            match pass {
                Ok(Ok(summary)) if !summary.is_empty() => log::info!(
                    "Mail spool drain: {} delivered, {} re-queued, {} dead-lettered",
                    summary.delivered,
                    summary.queued,
                    summary.dead_lettered
                ),
                Ok(Ok(_)) => {}
                Ok(Err(error)) => log::warn!("Mail spool drain failed: {error}"),
                Err(error) => log::warn!("Mail spool drain worker failed: {error}"),
            }
            tokio::time::sleep(Duration::from_secs(TICK_SECONDS)).await;
        }
    }))
}

/// One pass: submit everything that is due, then report what is still waiting.
///
/// Blocking (it holds a database connection and talks SMTP), so the task calls
/// it inside `spawn_blocking`.
pub fn drain_once(
    pool: &DbPool,
    spool: &MailSpool,
    now_epoch: i64,
    policy: DeliveryPolicy,
) -> Result<DrainSummary, String> {
    let router = AccountRouter { pool };
    let transport = RoutedTransport::new(&router);
    let summary = drain_due(spool, &transport, policy, now_epoch)?;

    // "Queued" must be observable: every message still on disk names the
    // attempt it is on and how long until the next one. A pass that changed
    // nothing says so at debug level, so a long backoff does not fill the log
    // with one identical line per tick.
    for entry in spool.entries()? {
        let wait = entry.next_attempt_epoch.saturating_sub(now_epoch).max(0);
        if summary.is_empty() {
            log::debug!(
                "Mail {} waits: attempt {}/{}, next in {wait}s",
                entry.message_id,
                entry.attempts,
                policy.max_attempts
            );
        } else {
            log::info!(
                "Mail {} waits: attempt {}/{} done, next in {wait}s, backoff {}s",
                entry.message_id,
                entry.attempts,
                policy.max_attempts,
                policy.backoff_secs(entry.attempts.saturating_add(1))
            );
        }
    }
    Ok(summary)
}

/// The SMTP row a retry authenticates with.
#[derive(Debug, QueryableByName)]
struct RelayRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    smtp_server: String,
    #[diesel(sql_type = diesel::sql_types::Integer)]
    smtp_port: i32,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    is_active: bool,
}

/// Builds the transport of the account behind each envelope.
struct AccountRouter<'a> {
    pool: &'a DbPool,
}

impl AccountRouter<'_> {
    /// The account id of `envelope`: the recorded one, or — for an entry
    /// accepted before #3298 — the active mailbox that owns the sender address.
    fn account_id(
        &self,
        conn: &mut diesel::PgConnection,
        envelope: &OutboundEnvelope,
    ) -> Result<Uuid, DeliveryFailure> {
        if let Ok(id) = Uuid::parse_str(envelope.account_id.trim()) {
            return Ok(id);
        }
        #[derive(QueryableByName)]
        struct IdRow {
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            id: Uuid,
        }
        diesel::sql_query(
            "SELECT id FROM user_email_accounts \
             WHERE is_active = true AND LOWER(email) = LOWER($1) \
             ORDER BY created_at LIMIT 1",
        )
        .bind::<diesel::sql_types::Text, _>(envelope.from.trim())
        .get_result::<IdRow>(conn)
        .map(|row| row.id)
        .map_err(|error| {
            // The message is kept in `dead/` with this reason rather than
            // retried forever against an account that is not there.
            DeliveryFailure::Permanent(format!(
                "no mail account produced {}: {error}",
                envelope.message_id
            ))
        })
    }
}

impl TransportRouter for AccountRouter<'_> {
    fn route(
        &self,
        envelope: &OutboundEnvelope,
    ) -> Result<Box<dyn MailTransport + '_>, DeliveryFailure> {
        let mut conn = self.pool.get().map_err(|error| {
            // The database is not the message's fault: it stays queued.
            DeliveryFailure::Transient(format!("database pool unavailable: {error}"))
        })?;

        let account_id = self.account_id(&mut conn, envelope)?;
        let relay = diesel::sql_query(
            "SELECT smtp_server, smtp_port, is_active FROM user_email_accounts WHERE id = $1",
        )
        .bind::<diesel::sql_types::Uuid, _>(account_id)
        .get_result::<RelayRow>(&mut conn)
        .map_err(|error| {
            DeliveryFailure::Permanent(format!("mail account {account_id} is gone: {error}"))
        })?;
        if !relay.is_active {
            return Err(DeliveryFailure::Permanent(format!(
                "mail account {account_id} is disabled"
            )));
        }

        // The same credential resolution the composer uses: a password row is
        // decrypted, an OAuth2 row is refreshed when its token expired.
        let credentials = crate::oauth::resolve_credentials(&mut conn, account_id).map_err(
            |error| {
                DeliveryFailure::Transient(format!(
                    "credentials of mail account {account_id} are unavailable: {error}"
                ))
            },
        )?;
        let oauth2 = credentials.is_oauth2();
        let mailer = build(
            &relay.smtp_server,
            relay.smtp_port,
            lettre::transport::smtp::authentication::Credentials::new(
                credentials.username,
                credentials.secret,
            ),
            oauth2,
        )
        .map_err(DeliveryFailure::Permanent)?;

        log::info!(
            "Mail {} retries through account {account_id} via {}:{}",
            envelope.message_id,
            relay.smtp_server,
            relay.smtp_port
        );
        Ok(Box::new(AccountMailer::new(mailer)))
    }
}
