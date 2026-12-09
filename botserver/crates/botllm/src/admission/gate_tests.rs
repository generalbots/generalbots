use super::*;
use crate::admission::context::CallContext;
use crate::admission::policy::{AdmissionPolicy, QueueNotice, WorkClass};
use crate::admission::refusal::RefusalReason;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn policy(
    slots: usize,
    interactive_queue: usize,
    agent_queue: usize,
    wait_ms: u64,
) -> AdmissionPolicy {
    AdmissionPolicy::new(
        slots,
        interactive_queue,
        agent_queue,
        Duration::from_millis(wait_ms),
        Duration::from_millis(wait_ms),
    )
}

fn interactive(tenant: &str) -> CallContext {
    CallContext::interactive(tenant)
}

async fn settle() {
    tokio::time::sleep(Duration::from_millis(30)).await;
}

#[tokio::test]
async fn an_idle_engine_admits_without_waiting() {
    let gate = LocalAdmission::with_policy(policy(1, 8, 8, 200));
    let first = gate.acquire(&interactive("alice")).await;
    assert!(first.is_ok(), "an idle single-slot engine must admit");
    if let Ok(permit) = first {
        assert_eq!(permit.class(), WorkClass::Interactive);
        assert_eq!(permit.waited_ms(), 0);
        let snapshot = gate.snapshot();
        assert_eq!(snapshot.slots, 1);
        assert_eq!(snapshot.interactive.active, 1);
        assert_eq!(snapshot.interactive.queued, 0);
        assert_eq!(snapshot.admitted_total, 1);
    }
    assert_eq!(gate.snapshot().interactive.active, 0);
}

#[tokio::test]
async fn a_full_queue_is_refused_with_queue_full() {
    let gate = Arc::new(LocalAdmission::with_policy(policy(1, 1, 1, 5_000)));
    let held = gate.acquire(&interactive("alice")).await;
    assert!(held.is_ok(), "the first request owns the only slot");

    let waiter = {
        let gate = Arc::clone(&gate);
        tokio::spawn(async move { gate.acquire(&interactive("bob")).await })
    };
    settle().await;
    assert_eq!(gate.snapshot().interactive.queued, 1);

    let refused = gate.acquire(&interactive("carol")).await;
    assert!(refused.is_err(), "a third request must not enter a queue of one");
    if let Err(error) = refused {
        assert_eq!(error.reason, RefusalReason::QueueFull);
        assert_eq!(error.class, WorkClass::Interactive);
        assert_eq!(error.queue_depth, 1);
        assert_eq!(error.http_status(), 429);
    }
    let snapshot = gate.snapshot();
    assert_eq!(snapshot.refused_total, 1);
    assert_eq!(snapshot.refused_queue_full, 1);
    assert_eq!(snapshot.refused_wait_timeout, 0);
    waiter.abort();
}

#[tokio::test]
async fn a_bounded_wait_times_out_with_a_typed_refusal() {
    let gate = Arc::new(LocalAdmission::with_policy(policy(1, 4, 4, 40)));
    let held = gate.acquire(&interactive("alice")).await;
    assert!(held.is_ok(), "alice owns the slot");

    let started = std::time::Instant::now();
    let refused = gate.acquire(&interactive("bob")).await;
    assert!(
        started.elapsed() >= Duration::from_millis(30),
        "the wait must last its deadline, not return at once"
    );
    if let Err(error) = refused {
        assert_eq!(error.reason, RefusalReason::WaitTimeout);
        assert_eq!(error.http_status(), 503);
        assert!(error.retry_after_ms >= 1);
    } else {
        panic!("a request with no free slot and no release must be refused");
    }
    let snapshot = gate.snapshot();
    assert_eq!(snapshot.interactive.queued, 0, "the waiter leaves the queue");
    assert_eq!(snapshot.refused_wait_timeout, 1);
    assert_eq!(snapshot.refused_queue_full, 0);
}

