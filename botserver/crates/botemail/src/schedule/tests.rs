//! Offline tests for the #3805 scheduling contract.
//!
//! The claim/send/cancel rules are exercised against an in-memory store that
//! implements the same trait the PostgreSQL store does. What is asserted is the
//! behaviour the issue requires: a due job goes out once, concurrent claimants
//! cannot both send, a cancel removes the job before it is claimed, and a time
//! in the past is refused.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::Duration;
use uuid::Uuid;

use super::*;

struct MemoryJob {
    job: ScheduledJob,
    scheduled_at: chrono::DateTime<chrono::Utc>,
    status: &'static str,
    claimed: bool,
    sent_at: Option<chrono::DateTime<chrono::Utc>>,
    error: Option<String>,
}

/// A store with the same claim semantics as the SQL one: claim and status
/// changes happen under one lock, so a claim is atomic.
struct MemoryStore {
    jobs: Mutex<Vec<MemoryJob>>,
}

impl MemoryStore {
    fn new() -> Self {
        Self {
            jobs: Mutex::new(Vec::new()),
        }
    }

    fn seed(&self, job: ScheduledJob, scheduled_at: chrono::DateTime<chrono::Utc>) {
        self.lock().push(MemoryJob {
            job,
            scheduled_at,
            status: "pending",
            claimed: false,
            sent_at: None,
            error: None,
        });
    }

    fn status(&self, id: Uuid) -> String {
        self.lock()
            .iter()
            .find(|row| row.job.id == id)
            .map(|row| row.status.to_string())
            .unwrap_or_else(|| "missing".to_string())
    }

    fn was_marked_sent(&self, id: Uuid) -> bool {
        self.lock()
            .iter()
            .any(|row| row.job.id == id && row.sent_at.is_some())
    }

    fn failure(&self, id: Uuid) -> Option<String> {
        self.lock()
            .iter()
            .find(|row| row.job.id == id)
            .and_then(|row| row.error.clone())
    }

