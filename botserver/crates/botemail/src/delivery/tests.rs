//! The "mail down" path of [#3163] is exercised with a fake transport.
//!
//! No test here opens a socket, resolves a name or talks to a mail server: the
//! transport answers what the test decides, and the spool is a temporary
//! directory. What is asserted is the behaviour a turn depends on — the message
//! survives, the bounce does not raise, the retry is bounded.

use super::spool::file_key;
use super::{
    deliver, drain_due, DeliveryFailure, DeliveryOutcome, DeliveryPolicy, MailSpool, MailTransport,
    OutboundEnvelope,
};
use std::cell::RefCell;

/// A transport that answers a scripted list of results, then repeats one answer
/// (or accepts, when no repeat is armed).
pub(super) struct FakeTransport {
    script: RefCell<Vec<Result<(), DeliveryFailure>>>,
    repeat: Option<DeliveryFailure>,
    calls: RefCell<usize>,
}

impl FakeTransport {
    pub(super) fn answering(answers: Vec<Result<(), DeliveryFailure>>) -> Self {
        Self {
            script: RefCell::new(answers),
            repeat: None,
            calls: RefCell::new(0),
        }
    }

    /// Every submission fails the same way.
    pub(super) fn always(answer: DeliveryFailure) -> Self {
        Self {
            script: RefCell::new(Vec::new()),
            repeat: Some(answer),
            calls: RefCell::new(0),
        }
    }

    /// Every submission is accepted.
    pub(super) fn accepting() -> Self {
        Self::answering(Vec::new())
    }

    pub(super) fn calls(&self) -> usize {
        *self.calls.borrow()
    }
}

impl MailTransport for FakeTransport {
    fn submit(&self, _envelope: &OutboundEnvelope, _raw: &[u8]) -> Result<(), DeliveryFailure> {
        *self.calls.borrow_mut() += 1;
        let mut script = self.script.borrow_mut();
        if !script.is_empty() {
            return script.remove(0);
        }
        match &self.repeat {
            Some(failure) => Err(failure.clone()),
            None => Ok(()),
        }
    }
}

pub(super) fn envelope(id: &str) -> OutboundEnvelope {
    OutboundEnvelope {
        message_id: format!("<{id}@example.org>"),
        from: "postmaster@example.org".to_string(),
        recipients: vec!["customer@example.net".to_string()],
        account_id: "11111111-1111-1111-1111-111111111111".to_string(),
    }
}

pub(super) fn temp_spool() -> (tempfile::TempDir, MailSpool) {
    let dir = tempfile::tempdir().expect("temp dir");
    let spool = MailSpool::new(dir.path().join("outbound-queue"));
    (dir, spool)
}

#[test]
fn a_transient_failure_keeps_the_message_and_reports_a_queue() {
    let (_dir, spool) = temp_spool();
    let transport =
        FakeTransport::always(DeliveryFailure::Transient("connection refused".to_string()));
    let message = envelope("queued-1");

    let outcome = deliver(
        &spool,
        &transport,
        &message,
        b"Subject: hello\r\n\r\nbody\r\n",
        DeliveryPolicy::default(),
        1_700_000_000,
    )
    .expect("the spool is writable");

    match &outcome {
        DeliveryOutcome::Queued {
            attempt,
            next_attempt_epoch,
        } => {
            assert_eq!(*attempt, 1);
            assert!(
                *next_attempt_epoch > 1_700_000_000,
                "the retry is in the future"
            );
        }
        other => panic!("a refused connection must queue, got {other:?}"),
    }
    assert!(outcome.is_queued());
    assert_eq!(spool.depth(), 1, "nothing is lost while the relay is down");

    let entry = spool.entry(&message.message_id).expect("the entry is kept");
    assert_eq!(entry.attempts, 1);
    assert!(entry.last_error.contains("connection refused"));
    let raw = spool.raw(&message.message_id).expect("the body is kept");
    assert_eq!(raw, b"Subject: hello\r\n\r\nbody\r\n");
}

#[test]
fn the_spool_outlives_the_process_that_accepted_the_message() {
    let (_dir, spool) = temp_spool();
    let message = envelope("durable-1");
    spool
        .enqueue(&message, b"raw", 1_700_000_000)
        .expect("enqueue");

    // A fresh value over the same directory is what a restarted process sees.
    let reopened = MailSpool::new(spool.root().to_path_buf());
    assert_eq!(reopened.depth(), 1);
    let entry = reopened.entry(&message.message_id).expect("entry");
    assert_eq!(entry.from, message.from);
    assert_eq!(entry.recipients, message.recipients);
}