#[tokio::test]
async fn chat_is_admitted_before_a_waiting_agent() {
    let gate = Arc::new(LocalAdmission::with_policy(policy(1, 8, 8, 5_000)));
    let order = Arc::new(Mutex::new(Vec::<WorkClass>::new()));
    let held = gate.acquire(&interactive("alice")).await;
    assert!(held.is_ok(), "alice owns the slot");

    let agent = {
        let gate = Arc::clone(&gate);
        let order = Arc::clone(&order);
        tokio::spawn(async move {
            let permit = gate.acquire(&CallContext::agent()).await;
            if let Ok(permit) = permit {
                assert_eq!(permit.class(), WorkClass::Agent);
                if let Ok(mut order) = order.lock() {
                    order.push(WorkClass::Agent);
                }
                tokio::time::sleep(Duration::from_millis(15)).await;
            }
        })
    };
    settle().await;
    let chat = {
        let gate = Arc::clone(&gate);
        let order = Arc::clone(&order);
        tokio::spawn(async move {
            let permit = gate.acquire(&interactive("bob")).await;
            if let Ok(permit) = permit {
                assert_eq!(permit.class(), WorkClass::Interactive);
                if let Ok(mut order) = order.lock() {
                    order.push(WorkClass::Interactive);
                }
                tokio::time::sleep(Duration::from_millis(15)).await;
            }
        })
    };
    settle().await;
    let snapshot = gate.snapshot();
    assert_eq!(snapshot.agent.queued, 1);
    assert_eq!(snapshot.interactive.queued, 1);

    drop(held);
    settle().await;
    let order = match order.lock() {
        Ok(order) => order.clone(),
        Err(_) => Vec::new(),
    };
    assert_eq!(
        order,
        vec![WorkClass::Interactive, WorkClass::Agent],
        "a waiting person is served before agent work"
    );
    let _ = chat.await;
    let _ = agent.await;
}

#[tokio::test]
async fn a_single_tenant_cannot_take_every_slot() {
    let gate = Arc::new(LocalAdmission::with_policy(policy(2, 8, 8, 40)));
    let alice_first = gate.acquire(&interactive("alice")).await;
    assert!(alice_first.is_ok(), "alice may hold one slot of two");

    let alice_second = gate.acquire(&interactive("alice")).await;
    assert!(
        alice_second.is_err(),
        "one person must not hold both slots of the engine"
    );
    if let Err(error) = alice_second {
        assert_eq!(error.reason, RefusalReason::WaitTimeout);
    }

    let bob = gate.acquire(&interactive("bob")).await;
    assert!(bob.is_ok(), "another person gets the remaining slot");
}

#[tokio::test]
async fn agent_capacity_keeps_a_slot_for_chat() {
    let gate = Arc::new(LocalAdmission::with_policy(policy(2, 8, 8, 40)));
    let agent_one = gate.acquire(&CallContext::agent()).await;
    assert!(agent_one.is_ok(), "agent work may use one of two slots");

    let agent_two = gate.acquire(&CallContext::agent()).await;
    assert!(
        agent_two.is_err(),
        "agents may never occupy every slot of a multi-slot engine"
    );

    let chat = gate.acquire(&interactive("alice")).await;
    assert!(chat.is_ok(), "the reserved slot stays available for chat");
}

#[tokio::test]
async fn a_single_slot_engine_serves_agents_only_while_idle() {
    let gate = Arc::new(LocalAdmission::with_policy(policy(1, 8, 8, 40)));
    let chat = gate.acquire(&interactive("alice")).await;
    assert!(chat.is_ok(), "alice owns the slot");

    let agent = gate.acquire(&CallContext::agent()).await;
    assert!(
        agent.is_err(),
        "an agent must not queue ahead of a person on a single-slot engine"
    );
    if let Err(error) = agent {
        assert_eq!(error.reason, RefusalReason::WaitTimeout);
    }

    drop(chat);
    let agent = gate.acquire(&CallContext::agent()).await;
    assert!(agent.is_ok(), "an idle engine serves agent work");
}

#[tokio::test]
async fn cancelling_a_waiter_removes_it_from_the_queue() {
    let gate = Arc::new(LocalAdmission::with_policy(policy(1, 8, 8, 5_000)));
    let held = gate.acquire(&interactive("alice")).await;
    assert!(held.is_ok(), "alice owns the slot");

    let waiter = {
        let gate = Arc::clone(&gate);
        tokio::spawn(async move { gate.acquire(&interactive("bob")).await })
    };
    settle().await;
    assert_eq!(gate.snapshot().interactive.queued, 1);

    waiter.abort();
    let _ = waiter.await;
    settle().await;
    let snapshot = gate.snapshot();
    assert_eq!(snapshot.interactive.queued, 0, "a cancelled waiter is gone");
    assert_eq!(snapshot.refused_total, 0, "cancellation is not a refusal");
}

