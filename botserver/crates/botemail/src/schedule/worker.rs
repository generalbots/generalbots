//! The poller behind #3805.
//!
//! Every [`TICK_SECONDS`] the task runs one [`run_due_once`] pass: claim the
//! rows whose instant arrived, then deliver each one through the composer's own
//! `deliver_request`. It starts beside the other boot jobs from
//! `routes::configure`, and is also started lazily by the first schedule
//! request so a long-lived process that booted before this feature still polls.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::Utc;

use super::{
    run_due_once, PgScheduleStore, ScheduleSender, ScheduledJob, CLAIM_BATCH, FIRST_DELAY_SECONDS,
    TICK_SECONDS,
};
use crate::models::AppState;
use crate::types::{EmailAttachment, SendEmailRequest};

static SCHEDULED: AtomicBool = AtomicBool::new(false);

struct WorkerGuard;

impl Drop for WorkerGuard {
    fn drop(&mut self) {
        SCHEDULED.store(false, Ordering::Release);
    }
}

/// Rebuild the composer payload from the stored row.
fn request_from_job(job: &ScheduledJob) -> Result<SendEmailRequest, String> {
    let attachments: Vec<EmailAttachment> = serde_json::from_str(&job.attachments_json)
        .map_err(|error| format!("stored attachments are unreadable: {error}"))?;
    Ok(SendEmailRequest {
        account_id: job.account_id.to_string(),
        to: job.to.clone(),
        cc: job.cc.clone(),
        bcc: job.bcc.clone(),
        subject: job.subject.clone(),
        body: job.body.clone(),
        is_html: job.is_html,
        in_reply_to: job.in_reply_to.clone(),
        references: job.references.clone(),
        attachments,
        track_opens: job.track_opens,
        tracking_disclosure: job.tracking_disclosure,
        notify_opens: job.notify_opens,
    })
}

/// Delivers a due job through `POST /api/email/send`'s implementation.
struct EmailSender {
    state: Arc<AppState>,
}

#[async_trait]
impl ScheduleSender for EmailSender {
    async fn send(&self, job: &ScheduledJob) -> Result<(), String> {
        let request = request_from_job(job)?;
        // A scheduled send has no live request headers; the XRM record falls
        // back to the stored account and the send path itself only needs the
        // caller id, which the job carries.
        let headers = axum::http::HeaderMap::new();
        let locale = botlib::i18n::locale_from_request(Some("en"), None);
        crate::handlers::messages::deliver_request(
            &self.state,
            job.user_id,
            &locale,
            &headers,
            request,
        )
        .await
        .map(|_message| ())
        .map_err(|error| error.0)
    }
}

/// Start the scheduled-mail poller once per process.
pub fn spawn(state: Arc<AppState>) -> Option<tokio::task::JoinHandle<()>> {
    SCHEDULED
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .ok()?;
    let guard = WorkerGuard;
    let handle = match tokio::runtime::Handle::try_current() {
        Ok(handle) => handle,
        Err(_) => {
            // Nothing to poll on; the guard re-arms the slot for a later call.
            drop(guard);
            return None;
        }
    };
    let pool = state.pool.clone();
    let sender = Arc::new(EmailSender { state });

    Some(handle.spawn(async move {
        let _guard = guard;
        let store = PgScheduleStore::new(pool);
        log::info!("Scheduled mail poller started (every {TICK_SECONDS}s)");
        tokio::time::sleep(Duration::from_secs(FIRST_DELAY_SECONDS)).await;
        loop {
            match run_due_once(&store, &*sender, Utc::now(), CLAIM_BATCH).await {
                Ok(0) => {}
                Ok(delivered) => {
                    log::info!("Scheduled mail: {delivered} message(s) delivered");
                }
                Err(error) => log::warn!("Scheduled mail poll failed: {error}"),
            }
            tokio::time::sleep(Duration::from_secs(TICK_SECONDS)).await;
        }
    }))
}