#[test]
fn the_retry_after_recovery_delivers_and_empties_the_spool() {
    let (_dir, spool) = temp_spool();
    let message = envelope("recovers-1");

    let down = FakeTransport::always(DeliveryFailure::Transient("relay restarting".to_string()));
    let first = deliver(
        &spool,
        &down,
        &message,
        b"raw",
        DeliveryPolicy::default(),
        1_700_000_000,
    )
    .expect("queued");
    assert!(first.is_queued());

    let up = FakeTransport::answering(vec![Ok(())]);
    let second = deliver(
        &spool,
        &up,
        &message,
        b"raw",
        DeliveryPolicy::default(),
        1_700_000_031,
    )
    .expect("second attempt");
    assert!(second.is_delivered(), "the relay is back: {second:?}");
    assert_eq!(up.calls(), 1);
    assert_eq!(spool.depth(), 0, "a delivered message leaves the queue");
}

#[test]
fn a_permanent_bounce_is_dead_lettered_and_never_raises() {
    let (_dir, spool) = temp_spool();
    let transport = FakeTransport::always(DeliveryFailure::Permanent(
        "550 5.1.1 unknown recipient".to_string(),
    ));
    let message = envelope("bounces-1");

    let outcome = deliver(
        &spool,
        &transport,
        &message,
        b"raw",
        DeliveryPolicy::default(),
        1_700_000_000,
    )
    .expect("a bounce is data, not a failure of the queue");

    match outcome {
        DeliveryOutcome::DeadLettered { reason } => {
            assert!(reason.contains("550"), "{reason}");
        }
        other => panic!("a permanent refusal must dead-letter, got {other:?}"),
    }
    assert_eq!(spool.depth(), 0);
    assert_eq!(spool.dead_depth(), 1);
    assert!(
        spool.root().join("dead").is_dir(),
        "the refused message is kept for inspection"
    );
}

// #3298 — the queue UI has to name the messages that will never be sent, not
// just count them: `dead_depth` alone cannot tell "two dead letters" from
// "the same one twice".
#[test]
fn dead_entries_names_every_refused_message_with_its_reason() {
    let (_dir, spool) = temp_spool();
    let refused = envelope("bounces-2");
    spool
        .enqueue(&refused, b"raw", 1_700_000_000)
        .expect("the spool is writable");
    spool
        .dead_letter(&refused.message_id, "550 5.1.1 unknown user", 1_700_000_060)
        .expect("the refusal is recorded");

    let dead = spool
        .dead_entries()
        .expect("the dead-letter directory is readable");

    assert_eq!(dead.len(), 1);
    assert_eq!(
        dead.len(),
        spool.dead_depth(),
        "the list and the count agree"
    );
    assert_eq!(dead[0].message_id, refused.message_id);
    assert_eq!(dead[0].recipients, refused.recipients);
    assert_eq!(dead[0].last_error, "550 5.1.1 unknown user");
    assert!(spool.entries().expect("the queue is readable").is_empty());
}

#[test]
fn the_attempt_budget_ends_in_the_dead_letter_directory() {
    let (_dir, spool) = temp_spool();
    let transport =
        FakeTransport::always(DeliveryFailure::Transient("try again later".to_string()));
    let policy = DeliveryPolicy {
        max_attempts: 2,
        base_backoff_secs: 1,
        max_backoff_secs: 4,
    };
    let message = envelope("budget-1");

    let mut now = 1_700_000_000;
    let first = deliver(&spool, &transport, &message, b"raw", policy, now).expect("queued");
    assert!(first.is_queued());
    now += policy.backoff_secs(1);
    let second = deliver(&spool, &transport, &message, b"raw", policy, now).expect("queued");
    assert!(second.is_queued());
    now += policy.backoff_secs(2);
    let third = deliver(&spool, &transport, &message, b"raw", policy, now).expect("dead letter");
    assert!(
        matches!(third, DeliveryOutcome::DeadLettered { .. }),
        "the budget must end in the dead-letter directory: {third:?}"
    );
    assert_eq!(transport.calls(), 2, "no attempt past the budget");
    assert_eq!(spool.dead_depth(), 1);
}

#[test]
fn the_backoff_grows_and_stops_at_its_ceiling() {
    let policy = DeliveryPolicy {
        max_attempts: 10,
        base_backoff_secs: 30,
        max_backoff_secs: 600,
    };
    assert_eq!(policy.backoff_secs(1), 30);
    assert_eq!(policy.backoff_secs(2), 60);
    assert_eq!(policy.backoff_secs(3), 120);
    assert_eq!(policy.backoff_secs(5), 480);
    assert_eq!(policy.backoff_secs(6), 600, "the ceiling is not exceeded");
    assert_eq!(policy.backoff_secs(50), 600);
}

