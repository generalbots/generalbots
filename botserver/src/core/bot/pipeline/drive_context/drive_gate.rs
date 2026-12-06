//! #3282 — one shared permit pool for the object-store calls Drive grounding
//! makes.
//!
//! Grounding used to fire its listing and excerpt reads straight at the object
//! store from every turn. A tenant with a large tree and a slow store could
//! then occupy every HTTP connection the process has, and unrelated turns
//! (Drive UI, uploads, other tenants) queued behind them. Every grounding call
//! now takes a permit from this gate first, and each call carries its own
//! deadline so a stuck request returns its permit instead of pinning it.

use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

use serde::Serialize;
use tokio::sync::Semaphore;

/// Never more than this many grounding calls in flight in the whole process.
const PERMITS: usize = 6;
/// How long one grounding call waits for a free permit before giving up.
pub(super) const WAIT: Duration = Duration::from_secs(2);
/// Hard deadline for one listing or one object read.
pub(super) const CALL_BUDGET: Duration = Duration::from_secs(6);

/// What came back from one gated object-store call.
pub(super) enum Outcome<T> {
    /// The call finished inside its deadline.
    Done(T),
    /// No permit became free inside the wait budget.
    Busy,
    /// The call itself outlived its deadline and was dropped.
    Expired,
}

/// Typed counters of the object-store gate, logged once per grounding turn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub(super) struct ObjectStoreMetrics {
    /// Calls that gave up waiting for a permit.
    pub busy: u64,
    /// Calls cut at their own deadline.
    pub expired: u64,
    /// Permits free right now.
    pub free: usize,
}

/// The process-wide permit pool shared by every grounding call.
pub(super) struct ObjectStoreGate {
    permits: Semaphore,
    busy: AtomicU64,
    expired: AtomicU64,
}

impl Default for ObjectStoreGate {
    fn default() -> Self {
        Self::new(PERMITS)
    }
}

impl ObjectStoreGate {
    pub(super) fn new(permits: usize) -> Self {
        Self {
            permits: Semaphore::new(permits.max(1)),
            busy: AtomicU64::new(0),
            expired: AtomicU64::new(0),
        }
    }

    #[must_use]
    pub(super) fn metrics(&self) -> ObjectStoreMetrics {
        ObjectStoreMetrics {
            busy: self.busy.load(Ordering::Relaxed),
            expired: self.expired.load(Ordering::Relaxed),
            free: self.permits.available_permits(),
        }
    }

    /// Runs `call` with a permit held, waiting at most `wait` for it and
    /// cutting the call at `budget`. The future is dropped on either timeout,
    /// so the network request is cancelled rather than left running unobserved.
    pub(super) async fn run<T>(
        &self,
        wait: Duration,
        budget: Duration,
        call: impl Future<Output = T>,
    ) -> Outcome<T> {
        let permit = match tokio::time::timeout(wait, self.permits.acquire()).await {
            Ok(Ok(permit)) => permit,
            Ok(Err(_)) | Err(_) => {
                self.busy.fetch_add(1, Ordering::Relaxed);
                return Outcome::Busy;
            }
        };
        let outcome = match tokio::time::timeout(budget, call).await {
            Ok(value) => Outcome::Done(value),
            Err(_) => {
                self.expired.fetch_add(1, Ordering::Relaxed);
                Outcome::Expired
            }
        };
        drop(permit);
        outcome
    }
}

/// The one gate every grounding call goes through.
pub(super) fn gate() -> &'static ObjectStoreGate {
    static GATE: OnceLock<ObjectStoreGate> = OnceLock::new();
    GATE.get_or_init(ObjectStoreGate::default)
}

#[cfg(test)]
#[path = "drive_gate_tests.rs"]
mod tests;