#[tokio::test]
async fn dropping_a_permit_after_a_cancel_frees_the_slot() {
    let gate = Arc::new(LocalAdmission::with_policy(policy(1, 8, 8, 5_000)));
    let holder = {
        let gate = Arc::clone(&gate);
        tokio::spawn(async move {
            let permit = gate.acquire(&interactive("alice")).await;
            if let Ok(permit) = permit {
                assert_eq!(permit.class(), WorkClass::Interactive);
                tokio::time::sleep(Duration::from_secs(30)).await;
            }
        })
    };
    settle().await;
    assert_eq!(gate.snapshot().interactive.active, 1);

    holder.abort();
    let _ = holder.await;
    settle().await;
    assert_eq!(
        gate.snapshot().interactive.active,
        0,
        "aborting a generation must release its slot"
    );
    let again = gate.acquire(&interactive("bob")).await;
    assert!(again.is_ok(), "the released slot is reusable");
}

#[tokio::test]
async fn queue_notices_report_waiting_and_admission() {
    let gate = Arc::new(LocalAdmission::with_policy(policy(1, 8, 8, 5_000)));
    let held = gate.acquire(&interactive("alice")).await;
    assert!(held.is_ok(), "alice owns the slot");

    let (notices_tx, mut notices_rx) = tokio::sync::mpsc::channel(8);
    let waiter = {
        let gate = Arc::clone(&gate);
        tokio::spawn(async move {
            let context = CallContext::interactive("bob").with_notices(notices_tx);
            gate.acquire(&context).await
        })
    };
    let waiting = tokio::time::timeout(Duration::from_millis(500), notices_rx.recv()).await;
    match waiting {
        Ok(Some(QueueNotice::Waiting { class, depth })) => {
            assert_eq!(class, WorkClass::Interactive);
            assert_eq!(depth, 1);
        }
        other => panic!("expected a waiting notice, got {other:?}"),
    }

    tokio::time::sleep(Duration::from_millis(5)).await;
    drop(held);
    let admitted = tokio::time::timeout(Duration::from_millis(500), notices_rx.recv()).await;
    match admitted {
        Ok(Some(QueueNotice::Admitted { class, waited_ms })) => {
            assert_eq!(class, WorkClass::Interactive);
            assert!(waited_ms >= 1, "a queued request reports its wait");
        }
        other => panic!("expected an admitted notice, got {other:?}"),
    }
    let permit = waiter.await;
    assert!(permit.is_ok(), "the waiting request is admitted once a slot frees");
    drop(permit);
    settle().await;
    let snapshot = gate.snapshot();
    assert!(snapshot.interactive.queue_wait_max_ms >= 1);
    assert!(snapshot.interactive.queue_wait_avg_ms >= 1);
}

#[tokio::test]
async fn a_soak_of_stopped_attempts_leaks_no_slot() {
    let gate = Arc::new(LocalAdmission::with_policy(policy(1, 16, 16, 5_000)));
    for _ in 0..50 {
        let held = gate.acquire(&interactive("holder")).await;
        assert!(held.is_ok(), "the holder takes the only slot");
        // A person sends a turn and stops it while it is still queued.
        let waiter = {
            let gate = Arc::clone(&gate);
            tokio::spawn(async move { gate.acquire(&interactive("stopped")).await })
        };
        tokio::time::sleep(Duration::from_millis(2)).await;
        waiter.abort();
        let _ = waiter.await;
        drop(held);
    }
    settle().await;
    let snapshot = gate.snapshot();
    assert_eq!(
        snapshot.interactive.active, 0,
        "no generation holds a slot after the soak"
    );
    assert_eq!(
        snapshot.interactive.queued, 0,
        "a stopped turn never stays in the queue"
    );
    assert_eq!(
        snapshot.admitted_total, 50,
        "only the holders were admitted; stops are not admissions"
    );
    assert_eq!(
        snapshot.refused_total, 0,
        "stopping a turn is not an admission refusal"
    );
    assert_eq!(
        snapshot.released_total, snapshot.admitted_total,
        "every permit granted during the soak was returned"
    );
    assert_eq!(
        snapshot.admitted_total - snapshot.released_total,
        (snapshot.interactive.active + snapshot.agent.active) as u64,
        "the permit ledger equals the slots in use"
    );
}

