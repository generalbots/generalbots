//! Bounded, per-class concurrency gate with RAII permits and observable queue.
//!
//! The gate never starts a task and never blocks on I/O: `try_admit` is for
//! request paths that must fail fast with 429, `admit_for` waits in a bounded
//! queue. Every refusal emits one structured event with only sizes, class,
//! reason and tenant id — never document content.

use super::cgroup::{CgroupMemory, CgroupSource};
use super::error::AdmissionError;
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
static PROCESS_ADMISSION: OnceLock<MemoryAdmission> = OnceLock::new();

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
    pub reserved_peak_bytes: u64,
    pub active: [usize; 6],
    pub queued: [usize; 6],
    pub admitted_total: u64,
    pub rejected_total: u64,
}

#[derive(Debug)]
struct Gate {
    semaphores: [Arc<Semaphore>; 6],
    active: [AtomicUsize; 6],
    queued: [AtomicUsize; 6],
    admitted_total: AtomicU64,
    rejected_total: AtomicU64,
    reserved_peak_bytes: AtomicU64,
}

/// Cancellation-safe queue accounting: a waiting future that is dropped (for
/// example when the client disconnects) must not leave a ghost in `queued`.
#[derive(Debug)]
struct QueueGuard {
    gate: Arc<Gate>,
    index: usize,
}

impl Drop for QueueGuard {
    fn drop(&mut self) {
        self.gate.queued[self.index].fetch_sub(1, Ordering::Relaxed);
    }
}

#[derive(Debug, Clone)]
pub struct MemoryAdmission {
    policy: MemoryPolicy,
    gate: Arc<Gate>,
}

impl MemoryAdmission {
    pub fn new(policy: MemoryPolicy) -> Self {
        let gate = Gate {
            semaphores: std::array::from_fn(|index| {
                Arc::new(Semaphore::new(policy.classes()[index].max_concurrency))
            }),
            active: std::array::from_fn(|_| AtomicUsize::new(0)),
            queued: std::array::from_fn(|_| AtomicUsize::new(0)),
            admitted_total: AtomicU64::new(0),
            rejected_total: AtomicU64::new(0),
            reserved_peak_bytes: AtomicU64::new(0),
        };
        Self {
            policy,
            gate: Arc::new(gate),
        }
    }

    /// Builds the guard from the boot-time cgroup snapshot.
    pub fn from_system() -> Self {
        Self::new(MemoryPolicy::from_ceiling(CgroupMemory::detect()))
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
                let error = AdmissionError::Busy {
                    class,
                    queued: self.queued_for(class),
                };
                self.emit_rejection(&error, tenant);
                return Err(error);
            }
        };
        self.build_permit(class, payload_bytes, tenant, permit)
    }

    /// Queuing admission. The queue depth is visible through `snapshot()` and
    /// `queued_for()` while callers wait, so a busy app can show its position.
    pub async fn admit_for(
        &self,
        class: WorkClass,
        payload_bytes: u64,
        tenant: Option<&str>,
    ) -> Result<AdmissionPermit, AdmissionError> {
        self.check_limits(class, payload_bytes, tenant)?;
        let index = class.index();
        self.gate.queued[index].fetch_add(1, Ordering::Relaxed);
        let queue_guard = QueueGuard {
            gate: Arc::clone(&self.gate),
            index,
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
                let error = AdmissionError::Busy {
                    class,
                    queued: self.queued_for(class),
                };
                self.emit_rejection(&error, tenant);
                return Err(error);
            }
        };
        drop(queue_guard);
        let permit = match acquired {
            Ok(permit) => permit,
            Err(_) => {
                let error = AdmissionError::Busy {
                    class,
                    queued: self.queued_for(class),
                };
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
        AdmissionSnapshot {
            cgroup_limit_bytes: self.policy.ceiling.limit_bytes,
            cgroup_source: self.policy.ceiling.source,
            cgroup_current_bytes: self.policy.ceiling.current_bytes,
            request_budget_bytes: self.policy.budget_bytes,
            reserved_peak_bytes: self.gate.reserved_peak_bytes.load(Ordering::Relaxed),
            active: std::array::from_fn(|index| self.gate.active[index].load(Ordering::Relaxed)),
            queued: std::array::from_fn(|index| self.gate.queued[index].load(Ordering::Relaxed)),
            admitted_total: self.gate.admitted_total.load(Ordering::Relaxed),
            rejected_total: self.gate.rejected_total.load(Ordering::Relaxed),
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
        self.reserve_peak(class, peak, tenant)?;
        let index = class.index();
        self.gate.active[index].fetch_add(1, Ordering::Relaxed);
        self.gate.admitted_total.fetch_add(1, Ordering::Relaxed);
        Ok(AdmissionPermit {
            class,
            admission: self.clone(),
            started_at: Instant::now(),
            permit,
            peak,
        })
    }

    fn reserve_peak(
        &self,
        class: WorkClass,
        additional_peak: u64,
        tenant: Option<&str>,
    ) -> Result<(), AdmissionError> {
        // Aggregate pressure is a retryable refusal. Do not block smaller jobs
        // in other classes behind a large request waiting for enough bytes.
        if self.gate.reserved_peak_bytes.fetch_update(Ordering::AcqRel, Ordering::Acquire, |current| {
            current.checked_add(additional_peak).filter(|total| *total <= self.policy.budget_bytes)
        }).is_err() {
            let error = AdmissionError::Busy { class, queued: self.queued_for(class) };
            self.emit_rejection(&error, tenant);
            return Err(error);
        }
        Ok(())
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

/// RAII handle for one admitted operation. Dropping it releases the semaphore
/// slot and records a content-free duration event.
#[derive(Debug)]
pub struct AdmissionPermit {
    class: WorkClass,
    admission: MemoryAdmission,
    started_at: Instant,
    permit: OwnedSemaphorePermit,
    peak: u64,
}

impl AdmissionPermit {
    pub fn class(&self) -> WorkClass {
        self.class
    }

    /// Updates this reservation as input sizes become known without releasing
    /// the class slot or waiting while holding memory.
    pub fn resize(&mut self, payload_bytes: u64, tenant: Option<&str>) -> Result<(), AdmissionError> {
        self.admission.check_limits(self.class, payload_bytes, tenant)?;
        let peak = self.admission.policy.for_class(self.class).estimated_peak_bytes(payload_bytes);
        if peak > self.peak {
            self.admission.reserve_peak(self.class, peak - self.peak, tenant)?;
        } else {
            self.admission.gate.reserved_peak_bytes.fetch_sub(self.peak - peak, Ordering::AcqRel);
        }
        self.peak = peak;
        Ok(())
    }

    pub fn available_permits(&self) -> usize {
        self.permit.semaphore().available_permits()
    }
}

impl Drop for AdmissionPermit {
    fn drop(&mut self) {
        let index = self.class.index();
        self.admission.gate.reserved_peak_bytes.fetch_sub(self.peak, Ordering::AcqRel);
        self.admission.gate.active[index].fetch_sub(1, Ordering::Relaxed);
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
