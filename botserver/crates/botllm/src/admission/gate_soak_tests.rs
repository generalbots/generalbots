//! The permit ledger: every granted slot comes back, even mid-stream.
//!
//! `admitted_total - released_total` is the number of slots in use. A permit
//! that is granted and never dropped — because the turn was stopped, the socket
//! closed or the provider task was aborted while bytes were still arriving —
//! breaks that identity and starves the gate. These tests drive the real
//! acquire/drop path, including an abort in the middle of a stream, and assert
//! the ledger returns to zero.
//!
//! The same identity is what `scripts/soak_gate.py --llm-soak` checks against a
//! live server through `/ready` (`llm_admission.admitted_total` minus
//! `llm_admission.released_total`), so the unit test and the soak cover the same
//! invariant at two different levels.

use std::sync::Arc;
use std::time::Duration;

use crate::admission::context::CallContext;
use super::LocalAdmission;
use crate::admission::policy::AdmissionPolicy;

fn policy(slots: usize, interactive_queue: usize, agent_queue: usize) -> AdmissionPolicy {
    AdmissionPolicy::new(
        slots,
        interactive_queue,
        agent_queue,
        Duration::from_millis(5_000),
        Duration::from_millis(5_000),
    )
}

/// Slots the snapshot says are in use, straight from the queue state.
fn holding(snapshot: &super::AdmissionSnapshot) -> u64 {
    (snapshot.interactive.active + snapshot.agent.active) as u64
}

#[tokio::test]
async fn a_cancelled_mid_stream_generation_returns_its_permit() {
    let gate = Arc::new(LocalAdmission::with_policy(policy(1, 8, 8)));
    let (streaming_tx, mut streaming_rx) = tokio::sync::mpsc::channel(1);
    let turn = {
        let gate = Arc::clone(&gate);
        tokio::spawn(async move {
            let permit = match gate.acquire(&CallContext::interactive("alice")).await {
                Ok(permit) => permit,
                Err(error) => panic!("an idle engine must admit: {error}"),
            };
            // The first delta arrives, so this generation is past admission
            // and holding a real slot when it is stopped.
            tokio::time::sleep(Duration::from_millis(5)).await;
            permit.observe_first_token();
            permit.observe_content_bytes(32);
            // A measurable decode span, so the sample carries a rate as well
            // as a first-token latency.
            tokio::time::sleep(Duration::from_millis(20)).await;
            if streaming_tx.send(()).await.is_err() {
                return;
            }
            // A long answer, still streaming.
            tokio::time::sleep(Duration::from_secs(30)).await;
        })
    };

    assert!(
        streaming_rx.recv().await.is_some(),
        "the generation reached its first content delta"
    );
    let during = gate.snapshot();
    assert_eq!(during.interactive.active, 1, "the stream holds the only slot");
    assert_eq!(
        during.admitted_total - during.released_total,
        holding(&during),
        "while the stream runs, the ledger equals the slots in use"
    );

    // The person presses Stop / the socket closes: the consumer task is
    // aborted while the stream is mid-answer.
    turn.abort();
    let _ = turn.await;

    let after = gate.snapshot();
    assert_eq!(
        after.interactive.active, 0,
        "a generation cancelled mid-stream returns its slot"
    );
    assert_eq!(
        after.interactive.queued, 0,
        "a cancelled generation is not left waiting"
    );
    assert_eq!(
        after.admitted_total, 1,
        "only the cancelled generation was admitted"
    );
    assert_eq!(
        after.released_total, after.admitted_total,
        "the cancelled generation returned its permit"
    );
    assert!(
        after.interactive.ttft_avg_ms > 0,
        "the partial stream still reported its first delta before it was stopped"
    );
    assert!(
        after.interactive.decode_bytes_per_sec > 0,
        "the bytes the cancelled stream emitted are counted"
    );
    assert!(
        after.interactive.completion_max_ms < 5_000,
        "the cancelled attempt was released immediately, not at the deadline"
    );

    // The slot is reusable and the next turn does not queue behind the dead one.
    let next = gate.acquire(&CallContext::interactive("bob")).await;
    assert!(next.is_ok(), "the slot released by the cancel is reusable");
    drop(next);
    let done = gate.snapshot();
    assert_eq!(
        done.admitted_total - done.released_total,
        holding(&done),
        "the ledger stays balanced after the slot is reused"
    );
    assert_eq!(done.interactive.active, 0);
}

#[tokio::test]
async fn admit_stop_cycles_keep_the_permit_ledger_balanced() {
    let gate = LocalAdmission::with_policy(policy(2, 16, 16));
    let cycles = 25;
    for cycle in 0..cycles {
        let context = if cycle % 2 == 0 {
            CallContext::interactive("alice")
        } else {
            CallContext::agent()
        };
        let permit = match gate.acquire(&context).await {
            Ok(permit) => permit,
            Err(error) => panic!("cycle {cycle} must be admitted: {error}"),
        };
        permit.observe_first_token();
        permit.observe_content_bytes(16);
        drop(permit);

        let snapshot = gate.snapshot();
        assert_eq!(
            snapshot.admitted_total - snapshot.released_total,
            holding(&snapshot),
            "cycle {cycle}: a granted permit was neither released nor still held"
        );
        assert_eq!(snapshot.admitted_total, snapshot.released_total);
    }

    let snapshot = gate.snapshot();
    assert_eq!(snapshot.interactive.active, 0, "no chat slot is held");
    assert_eq!(snapshot.agent.active, 0, "no agent slot is held");
    assert_eq!(snapshot.interactive.queued + snapshot.agent.queued, 0);
    assert_eq!(
        snapshot.admitted_total, cycles,
        "every cycle was admitted exactly once"
    );
    assert_eq!(
        snapshot.released_total, cycles,
        "every admitted cycle was released exactly once"
    );
    assert_eq!(
        snapshot.refused_total, 0,
        "cycling the engine is not an admission refusal"
    );
}