    fn attempts(&self, id: Uuid) -> i32 {
        self.lock()
            .iter()
            .find(|row| row.job.id == id)
            .map(|row| row.job.attempts)
            .unwrap_or(-1)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<MemoryJob>> {
        match self.jobs.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

impl ScheduleStore for MemoryStore {
    fn claim_due(
        &self,
        now: chrono::DateTime<chrono::Utc>,
        limit: i64,
    ) -> Result<Vec<ScheduledJob>, String> {
        let mut rows = self.lock();
        let mut claimed = Vec::new();
        for row in rows.iter_mut() {
            if claimed.len() as i64 >= limit {
                break;
            }
            if row.status == "pending" && !row.claimed && row.scheduled_at <= now {
                row.claimed = true;
                row.job.attempts += 1;
                claimed.push(row.job.clone());
            }
        }
        Ok(claimed)
    }

    fn mark_sent(
        &self,
        id: Uuid,
        now: chrono::DateTime<chrono::Utc>,
    ) -> Result<(), String> {
        if let Some(row) = self.lock().iter_mut().find(|row| row.job.id == id) {
            if row.status == "pending" {
                row.status = "sent";
                row.claimed = false;
                row.sent_at = Some(now);
            }
        }
        Ok(())
    }

    fn mark_failed(&self, id: Uuid, error: &str) -> Result<(), String> {
        if let Some(row) = self.lock().iter_mut().find(|row| row.job.id == id) {
            if row.status == "pending" {
                row.status = "failed";
                row.claimed = false;
                row.error = Some(error.to_string());
            }
        }
        Ok(())
    }

    fn cancel(&self, id: Uuid, user_id: Uuid) -> Result<bool, String> {
        for row in self.lock().iter_mut() {
            if row.job.id == id && row.job.user_id == user_id {
                if row.status == "pending" && !row.claimed {
                    row.status = "cancelled";
                    return Ok(true);
                }
                return Ok(false);
            }
        }
        Ok(false)
    }
}

/// Counts deliveries and refuses a row without a mailbox, like the real sender.
struct CountingSender {
    sent: AtomicUsize,
}

impl CountingSender {
    fn new() -> Self {
        Self {
            sent: AtomicUsize::new(0),
        }
    }

    fn count(&self) -> usize {
        self.sent.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl ScheduleSender for CountingSender {
    async fn send(&self, job: &ScheduledJob) -> Result<(), String> {
        if job.account_id.is_nil() {
            return Err("scheduled mail has no account".to_string());
        }
        self.sent.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

fn job_due_at(
    instant: chrono::DateTime<chrono::Utc>,
) -> (ScheduledJob, chrono::DateTime<chrono::Utc>) {
    let job = ScheduledJob {
        id: Uuid::new_v4(),
        user_id: Uuid::new_v4(),
        account_id: Uuid::new_v4(),
        to: "recipient@example.com".to_string(),
        cc: None,
        bcc: None,
        subject: "Later".to_string(),
        body: "<p>Later</p>".to_string(),
        is_html: true,
        attachments_json: "[]".to_string(),
        in_reply_to: None,
        references: None,
        track_opens: false,
        tracking_disclosure: false,
        notify_opens: false,
        attempts: 0,
    };
    (job, instant)
}

#[tokio::test]
async fn due_job_sends_once() {
    let now = chrono::Utc::now();
    let (job, at) = job_due_at(now - Duration::seconds(5));
    let id = job.id;
    let store = Arc::new(MemoryStore::new());
    store.seed(job, at);
    let sender = Arc::new(CountingSender::new());

    assert_eq!(run_due_once(&*store, &*sender, now, CLAIM_BATCH).await, Ok(1));
    // A second pass finds nothing due: the job is no longer pending.
    assert_eq!(run_due_once(&*store, &*sender, now, CLAIM_BATCH).await, Ok(0));

    assert_eq!(sender.count(), 1);
    assert_eq!(store.status(id), "sent");
    assert!(store.was_marked_sent(id));
    assert_eq!(store.failure(id), None);
}

#[tokio::test]
async fn concurrent_claims_send_once() {
    let now = chrono::Utc::now();
    let (job, at) = job_due_at(now - Duration::seconds(5));
    let id = job.id;
    let store = Arc::new(MemoryStore::new());
    store.seed(job, at);
    let sender = Arc::new(CountingSender::new());

    let mut workers = Vec::new();
    for _ in 0..4 {
        let store = Arc::clone(&store);
        let sender = Arc::clone(&sender);
        workers.push(tokio::spawn(async move {
            run_due_once(&*store, &*sender, now, CLAIM_BATCH).await
        }));
    }

    let mut delivered = 0;
    for worker in workers {
        let outcome = worker.await;
        assert!(matches!(&outcome, Ok(Ok(_))), "a claim pass failed");
        if let Ok(Ok(count)) = outcome {
            delivered += count;
        }
    }

    assert_eq!(delivered, 1);
    assert_eq!(sender.count(), 1);
    assert_eq!(store.status(id), "sent");
}

#[tokio::test]
async fn cancel_prevents_send() {
    let now = chrono::Utc::now();
    let (job, at) = job_due_at(now - Duration::seconds(5));
    let id = job.id;
    let user_id = job.user_id;
    let store = Arc::new(MemoryStore::new());
    store.seed(job, at);
    let sender = Arc::new(CountingSender::new());

    assert_eq!(store.cancel(id, user_id), Ok(true));
    assert_eq!(store.cancel(id, user_id), Ok(false));

    assert_eq!(run_due_once(&*store, &*sender, now, CLAIM_BATCH).await, Ok(0));
    assert_eq!(sender.count(), 0);
    assert_eq!(store.status(id), "cancelled");
}

#[tokio::test]
async fn future_job_waits_for_its_instant() {
    let now = chrono::Utc::now();
    let (job, at) = job_due_at(now + Duration::minutes(10));
    let id = job.id;
    let store = Arc::new(MemoryStore::new());
    store.seed(job, at);
    let sender = Arc::new(CountingSender::new());

    assert_eq!(run_due_once(&*store, &*sender, now, CLAIM_BATCH).await, Ok(0));
    assert_eq!(sender.count(), 0);
    assert_eq!(store.status(id), "pending");

    let later = now + Duration::minutes(11);
    assert_eq!(
        run_due_once(&*store, &*sender, later, CLAIM_BATCH).await,
        Ok(1)
    );
    assert_eq!(sender.count(), 1);
    assert_eq!(store.status(id), "sent");
}

/// A send that fails must leave the job failed, with the attempt counted.
struct FailingSender;

#[async_trait]
impl ScheduleSender for FailingSender {
    async fn send(&self, job: &ScheduledJob) -> Result<(), String> {
        let id = job.id;
        Err(format!("relay refused {id}"))
    }
}

#[tokio::test]
async fn failed_send_is_recorded_with_attempt() {
    let now = chrono::Utc::now();
    let (job, at) = job_due_at(now - Duration::seconds(5));
    let id = job.id;
    let store = Arc::new(MemoryStore::new());
    store.seed(job, at);
    let sender = FailingSender;

    assert_eq!(
        run_due_once(&*store, &sender, now, CLAIM_BATCH).await,
        Ok(0)
    );
    assert_eq!(store.status(id), "failed");
    assert!(store.failure(id).is_some());
    assert_eq!(store.attempts(id), 1);
}

#[test]
fn past_schedule_is_rejected() {
    let now = chrono::Utc::now();
    let past = (now - Duration::seconds(1)).to_rfc3339();
    assert!(parse_scheduled_at(&past, now).is_err());
    assert!(parse_scheduled_at("not-a-time", now).is_err());
    assert!(parse_scheduled_at("   ", now).is_err());

    let future = (now + Duration::minutes(5)).to_rfc3339();
    let parsed = parse_scheduled_at(&future, now);
    assert!(parsed.is_ok());
    assert!(parsed.map(|value| value > now).unwrap_or(false));
}
