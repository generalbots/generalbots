//! One admitted generation: the slot it holds and what its stream reported.
//!
//! A permit is released by `Drop`, so a turn that ends normally, fails, times
//! out or is cancelled (user Stop, socket closed) always frees its slot. The
//! provider reports the first content delta and the emitted bytes through the
//! permit, which is how time-to-first-token and decode throughput reach the
//! gate without the gate ever reading a prompt.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use super::policy::WorkClass;
use super::state::{elapsed_ms, Inner, StreamSample};

/// Sentinel for "this generation has not shown a first token yet". A real
/// measurement can never reach it: it would be ~584 million years.
const TTFT_UNSET: u64 = u64::MAX;

/// One admitted generation.
#[derive(Debug)]
pub struct LocalPermit {
    inner: Arc<Inner>,
    class: WorkClass,
    tenant: Option<String>,
    waited_ms: u64,
    held_from: Instant,
    /// Milliseconds from admission to the first content delta, or
    /// [`TTFT_UNSET`] while the stream has not produced content yet.
    ttft_ms: AtomicU64,
    content_bytes: AtomicU64,
}

impl LocalPermit {
    /// A permit for a slot the gate has just granted.
    pub(super) fn new(
        inner: Arc<Inner>,
        class: WorkClass,
        tenant: Option<String>,
        waited_ms: u64,
    ) -> Self {
        Self {
            inner,
            class,
            tenant,
            waited_ms,
            held_from: Instant::now(),
            ttft_ms: AtomicU64::new(TTFT_UNSET),
            content_bytes: AtomicU64::new(0),
        }
    }

    pub fn class(&self) -> WorkClass {
        self.class
    }

    pub fn waited_ms(&self) -> u64 {
        self.waited_ms
    }

    /// Report the first content delta of this generation. Idempotent: the
    /// provider may call it for every delta and only the first one counts.
    ///
    /// The measurement starts at admission, so it is the engine's own latency
    /// (request setup plus prefill) without the time spent waiting in the
    /// admission queue — the queue wait is reported separately.
    pub fn observe_first_token(&self) {
        let elapsed = elapsed_ms(self.held_from.elapsed());
        let _ = self.ttft_ms.compare_exchange(
            TTFT_UNSET,
            elapsed,
            Ordering::Relaxed,
            Ordering::Relaxed,
        );
    }

    /// Count content bytes emitted after admission. Feeds the per-class decode
    /// throughput next to the latency percentiles.
    pub fn observe_content_bytes(&self, bytes: usize) {
        self.content_bytes.fetch_add(bytes as u64, Ordering::Relaxed);
    }
}

impl Drop for LocalPermit {
    fn drop(&mut self) {
        let hold_ms = elapsed_ms(self.held_from.elapsed());
        let observed_ttft = self.ttft_ms.load(Ordering::Relaxed);
        let sample = StreamSample {
            ttft_ms: if observed_ttft == TTFT_UNSET {
                None
            } else {
                Some(observed_ttft)
            },
            content_bytes: self.content_bytes.load(Ordering::Relaxed),
            hold_ms,
        };
        {
            let mut state = self.inner.lock_state();
            state.release(self.class, self.tenant.as_deref());
            // Under the same lock as the `active` decrement: an outside reader
            // never observes a release that has not yet freed its slot.
            self.inner.record_release();
        }
        self.inner.record_hold(self.class, hold_ms);
        self.inner.record_stream(self.class, sample);
        self.inner.wake_waiters();
        log::debug!(
            target: "gb.llm_admission",
            "event=llm_admission_released class={} wait_ms={} hold_ms={} ttft_ms={:?} content_bytes={}",
            self.class.as_str(),
            self.waited_ms,
            hold_ms,
            sample.ttft_ms,
            sample.content_bytes
        );
    }
}
