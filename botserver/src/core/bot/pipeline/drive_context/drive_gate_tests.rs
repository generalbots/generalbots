use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use super::*;

/// One fake object-store call that records how many run at the same time.
fn tracked(peak: &Arc<AtomicU64>, in_flight: &Arc<AtomicU64>) -> impl Future<Output = ()> + Send {
    let peak = peak.clone();
    let in_flight = in_flight.clone();
    async move {
        let now = in_flight.fetch_add(1, Ordering::SeqCst) + 1;
        peak.fetch_max(now, Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(20)).await;
        in_flight.fetch_sub(1, Ordering::SeqCst);
    }
}

#[tokio::test]
async fn the_gate_caps_concurrent_object_store_calls() {
    let gate = ObjectStoreGate::new(2);
    let in_flight = Arc::new(AtomicU64::new(0));
    let peak = Arc::new(AtomicU64::new(0));
    let calls = (0..6)
        .map(|_| tracked(&peak, &in_flight))
        .map(|call| gate.run(Duration::from_secs(5), Duration::from_secs(5), call));
    futures::future::join_all(calls).await;
    assert_eq!(
        peak.load(Ordering::SeqCst),
        2,
        "two permits, two calls at a time"
    );
    assert_eq!(in_flight.load(Ordering::SeqCst), 0, "every call returned");
    assert_eq!(gate.metrics().free, 2, "every permit came back");
}

#[tokio::test]
async fn a_turn_does_not_wait_forever_for_a_permit() {
    let gate = ObjectStoreGate::new(1);
    let held = gate.permits.acquire().await.ok();
    assert!(held.is_some(), "the only permit is taken");
    let outcome = gate
        .run(Duration::from_millis(10), Duration::from_secs(1), async {
            7
        })
        .await;
    assert!(matches!(outcome, Outcome::Busy));
    assert_eq!(gate.metrics().busy, 1);
    drop(held);
}

#[tokio::test]
async fn a_slow_call_is_cut_at_its_deadline_and_frees_its_permit() {
    let gate = ObjectStoreGate::new(2);
    let outcome = gate
        .run(Duration::from_secs(1), Duration::from_millis(10), async {
            tokio::time::sleep(Duration::from_secs(5)).await;
            1
        })
        .await;
    assert!(matches!(outcome, Outcome::Expired));
    assert_eq!(gate.metrics().expired, 1);
    assert_eq!(gate.metrics().free, 2, "a cut call releases its permit");
}

#[tokio::test]
async fn a_finished_call_passes_its_value_through() {
    let gate = ObjectStoreGate::new(1);
    let outcome = gate
        .run(Duration::from_secs(1), Duration::from_secs(1), async {
            "ok"
        })
        .await;
    let value = match outcome {
        Outcome::Done(value) => value,
        Outcome::Busy => "busy",
        Outcome::Expired => "expired",
    };
    assert_eq!(value, "ok");
    assert_eq!(gate.metrics().free, 1);
}
