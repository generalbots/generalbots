//! Bounded, per-class concurrency gate with RAII permits and observable queue.
//!
//! The gate never starts a task and never blocks on I/O: `try_admit` is for
//! request paths that must fail fast with 429, `admit_for` waits in a bounded
//! queue. Every refusal emits one structured event with only sizes, class,
//! reason and tenant id — never document content.
//!
//! One gate exists per process ([`process_admission`]) and every Office app
//! admits through it (#3717): Sheets, Docs, Slides, Drive, saves and exports
//! reserve their estimated peak from the same [`MemoryFairness`] ledger, so two
//! apps cannot reserve the same headroom independently. One tenant also cannot
//! hold every heavy lease, and the wait queue is bounded by its own bytes.
//!
//! Coverage: imports hold their permit through parse *and* recalculation, sheet
//! exports admit as `OfficeExport`, Drive archives as `DriveUpload`, and an
//! incremental edit cascade is priced against the workbook's own tier budget
//! (`botsheet::scale`). No import cap is widened here; the gate only refuses.

use super::cgroup::{CgroupMemory, CgroupSource};
use super::error::AdmissionError;
use super::fairness::{MemoryFairness, MemoryLease};
use super::policy::{MemoryPolicy, WorkClass};
use serde::Serialize;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// How long a queued request may wait for a slot before it is refused with
/// `Busy` (`429`).
///
/// The default is short: an import that cannot start promptly is better
/// retried by the client than held open. `GB_ADMISSION_WAIT_MS` raises or
/// lowers it; a value of `0` keeps skipping the queue entirely.
const DEFAULT_WAIT_MS: u64 = 2_000;

/// Waiters one class may hold at once, whatever their size. The byte bound
/// below is the real memory guard; this count stops a caller that sends many
/// zero-byte requests (for example Drive exports) from growing the queue
/// without bound.
const MAX_QUEUED_PER_CLASS: usize = 8;

static PROCESS_ADMISSION: OnceLock<MemoryAdmission> = OnceLock::new();

/// The one gate this process enforces. Docs, Sheets, Slides, Drive, JSON saves
/// and exports all admit through this instance, so the budget, the queues and
/// the tenant shares are counted once instead of once per app (#3717).
pub fn process_admission() -> &'static MemoryAdmission {
    PROCESS_ADMISSION.get_or_init(MemoryAdmission::from_system)
}

fn wait_limit() -> Duration {
    let millis = std::env::var("GB_ADMISSION_WAIT_MS")
        .ok()
        .and_then(|raw| raw.trim().parse::<u64>().ok())
        .unwrap_or(DEFAULT_WAIT_MS);
    Duration::from_millis(millis)
}

#[derive(Debug, Clone, Serialize)]
pub struct AdmissionSnapshot {
    pub cgroup_limit_bytes: u64,
    pub cgroup_source: CgroupSource,
    pub cgroup_current_bytes: Option<u64>,
    pub request_budget_bytes: u64,
    /// Estimated peak heap reserved by permits currently held, all classes.
    pub reserved_peak_bytes: u64,
    /// High-water mark of `reserved_peak_bytes` since boot.
    pub peak_reserved_bytes: u64,
    pub active: [usize; 6],
    pub queued: [usize; 6],
    /// Compressed upload bytes currently waiting in each class queue.
    pub queued_bytes: [u64; 6],
    /// Distinct hashed tenants holding at least one lease.
    pub tenant_buckets: usize,
    /// Leases held by the busiest tenant right now.
    pub busiest_tenant_leases: usize,
    /// Heavy leases one tenant may hold at the same time.
    pub max_leases_per_tenant: usize,
    pub admitted_total: u64,
    pub rejected_total: u64,
    /// Refusals caused by the shared peak budget.
    pub budget_refusals_total: u64,
    /// Refusals caused by a single tenant holding its whole share.
    pub tenant_refusals_total: u64,
    /// Refusals caused by a full class queue (count or bytes).
    pub queue_full_refusals_total: u64,
}