#[tokio::test]
async fn a_permit_reports_ttft_and_decode_throughput() {
    let gate = LocalAdmission::with_policy(policy(1, 8, 8, 200));
    let permit = gate.acquire(&interactive("alice")).await;
    assert!(permit.is_ok(), "an idle engine admits");
    let permit = match permit {
        Ok(permit) => permit,
        Err(error) => panic!("an idle engine must admit: {error}"),
    };
    assert_eq!(
        gate.snapshot().interactive.ttft_avg_ms,
        0,
        "nothing is measured before the first delta"
    );

    tokio::time::sleep(Duration::from_millis(20)).await;
    permit.observe_first_token();
    permit.observe_first_token();
    permit.observe_content_bytes(120);
    permit.observe_content_bytes(80);
    tokio::time::sleep(Duration::from_millis(40)).await;
    drop(permit);

    let snapshot = gate.snapshot();
    assert!(
        snapshot.interactive.ttft_avg_ms >= 20,
        "time to first token counts from admission, got {} ms",
        snapshot.interactive.ttft_avg_ms
    );
    assert!(
        snapshot.interactive.ttft_max_ms >= snapshot.interactive.ttft_avg_ms,
        "the maximum can never be below the average"
    );
    assert!(
        snapshot.interactive.decode_bytes_per_sec >= 1,
        "200 content bytes over ~40 ms of decode is a measurable rate"
    );
    assert_eq!(
        snapshot.agent.ttft_avg_ms, 0,
        "another class is not affected by this generation"
    );
}

#[tokio::test]
async fn the_stream_reports_its_first_delta_to_the_permit() {
    let gate = LocalAdmission::with_policy(policy(1, 8, 8, 200));
    let permit = match gate.acquire(&interactive("alice")).await {
        Ok(permit) => permit,
        Err(error) => panic!("an idle engine must admit: {error}"),
    };
    let (chunk_tx, chunk_rx) = tokio::sync::mpsc::channel(16);
    let (tx, mut rx) = tokio::sync::mpsc::channel(64);
    let frame = "data: {\"choices\":[{\"delta\":{\"content\":\"hello\"}}]}\n\n";
    if let Err(error) = chunk_tx.send(Ok(frame.as_bytes().to_vec())).await {
        panic!("chunk not queued: {error}");
    }
    drop(chunk_tx);

    let consumed =
        crate::openai_stream_sse::consume_sse_stream(chunk_rx, tx, "gpt-4o", Some(&permit)).await;
    assert!(consumed.is_ok(), "the stream consumes the content delta");
    assert_eq!(rx.recv().await.as_deref(), Some("hello"));

    tokio::time::sleep(Duration::from_millis(10)).await;
    drop(permit);
    let snapshot = gate.snapshot();
    // The decode rate is only non-zero when the gate saw both a first delta
    // and content bytes: this is the stream-to-gate wiring under test.
    assert!(
        snapshot.interactive.decode_bytes_per_sec > 0,
        "the content the stream emitted reaches the gate's decode rate"
    );
}

#[tokio::test]
async fn a_generation_without_content_reports_no_ttft() {
    let gate = LocalAdmission::with_policy(policy(1, 8, 8, 200));
    let permit = gate.acquire(&interactive("alice")).await;
    assert!(permit.is_ok(), "an idle engine admits");
    if let Ok(permit) = permit {
        tokio::time::sleep(Duration::from_millis(10)).await;
        drop(permit);
    }
    let snapshot = gate.snapshot();
    assert_eq!(
        snapshot.interactive.ttft_avg_ms, 0,
        "an attempt that emitted nothing has no time to first token"
    );
    assert_eq!(
        snapshot.interactive.decode_bytes_per_sec, 0,
        "no content means no decode throughput"
    );
    assert!(
        snapshot.interactive.completion_avg_ms >= 10,
        "the slot was held, so completion latency is still measured"
    );
}
