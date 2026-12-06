//! The counters behind the gate: active slots, ordered waiters and metrics.
//!
//! One mutex guards everything here and nothing awaits while holding it. The
//! `watch` epoch is the only wake-up mechanism: every release, cancellation and
//! grant bumps it, and waiters re-evaluate their position.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use super::policy::WorkClass;

#[derive(Debug)]
pub(super) struct Inner {
    pub(super) policy: super::policy::AdmissionPolicy,
    pub(super) state: Mutex<QueueState>,
    /// Bumped on every release, cancellation and grant so waiters re-evaluate.
    pub(super) epoch: tokio::sync::watch::Sender<u64>,
    pub(super) metrics: Metrics,
}

impl Inner {
    pub(super) fn lock_state(&self) -> MutexGuard<'_, QueueState> {
        match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => {
                // A panic elsewhere must not turn admission into a panic: the
                // counters are still consistent enough to keep serving.
                log::error!("[llm_admission] queue state was poisoned; recovering");
                poisoned.into_inner()
            }
        }
    }

    pub(super) fn wake_waiters(&self) {
        self.epoch
            .send_modify(|value| *value = value.wrapping_add(1));
    }

    pub(super) fn record_wait(&self, class: WorkClass, waited_ms: u64) {
        let index = class.index();
        self.metrics.wait_total_ms[index].fetch_add(waited_ms, Ordering::Relaxed);
        bump_max(&self.metrics.wait_max_ms[index], waited_ms);
    }

    pub(super) fn record_hold(&self, class: WorkClass, hold_ms: u64) {
        let index = class.index();
        self.metrics.finished[index].fetch_add(1, Ordering::Relaxed);
        self.metrics.hold_total_ms[index].fetch_add(hold_ms, Ordering::Relaxed);
        bump_max(&self.metrics.hold_max_ms[index], hold_ms);
    }

    pub(super) fn record_refusal(&self, reason: super::refusal::RefusalReason) {
        self.metrics.refused.fetch_add(1, Ordering::Relaxed);
        match reason {
            super::refusal::RefusalReason::QueueFull => {
                self.metrics.refused_queue_full.fetch_add(1, Ordering::Relaxed);
            }
            super::refusal::RefusalReason::WaitTimeout => {
                self.metrics.refused_wait_timeout.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct QueueState {
    pub(super) active: [usize; WorkClass::COUNT],
    pub(super) queued: [usize; WorkClass::COUNT],
    tenants: HashMap<String, usize>,
    waiters: VecDeque<Waiter>,
    next_id: u64,
}

#[derive(Debug)]
pub(super) struct Waiter {
    pub(super) id: u64,
    pub(super) class: WorkClass,
    pub(super) tenant: Option<String>,
}

#[derive(Debug)]
pub(super) struct Metrics {
    pub(super) admitted: [AtomicU64; WorkClass::COUNT],
    pub(super) refused: AtomicU64,
    pub(super) refused_queue_full: AtomicU64,
    pub(super) refused_wait_timeout: AtomicU64,
    pub(super) wait_total_ms: [AtomicU64; WorkClass::COUNT],
    pub(super) wait_max_ms: [AtomicU64; WorkClass::COUNT],
    pub(super) hold_total_ms: [AtomicU64; WorkClass::COUNT],
    pub(super) hold_max_ms: [AtomicU64; WorkClass::COUNT],
    pub(super) finished: [AtomicU64; WorkClass::COUNT],
}

impl Default for Metrics {
    fn default() -> Self {
        Self {
            admitted: std::array::from_fn(|_| AtomicU64::new(0)),
            refused: AtomicU64::new(0),
            refused_queue_full: AtomicU64::new(0),
            refused_wait_timeout: AtomicU64::new(0),
            wait_total_ms: std::array::from_fn(|_| AtomicU64::new(0)),
            wait_max_ms: std::array::from_fn(|_| AtomicU64::new(0)),
            hold_total_ms: std::array::from_fn(|_| AtomicU64::new(0)),
            hold_max_ms: std::array::from_fn(|_| AtomicU64::new(0)),
            finished: std::array::from_fn(|_| AtomicU64::new(0)),
        }
    }
}

impl QueueState {
    pub(super) fn total_active(&self) -> usize {
        self.active.iter().sum()
    }

    pub(super) fn tenant_active(&self, tenant: Option<&str>) -> usize {
        match tenant.and_then(|value| self.tenants.get(value)) {
            Some(count) => *count,
            None => 0,
        }
    }

    pub(super) fn is_queued(&self, id: u64) -> bool {
        self.waiters.iter().any(|waiter| waiter.id == id)
    }

    pub(super) fn next_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        id
    }

    pub(super) fn waiter_count(&self, class: WorkClass) -> usize {
        self.queued[class.index()]
    }

    pub(super) fn waiters(&self) -> impl Iterator<Item = &Waiter> {
        self.waiters.iter()
    }

    pub(super) fn enqueue(&mut self, waiter: Waiter) {
        self.queued[waiter.class.index()] += 1;
        self.waiters.push_back(waiter);
    }

    pub(super) fn grant(&mut self, class: WorkClass, tenant: Option<&str>) {
        self.active[class.index()] += 1;
        if let Some(tenant) = tenant {
            *self.tenants.entry(tenant.to_string()).or_insert(0) += 1;
        }
    }

    pub(super) fn grant_waiter(&mut self, id: u64) {
        if let Some(position) = self.waiters.iter().position(|waiter| waiter.id == id) {
            if let Some(waiter) = self.waiters.remove(position) {
                self.queued[waiter.class.index()] =
                    self.queued[waiter.class.index()].saturating_sub(1);
                self.grant(waiter.class, waiter.tenant.as_deref());
            }
        }
    }

    pub(super) fn remove_waiter(&mut self, id: u64) -> bool {
        if let Some(position) = self.waiters.iter().position(|waiter| waiter.id == id) {
            if let Some(waiter) = self.waiters.remove(position) {
                self.queued[waiter.class.index()] =
                    self.queued[waiter.class.index()].saturating_sub(1);
                return true;
            }
        }
        false
    }

    pub(super) fn release(&mut self, class: WorkClass, tenant: Option<&str>) {
        self.active[class.index()] = self.active[class.index()].saturating_sub(1);
        if let Some(tenant) = tenant {
            if let Some(count) = self.tenants.get_mut(tenant) {
                *count = count.saturating_sub(1);
                if *count == 0 {
                    self.tenants.remove(tenant);
                }
            }
        }
    }
}

pub(super) fn average(total: u64, count: u64) -> u64 {
    if count == 0 {
        0
    } else {
        total / count
    }
}

pub(super) fn elapsed_ms(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

fn bump_max(cell: &AtomicU64, value: u64) {
    let mut current = cell.load(Ordering::Relaxed);
    while value > current {
        match cell.compare_exchange_weak(current, value, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return,
            Err(actual) => current = actual,
        }
    }
}