#[derive(Debug)]
struct Gate {
    semaphores: [Arc<Semaphore>; 6],
    active: [AtomicUsize; 6],
    queued: [AtomicUsize; 6],
    queued_bytes: [AtomicU64; 6],
    queue_bytes_limits: [u64; 6],
    fairness: Arc<MemoryFairness>,
    admitted_total: AtomicU64,
    rejected_total: AtomicU64,
    queue_full_refusals: AtomicU64,
}

/// Cancellation-safe queue accounting: a waiting future that is dropped (for
/// example when the client disconnects) must not leave a ghost in `queued` or
/// in `queued_bytes`.
#[derive(Debug)]
struct QueueGuard {
    gate: Arc<Gate>,
    index: usize,
    bytes: u64,
}

impl Drop for QueueGuard {
    fn drop(&mut self) {
        self.gate.queued[self.index].fetch_sub(1, Ordering::Relaxed);
        if self.bytes > 0 {
            self.gate.queued_bytes[self.index].fetch_sub(self.bytes, Ordering::Relaxed);
        }
    }
}

#[derive(Debug, Clone)]
pub struct MemoryAdmission {
    policy: MemoryPolicy,
    gate: Arc<Gate>,
}

impl MemoryAdmission {
    pub fn new(policy: MemoryPolicy) -> Self {
        let fairness = Arc::new(MemoryFairness::new(
            policy.budget_bytes,
            policy.max_leases_per_tenant(),
        ));
        let gate = Gate {
            semaphores: std::array::from_fn(|index| {
                Arc::new(Semaphore::new(policy.classes()[index].max_concurrency))
            }),
            active: std::array::from_fn(|_| AtomicUsize::new(0)),
            queued: std::array::from_fn(|_| AtomicUsize::new(0)),
            queued_bytes: std::array::from_fn(|_| AtomicU64::new(0)),
            queue_bytes_limits: std::array::from_fn(|index| {
                policy.queue_bytes_limit(WorkClass::ALL[index])
            }),
            fairness,
            admitted_total: AtomicU64::new(0),
            rejected_total: AtomicU64::new(0),
            queue_full_refusals: AtomicU64::new(0),
        };
        Self {
            policy,
            gate: Arc::new(gate),
        }
    }

    /// Builds the guard from the boot-time cgroup snapshot and logs the
    /// measured policy once, so a deploy has a record of the budget it ran.
    pub fn from_system() -> Self {
        let admission = Self::new(MemoryPolicy::from_ceiling(CgroupMemory::detect()));
        let snapshot = admission.snapshot();
        log::info!(
            target: "gb.admission",
            "event=office_admission_ready ceiling_bytes={} source={:?} budget_bytes={} tenant_leases={} queue_bytes={:?} — one process-wide Office memory gate",
            snapshot.cgroup_limit_bytes,
            snapshot.cgroup_source,
            snapshot.request_budget_bytes,
            snapshot.max_leases_per_tenant,
            snapshot.queued_bytes
        );
        admission
    }

    pub fn policy(&self) -> &MemoryPolicy {
        &self.policy
    }

    /// Fail-fast admission. Use on handlers that cannot wait; a full class
    /// returns 429 with a `Retry-After` hint instead of piling up in memory.
    pub fn try_admit(
        &self,
        class: WorkClass,
        payload_bytes: u64,
    ) -> Result<AdmissionPermit, AdmissionError> {
        self.try_admit_for(class, payload_bytes, None)
    }

    pub fn try_admit_for(
        &self,
        class: WorkClass,
        payload_bytes: u64,
        tenant: Option<&str>,
    ) -> Result<AdmissionPermit, AdmissionError> {
        self.check_limits(class, payload_bytes, tenant)?;
        let index = class.index();
        let acquired = self.gate.semaphores[index].clone().try_acquire_owned();
        let permit = match acquired {
            Ok(permit) => permit,
            Err(_) => {
                let error = AdmissionError::Busy { class, queued: self.queued_for(class) };
                self.emit_rejection(&error, tenant);
                return Err(error);
            }
        };
        self.build_permit(class, payload_bytes, tenant, permit)
    }

