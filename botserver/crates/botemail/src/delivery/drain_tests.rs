//! The idle path of [#3298]: `drain_due` is now called by a boot task, so what
//! a pass does when it runs on its own — and runs again — is the behaviour the
//! ordered "will be sent automatically" message depends on.
//!
//! The order of the scenarios is the life of one queued message: the relay is
//! down (it stays), the pass repeats before the backoff (it sends nothing), the
//! relay is back (it is delivered once), the queue is empty (a pass is a no-op).
//! The remaining cases cover the two ways a message can leave the queue without
//! being delivered, and the router that picks the account's transport.

use super::tests::{envelope, FakeTransport};
use super::{
    drain_due, DeliveryFailure, DeliveryPolicy, MailSpool, MailTransport, OutboundEnvelope,
    RoutedTransport, TransportRouter,
};
use std::cell::RefCell;

/// Two attempts half a minute apart, no drift: the clock each pass uses is the
/// test's.
fn policy() -> DeliveryPolicy {
    DeliveryPolicy {
        max_attempts: 4,
        base_backoff_secs: 30,
        max_backoff_secs: 300,
    }
}

fn spool() -> (tempfile::TempDir, MailSpool) {
    super::tests::temp_spool()
}

fn envelope_to(id: &str, recipient: &str) -> OutboundEnvelope {
    let mut message = envelope(id);
    message.recipients = vec![recipient.to_string()];
    message
}

#[test]
fn a_queued_message_is_delivered_once_by_the_pass_that_finds_the_relay_back() {
    let (_dir, spool) = spool();
    let message = envelope("idle-1");
    spool
        .enqueue(&message, b"raw", 1_700_000_000)
        .expect("enqueue");

    // The relay is down for exactly one attempt, then answers.
    let transport = FakeTransport::answering(vec![Err(DeliveryFailure::Transient(
        "relay restarting".to_string(),
    ))]);

    let down = drain_due(&spool, &transport, policy(), 1_700_000_000).expect("first pass");
    assert_eq!(down.queued, 1, "the message waits for its backoff");
    assert_eq!(down.delivered, 0);
    assert_eq!(transport.calls(), 1, "one attempt was made");
    assert_eq!(spool.depth(), 1);

    // Idempotency: a pass before the backoff elapsed must not touch the relay.
    let early = drain_due(&spool, &transport, policy(), 1_700_000_029).expect("early pass");
    assert!(early.is_empty(), "nothing is due one second early");
    assert_eq!(transport.calls(), 1, "a second pass sends nothing");

    // The window elapsed: the message goes out, exactly once.
    let up = drain_due(&spool, &transport, policy(), 1_700_000_030).expect("second pass");
    assert_eq!(up.delivered, 1, "the relay is back: {up:?}");
    assert_eq!(up.queued, 0);
    assert_eq!(transport.calls(), 2, "one failed attempt and one delivery");
    assert_eq!(spool.depth(), 0, "a delivered message leaves the queue");

    // And the queue is empty, so the next tick is a no-op.
    let idle = drain_due(&spool, &transport, policy(), 1_700_000_100).expect("idle pass");
    assert!(idle.is_empty());
    assert_eq!(transport.calls(), 2, "an empty spool sends nothing");
}

#[test]
fn an_exhausted_message_ends_in_the_dead_letter_directory() {
    let (_dir, spool) = spool();
    let message = envelope("exhausted-1");
    spool
        .enqueue(&message, b"raw", 1_700_000_000)
        .expect("enqueue");
    let policy = DeliveryPolicy {
        max_attempts: 1,
        base_backoff_secs: 30,
        max_backoff_secs: 30,
    };
    let transport =
        FakeTransport::always(DeliveryFailure::Transient("try again later".to_string()));

    let first = drain_due(&spool, &transport, policy, 1_700_000_000).expect("first pass");
    assert_eq!(first.queued, 1);
    // The budget is spent, so the next pass dead-letters instead of retrying.
    let second = drain_due(&spool, &transport, policy, 1_700_000_030).expect("second pass");
    assert_eq!(second.dead_lettered, 1, "{second:?}");
    assert_eq!(spool.depth(), 0);
    assert_eq!(spool.dead_depth(), 1, "the refusal is kept for inspection");
    assert!(
        spool.root().join("dead").is_dir(),
        "a dead letter is a file an operator can read"
    );
}