#[test]
fn accepting_the_same_message_id_twice_stores_one_message() {
    let (_dir, spool) = temp_spool();
    let message = envelope("same-1");
    let first = spool
        .enqueue(&message, b"raw", 1_700_000_000)
        .expect("first");
    let second = spool
        .enqueue(&message, b"other bytes", 1_700_000_100)
        .expect("second");
    assert_eq!(first, second, "the stored entry is reused");
    assert_eq!(spool.depth(), 1, "a resend does not duplicate the message");
    assert_eq!(
        spool.raw(&message.message_id).expect("raw"),
        b"raw",
        "the first bytes win, so the Message-ID keeps its body"
    );
}

#[test]
fn two_message_ids_that_sanitize_alike_get_different_files() {
    let left = file_key("<a/b@example.org>");
    let right = file_key("<ab@example.org>");
    assert_ne!(left, right, "the digest keeps the ids apart");
    assert!(left.starts_with("ab"), "the readable part is kept: {left}");
    assert_eq!(file_key(" <a/b@example.org> "), left, "trimming is stable");
    assert!(file_key("").starts_with("message"));
}

#[test]
fn a_pass_only_attempts_entries_whose_backoff_elapsed() {
    let (_dir, spool) = temp_spool();
    let transport = FakeTransport::accepting();
    let policy = DeliveryPolicy::default();

    let due = envelope("due-1");
    let later = envelope("later-1");
    spool.enqueue(&due, b"raw due", 1_700_000_000).expect("due");
    spool
        .enqueue(&later, b"raw later", 1_700_000_000)
        .expect("later");
    spool
        .record_attempt(&later.message_id, 1, 1_700_000_900, "try again later")
        .expect("record");

    let summary = drain_due(&spool, &transport, policy, 1_700_000_010).expect("pass");
    assert_eq!(summary.delivered, 1);
    assert_eq!(summary.queued, 0);
    assert_eq!(summary.dead_lettered, 0);
    assert_eq!(spool.depth(), 1, "the entry in its backoff window stays");
    assert!(spool.entry(&later.message_id).is_some());
}

#[test]
fn a_pass_with_nothing_due_is_a_no_op() {
    let (_dir, spool) = temp_spool();
    let transport = FakeTransport::accepting();
    let summary = drain_due(&spool, &transport, DeliveryPolicy::default(), 1_700_000_000)
        .expect("an empty spool is not an error");
    assert!(summary.is_empty());
    assert_eq!(transport.calls(), 0);
}

#[test]
fn a_5xx_reply_is_permanent_and_a_4xx_reply_is_transient() {
    assert!(DeliveryFailure::classify_code(550, "unknown user").is_permanent());
    assert!(DeliveryFailure::classify_code(521, "no mailbox").is_permanent());
    assert!(!DeliveryFailure::classify_code(451, "try again").is_permanent());
    assert!(!DeliveryFailure::classify_code(421, "service not available").is_permanent());
    assert!(
        !DeliveryFailure::classify_code(0, "unreadable reply").is_permanent(),
        "an unknown code is retried instead of losing the message"
    );
}

#[test]
fn a_missing_body_is_reported_without_losing_the_entry() {
    let (_dir, spool) = temp_spool();
    let message = envelope("no-body-1");
    spool
        .enqueue(&message, b"raw", 1_700_000_000)
        .expect("enqueue");
    let body = spool
        .root()
        .join("queue")
        .join(format!("{}.eml", file_key(&message.message_id)));
    std::fs::remove_file(&body).expect("remove the body");
    assert!(
        spool.raw(&message.message_id).is_err(),
        "a missing body is an error, not a panic"
    );
    let transport = FakeTransport::accepting();
    let summary = drain_due(&spool, &transport, DeliveryPolicy::default(), 1_700_000_000)
        .expect("the pass survives a broken entry");
    assert!(summary.is_empty());
    assert_eq!(transport.calls(), 0, "a message without a body is not sent");
    assert!(spool.entry(&message.message_id).is_some());
}

#[test]
fn every_outcome_describes_itself_without_the_message() {
    assert_eq!(DeliveryOutcome::Delivered.describe(), "delivered");
    let queued = DeliveryOutcome::Queued {
        attempt: 3,
        next_attempt_epoch: 1_700_000_120,
    };
    assert!(queued.describe().contains("queued after attempt 3"));
    let dead = DeliveryOutcome::DeadLettered {
        reason: "550 unknown user".to_string(),
    };
    assert!(dead.describe().contains("550"));
    assert_eq!(
        envelope("label-1").label(),
        "<label-1@example.org> [1 recipients]"
    );
}

#[test]
fn the_root_of_a_spool_is_the_directory_it_was_built_with() {
    let (_dir, spool) = temp_spool();
    assert!(spool.root().ends_with("outbound-queue"));
}