    /// Queuing admission. The queue depth is visible through `snapshot()` and
    /// `queued_for()` while callers wait, so a busy app can show its position.
    ///
    /// The queue itself is bounded twice: by [`MAX_QUEUED_PER_CLASS`] waiters
    /// and by the compressed bytes those waiters already hold. A request that
    /// would exceed either bound is refused immediately with a retryable 429
    /// instead of buffering another upload behind a busy class.
    pub async fn admit_for(
        &self,
        class: WorkClass,
        payload_bytes: u64,
        tenant: Option<&str>,
    ) -> Result<AdmissionPermit, AdmissionError> {
        self.check_limits(class, payload_bytes, tenant)?;
        let index = class.index();

        let waiting_before = self.gate.queued[index].fetch_add(1, Ordering::AcqRel);
        if waiting_before >= MAX_QUEUED_PER_CLASS {
            self.gate.queued[index].fetch_sub(1, Ordering::AcqRel);
            self.gate.queue_full_refusals.fetch_add(1, Ordering::Relaxed);
            let error = AdmissionError::Busy { class, queued: waiting_before };
            self.emit_rejection(&error, tenant);
            return Err(error);
        }

        let queued_before =
            self.gate.queued_bytes[index].fetch_add(payload_bytes, Ordering::AcqRel);
        if queued_before.saturating_add(payload_bytes) > self.gate.queue_bytes_limits[index] {
            self.gate.queued_bytes[index].fetch_sub(payload_bytes, Ordering::AcqRel);
            self.gate.queued[index].fetch_sub(1, Ordering::AcqRel);
            self.gate.queue_full_refusals.fetch_add(1, Ordering::Relaxed);
            let error = AdmissionError::Busy { class, queued: waiting_before };
            self.emit_rejection(&error, tenant);
            return Err(error);
        }

        let queue_guard = QueueGuard {
            gate: Arc::clone(&self.gate),
            index,
            bytes: payload_bytes,
        };
        // The queue is bounded: a caller that cannot get a permit within the
        // limit is refused with the typed `Busy` error instead of waiting
        // forever for a slot a slow request may never release (#2530). Without
        // this bound the import endpoints (and their tests) hang indefinitely.
        let acquired = match tokio::time::timeout(
            wait_limit(),
            self.gate.semaphores[index].clone().acquire_owned(),
        )
        .await
        {
            Ok(acquired) => acquired,
            Err(_elapsed) => {
                drop(queue_guard);
                let error = AdmissionError::Busy { class, queued: self.queued_for(class) };
                self.emit_rejection(&error, tenant);
                return Err(error);
            }
        };
        drop(queue_guard);
        let permit = match acquired {
            Ok(permit) => permit,
            Err(_) => {
                let error = AdmissionError::Busy { class, queued: self.queued_for(class) };
                self.emit_rejection(&error, tenant);
                return Err(error);
            }
        };
        self.build_permit(class, payload_bytes, tenant, permit)
    }

    pub fn queued_for(&self, class: WorkClass) -> usize {
        self.gate.queued[class.index()].load(Ordering::Relaxed)
    }

    pub fn snapshot(&self) -> AdmissionSnapshot {
        let fairness = self.gate.fairness.snapshot();
        AdmissionSnapshot {
            cgroup_limit_bytes: self.policy.ceiling.limit_bytes,
            cgroup_source: self.policy.ceiling.source,
            cgroup_current_bytes: self.policy.ceiling.current_bytes,
            request_budget_bytes: self.policy.budget_bytes,
            reserved_peak_bytes: fairness.reserved_peak_bytes,
            peak_reserved_bytes: fairness.peak_reserved_bytes,
            active: std::array::from_fn(|index| self.gate.active[index].load(Ordering::Relaxed)),
            queued: std::array::from_fn(|index| self.gate.queued[index].load(Ordering::Relaxed)),
            queued_bytes: std::array::from_fn(|index| {
                self.gate.queued_bytes[index].load(Ordering::Relaxed)
            }),
            tenant_buckets: fairness.tenant_buckets,
            busiest_tenant_leases: fairness.busiest_tenant_leases,
            max_leases_per_tenant: fairness.max_leases_per_tenant,
            admitted_total: self.gate.admitted_total.load(Ordering::Relaxed),
            rejected_total: self.gate.rejected_total.load(Ordering::Relaxed),
            budget_refusals_total: fairness.budget_refusals,
            tenant_refusals_total: fairness.tenant_refusals,
            queue_full_refusals_total: self.gate.queue_full_refusals.load(Ordering::Relaxed),
        }
    }