/// A transport that refuses one recipient for good and accepts everyone else.
struct ContactTransport {
    calls: RefCell<usize>,
}

impl MailTransport for ContactTransport {
    fn submit(&self, message: &OutboundEnvelope, _raw: &[u8]) -> Result<(), DeliveryFailure> {
        *self.calls.borrow_mut() += 1;
        if message
            .recipients
            .iter()
            .any(|recipient| recipient == "unknown@example.net")
        {
            return Err(DeliveryFailure::Permanent(
                "550 5.1.1 unknown recipient".to_string(),
            ));
        }
        Ok(())
    }
}

#[test]
fn a_dead_letter_does_not_block_the_rest_of_the_queue() {
    let (_dir, spool) = spool();
    let good = envelope_to("a-good-1", "customer@example.net");
    let bad = envelope_to("b-bad-1", "unknown@example.net");
    spool.enqueue(&good, b"raw good", 1_700_000_000).expect("good");
    spool.enqueue(&bad, b"raw bad", 1_700_000_000).expect("bad");
    let transport = ContactTransport {
        calls: RefCell::new(0),
    };

    let pass = drain_due(&spool, &transport, policy(), 1_700_000_000).expect("pass");

    assert_eq!(pass.delivered, 1, "the good message still goes out: {pass:?}");
    assert_eq!(pass.dead_lettered, 1, "the bad one is dead-lettered");
    assert_eq!(*transport.calls.borrow(), 2, "both were attempted");
    assert_eq!(spool.depth(), 0, "one refusal does not hold the queue");
    assert_eq!(spool.dead_depth(), 1);
}

/// A transport borrowed from a per-account table, the shape the drain's
/// database-backed router returns.
struct BorrowedTransport<'a>(&'a FakeTransport);

impl MailTransport for BorrowedTransport<'_> {
    fn submit(&self, message: &OutboundEnvelope, raw: &[u8]) -> Result<(), DeliveryFailure> {
        self.0.submit(message, raw)
    }
}

/// Hands out the transport recorded for the message's account.
struct AccountRouter {
    first: (String, FakeTransport),
    second: (String, FakeTransport),
}

impl TransportRouter for AccountRouter {
    fn route(
        &self,
        message: &OutboundEnvelope,
    ) -> Result<Box<dyn MailTransport + '_>, DeliveryFailure> {
        for (account, transport) in [&self.first, &self.second] {
            if *account == message.account_id {
                return Ok(Box::new(BorrowedTransport(transport)));
            }
        }
        Err(DeliveryFailure::Permanent(format!(
            "mail account {} is gone",
            message.account_id
        )))
    }
}

#[test]
fn a_pass_submits_each_message_through_the_transport_of_its_own_account() {
    let (_dir, spool) = spool();
    let mut first = envelope("account-a-1");
    first.account_id = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa".to_string();
    let mut second = envelope("account-b-1");
    second.account_id = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb".to_string();
    let mut orphan = envelope("account-c-1");
    orphan.account_id = "cccccccc-cccc-cccc-cccc-cccccccccccc".to_string();
    for message in [&first, &second, &orphan] {
        spool.enqueue(message, b"raw", 1_700_000_000).expect("enqueue");
    }

    let router = AccountRouter {
        first: (first.account_id.clone(), FakeTransport::accepting()),
        second: (second.account_id.clone(), FakeTransport::accepting()),
    };
    let transport = RoutedTransport::new(&router);

    let pass = drain_due(&spool, &transport, policy(), 1_700_000_000).expect("pass");

    assert_eq!(pass.delivered, 2, "each account sends its own message");
    assert_eq!(pass.dead_lettered, 1, "an account that is gone is permanent");
    assert_eq!(router.first.1.calls(), 1);
    assert_eq!(router.second.1.calls(), 1);
    assert_eq!(spool.depth(), 0, "no message is stuck in the queue");
    assert_eq!(spool.dead_depth(), 1);
}

#[test]
fn the_account_that_produced_a_message_survives_the_restart() {
    let (_dir, spool) = spool();
    let message = envelope("keeps-account-1");
    spool
        .enqueue(&message, b"raw", 1_700_000_000)
        .expect("enqueue");

    // A fresh value over the same directory is what the drain task sees after
    // a restart: without the account it would guess the transport.
    let reopened = MailSpool::new(spool.root().to_path_buf());
    let entry = reopened.entry(&message.message_id).expect("entry");
    assert_eq!(entry.account_id, message.account_id);
}