    fn build_permit(
        &self,
        class: WorkClass,
        payload_bytes: u64,
        tenant: Option<&str>,
        permit: OwnedSemaphorePermit,
    ) -> Result<AdmissionPermit, AdmissionError> {
        let peak = self.policy.for_class(class).estimated_peak_bytes(payload_bytes);
        let lease = match self.gate.fairness.reserve(tenant, peak) {
            Ok(lease) => lease,
            Err(refusal) => {
                // The permit is dropped on return, releasing the class slot so
                // the next waiter (possibly another tenant) can start.
                log::debug!(
                    target: "gb.admission",
                    "event=office_reservation_refused class={} reason={}",
                    class.as_str(),
                    refusal.reason()
                );
                let error = AdmissionError::Busy { class, queued: self.queued_for(class) };
                self.emit_rejection(&error, tenant);
                return Err(error);
            }
        };
        let index = class.index();
        self.gate.active[index].fetch_add(1, Ordering::Relaxed);
        self.gate.admitted_total.fetch_add(1, Ordering::Relaxed);
        Ok(AdmissionPermit {
            class,
            gate: Arc::clone(&self.gate),
            lease,
            started_at: Instant::now(),
            permit,
        })
    }

    fn check_limits(
        &self,
        class: WorkClass,
        payload_bytes: u64,
        tenant: Option<&str>,
    ) -> Result<(), AdmissionError> {
        let entry = self.policy.for_class(class);
        if payload_bytes > entry.max_input_bytes {
            let error = AdmissionError::PayloadTooLarge {
                class,
                bytes: payload_bytes,
                limit_bytes: entry.max_input_bytes,
            };
            self.emit_rejection(&error, tenant);
            return Err(error);
        }
        let estimated_peak = entry.estimated_peak_bytes(payload_bytes);
        if estimated_peak > self.policy.budget_bytes {
            let error = AdmissionError::BudgetExceeded {
                class,
                estimated_peak_bytes: estimated_peak,
                budget_bytes: self.policy.budget_bytes,
            };
            self.emit_rejection(&error, tenant);
            return Err(error);
        }
        Ok(())
    }

    fn emit_rejection(&self, error: &AdmissionError, tenant: Option<&str>) {
        self.gate.rejected_total.fetch_add(1, Ordering::Relaxed);
        let requested_bytes = match error {
            AdmissionError::PayloadTooLarge { bytes, .. } => *bytes,
            AdmissionError::BudgetExceeded {
                estimated_peak_bytes,
                ..
            } => *estimated_peak_bytes,
            AdmissionError::Busy { .. } => 0,
        };
        let tenant = match tenant {
            Some(value) => value,
            None => "unknown",
        };
        log::warn!(
            target: "gb.admission",
            "event=office_request_rejected class={} reason={} requested_bytes={} tenant={} — Office request refused by the per-request memory guard",
            error.class().as_str(),
            error.code(),
            requested_bytes,
            tenant
        );
    }
}

/// RAII handle for one admitted operation. Dropping it releases the tenant
/// lease, the shared peak reservation and the semaphore slot, and records a
/// content-free duration event.
#[derive(Debug)]
pub struct AdmissionPermit {
    class: WorkClass,
    gate: Arc<Gate>,
    lease: MemoryLease,
    started_at: Instant,
    permit: OwnedSemaphorePermit,
}

impl AdmissionPermit {
    pub fn class(&self) -> WorkClass {
        self.class
    }

    /// Estimated peak heap this permit reserved from the shared budget.
    pub fn reserved_peak_bytes(&self) -> u64 {
        self.lease.peak_bytes()
    }

    pub fn available_permits(&self) -> usize {
        self.permit.semaphore().available_permits()
    }
}

impl Drop for AdmissionPermit {
    fn drop(&mut self) {
        let index = self.class.index();
        self.gate.active[index].fetch_sub(1, Ordering::Relaxed);
        log::debug!(
            target: "gb.admission",
            "event=office_request_finished class={} duration_ms={} — admission permit released",
            self.class.as_str(),
            self.started_at.elapsed().as_millis()
        );
    }
}

#[cfg(test)]
#[path = "gate_tests.rs"]
mod tests;
