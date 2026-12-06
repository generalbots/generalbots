//! Admission decisions: bounded slots, chat priority and typed refusals.
//!
//! Every permit is released by `Drop`, so a cancelled turn (user Stop, socket
//! closed, turn timeout) can never leak a slot, and every wait is bounded by
//! the class deadline — never an open-ended queue.

use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use super::context::CallContext;
use super::policy::{AdmissionPolicy, QueueNotice, WorkClass};
use super::refusal::{AdmissionRefusal, RefusalReason};
use super::state::{average, elapsed_ms, Inner, QueueState, Waiter};

/// Per-class view of the gate, serialised on the authenticated `/ready` route.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ClassSnapshot {
    pub active: usize,
    pub queued: usize,
    pub wait_limit_ms: u64,
    pub queue_limit: usize,
    pub queue_wait_avg_ms: u64,
    pub queue_wait_max_ms: u64,
    pub completion_avg_ms: u64,
    pub completion_max_ms: u64,
}

/// Everything the gate knows, without any prompt or tenant content.
#[derive(Debug, Clone, serde::Serialize)]
pub struct AdmissionSnapshot {
    pub slots: usize,
    pub interactive: ClassSnapshot,
    pub agent: ClassSnapshot,
    pub admitted_total: u64,
    pub refused_total: u64,
    pub refused_queue_full: u64,
    pub refused_wait_timeout: u64,
}

/// Bounded, fair admission in front of the local engine.
#[derive(Debug)]
pub struct LocalAdmission {
    inner: Arc<Inner>,
}

impl LocalAdmission {
    pub fn with_policy(policy: AdmissionPolicy) -> Self {
        let (epoch, initial) = tokio::sync::watch::channel(0_u64);
        // The gate only publishes epochs; nobody holds a receiver between
        // acquisitions.
        drop(initial);
        Self {
            inner: Arc::new(Inner {
                policy,
                state: std::sync::Mutex::new(QueueState::default()),
                epoch,
                metrics: Default::default(),
            }),
        }
    }

    pub fn policy(&self) -> &AdmissionPolicy {
        &self.inner.policy
    }

    /// Ask for a slot. Returns as soon as one is free, or refuses with a typed
    /// error at the queue bound or at the class deadline — never waits forever.
    pub async fn acquire(&self, ctx: &CallContext) -> Result<LocalPermit, AdmissionRefusal> {
        let class = ctx.class;
        let started = Instant::now();
        let id;
        {
            let mut state = self.inner.lock_state();
            if state.waiter_count(class) >= self.inner.policy.queue_limit(class) {
                drop(state);
                return Err(self.refuse(ctx, RefusalReason::QueueFull, started));
            }
            id = state.next_id();
            if self.may_grant_new(&state, class, ctx.tenant.as_deref()) {
                state.grant(class, ctx.tenant.as_deref());
                drop(state);
                return Ok(self.build_permit(ctx, 0));
            }
            state.enqueue(Waiter {
                id,
                class,
                tenant: ctx.tenant.clone(),
            });
            let depth = state.waiter_count(class);
            drop(state);
            if depth == 1 {
                log::info!(
                    target: "gb.llm_admission",
                    "event=llm_queue_started class={} queue_depth={} tenant={} — the local engine is full, callers are waiting",
                    class.as_str(),
                    depth,
                    tenant_label(ctx.tenant.as_deref())
                );
            }
            ctx.notify(QueueNotice::Waiting { class, depth });
        }

        let mut epoch = self.inner.epoch.subscribe();
        let guard = QueueGuard {
            inner: Arc::clone(&self.inner),
            id,
        };
        let waited = tokio::time::timeout(self.inner.policy.wait(class), async {
            loop {
                {
                    let mut state = self.inner.lock_state();
                    if !state.is_queued(id) {
                        return;
                    }
                    if self.may_proceed(&state, id) {
                        state.grant_waiter(id);
                        return;
                    }
                }
                if epoch.changed().await.is_err() {
                    return;
                }
            }
        })
        .await;

        match waited {
            Ok(()) => {
                drop(guard);
                let waited_ms = elapsed_ms(started.elapsed());
                if waited_ms > 0 {
                    log::info!(
                        target: "gb.llm_admission",
                        "event=llm_admission_admitted class={} wait_ms={} tenant={} — admitted after waiting for the local engine",
                        class.as_str(),
                        waited_ms,
                        tenant_label(ctx.tenant.as_deref())
                    );
                    ctx.notify(QueueNotice::Admitted { class, waited_ms });
                }
                Ok(self.build_permit(ctx, waited_ms))
            }
            Err(_) => {
                // The grant and the deadline can race: if the slot was already
                // handed over, honour it instead of leaking it.
                let still_queued = self.inner.lock_state().is_queued(id);
                if !still_queued {
                    let waited_ms = elapsed_ms(started.elapsed());
                    return Ok(self.build_permit(ctx, waited_ms));
                }
                drop(guard);
                log::debug!(
                    "[llm_admission] {} waited {:?} and left the queue",
                    class.as_str(),
                    self.inner.policy.wait(class)
                );
                Err(self.refuse(ctx, RefusalReason::WaitTimeout, started))
            }
        }
    }

    pub fn snapshot(&self) -> AdmissionSnapshot {
        let state = self.inner.lock_state();
        AdmissionSnapshot {
            slots: self.inner.policy.slots(),
            interactive: self.class_snapshot(&state, WorkClass::Interactive),
            agent: self.class_snapshot(&state, WorkClass::Agent),
            admitted_total: self
                .inner
                .metrics
                .admitted
                .iter()
                .map(|count| count.load(Ordering::Relaxed))
                .sum(),
            refused_total: self.inner.metrics.refused.load(Ordering::Relaxed),
            refused_queue_full: self.inner.metrics.refused_queue_full.load(Ordering::Relaxed),
            refused_wait_timeout: self.inner.metrics.refused_wait_timeout.load(Ordering::Relaxed),
        }
    }

    fn class_snapshot(&self, state: &QueueState, class: WorkClass) -> ClassSnapshot {
        let index = class.index();
        let admitted = self.inner.metrics.admitted[index].load(Ordering::Relaxed);
        let finished = self.inner.metrics.finished[index].load(Ordering::Relaxed);
        ClassSnapshot {
            active: state.active[index],
            queued: state.queued[index],
            wait_limit_ms: elapsed_ms(self.inner.policy.wait(class)),
            queue_limit: self.inner.policy.queue_limit(class),
            queue_wait_avg_ms: average(
                self.inner.metrics.wait_total_ms[index].load(Ordering::Relaxed),
                admitted,
            ),
            queue_wait_max_ms: self.inner.metrics.wait_max_ms[index].load(Ordering::Relaxed),
            completion_avg_ms: average(
                self.inner.metrics.hold_total_ms[index].load(Ordering::Relaxed),
                finished,
            ),
            completion_max_ms: self.inner.metrics.hold_max_ms[index].load(Ordering::Relaxed),
        }
    }

    /// Whether a brand-new request may take a slot now: capacity fits and no
    /// older request of the same class is already admissible.
    fn may_grant_new(&self, state: &QueueState, class: WorkClass, tenant: Option<&str>) -> bool {
        if !self.eligible(state, class, tenant) {
            return false;
        }
        !state.waiters().any(|waiter| {
            waiter.class == class && self.eligible(state, waiter.class, waiter.tenant.as_deref())
        })
    }

    /// Whether a queued request may take a slot: same rules, and no older
    /// request of its class is admissible ahead of it.
    fn may_proceed(&self, state: &QueueState, id: u64) -> bool {
        let me = match state.waiters().find(|waiter| waiter.id == id) {
            Some(waiter) => waiter,
            None => return false,
        };
        if !self.eligible(state, me.class, me.tenant.as_deref()) {
            return false;
        }
        !state
            .waiters()
            .take_while(|waiter| waiter.id != id)
            .any(|waiter| {
                waiter.class == me.class
                    && self.eligible(state, waiter.class, waiter.tenant.as_deref())
            })
    }

    /// Capacity rules, with no regard for queue order.
    fn eligible(&self, state: &QueueState, class: WorkClass, tenant: Option<&str>) -> bool {
        let policy = &self.inner.policy;
        let total = state.total_active();
        if total >= policy.slots() {
            return false;
        }
        if let Some(tenant) = tenant {
            if state.tenant_active(Some(tenant)) >= policy.tenant_cap() {
                return false;
            }
        }
        match class {
            WorkClass::Interactive => true,
            WorkClass::Agent => {
                // Chat first: an agent never takes a slot while a person waits.
                if state.waiter_count(WorkClass::Interactive) > 0 {
                    return false;
                }
                match policy.agent_capacity() {
                    // A single-slot engine serves agent work only while idle.
                    0 => total == 0,
                    capacity => state.active[class.index()] < capacity,
                }
            }
        }
    }

    fn build_permit(&self, ctx: &CallContext, waited_ms: u64) -> LocalPermit {
        let index = ctx.class.index();
        self.inner.metrics.admitted[index].fetch_add(1, Ordering::Relaxed);
        self.inner.record_wait(ctx.class, waited_ms);
        LocalPermit {
            inner: Arc::clone(&self.inner),
            class: ctx.class,
            tenant: ctx.tenant.clone(),
            waited_ms,
            held_from: Instant::now(),
        }
    }

    fn refuse(
        &self,
        ctx: &CallContext,
        reason: RefusalReason,
        started: Instant,
    ) -> AdmissionRefusal {
        let class = ctx.class;
        let (depth, active) = {
            let state = self.inner.lock_state();
            (state.waiter_count(class), state.active[class.index()])
        };
        let retry_after_ms = match reason {
            RefusalReason::QueueFull => elapsed_ms(self.inner.policy.retry_after(class)),
            RefusalReason::WaitTimeout => elapsed_ms(self.inner.policy.wait(class)),
        };
        self.inner.record_refusal(reason);
        log::warn!(
            target: "gb.llm_admission",
            "event=llm_admission_refused class={} reason={} queue_depth={} active={} slots={} waited_ms={} tenant={} — local engine request refused",
            class.as_str(),
            reason.as_str(),
            depth,
            active,
            self.inner.policy.slots(),
            elapsed_ms(started.elapsed()),
            tenant_label(ctx.tenant.as_deref())
        );
        AdmissionRefusal::new(class, reason, depth, retry_after_ms)
    }
}

fn tenant_label(tenant: Option<&str>) -> &str {
    tenant.unwrap_or("shared")
}

/// Cancellation-safe queue accounting: a waiter that is dropped (client
/// disconnected, turn stopped) leaves the queue and wakes the others.
struct QueueGuard {
    inner: Arc<Inner>,
    id: u64,
}

impl Drop for QueueGuard {
    fn drop(&mut self) {
        let mut state = self.inner.lock_state();
        if state.remove_waiter(self.id) {
            let drained = state.queued.iter().all(|queued| *queued == 0);
            drop(state);
            if drained {
                log::info!(
                    target: "gb.llm_admission",
                    "event=llm_queue_drained — no local engine requests are waiting"
                );
            }
            self.inner.wake_waiters();
        }
    }
}

/// One admitted generation. Dropping it (normal end, error, cancellation) frees
/// the slot and records how long the engine was held.
#[derive(Debug)]
pub struct LocalPermit {
    inner: Arc<Inner>,
    class: WorkClass,
    tenant: Option<String>,
    waited_ms: u64,
    held_from: Instant,
}

impl LocalPermit {
    pub fn class(&self) -> WorkClass {
        self.class
    }

    pub fn waited_ms(&self) -> u64 {
        self.waited_ms
    }
}

impl Drop for LocalPermit {
    fn drop(&mut self) {
        let hold_ms = elapsed_ms(self.held_from.elapsed());
        {
            let mut state = self.inner.lock_state();
            state.release(self.class, self.tenant.as_deref());
        }
        self.inner.record_hold(self.class, hold_ms);
        self.inner.wake_waiters();
        log::debug!(
            target: "gb.llm_admission",
            "event=llm_admission_released class={} wait_ms={} hold_ms={}",
            self.class.as_str(),
            self.waited_ms,
            hold_ms
        );
    }
}

/// The process-wide gate, built once from the environment.
pub fn local_gate() -> &'static LocalAdmission {
    static GATE: OnceLock<LocalAdmission> = OnceLock::new();
    GATE.get_or_init(|| {
        let policy = AdmissionPolicy::from_env();
        log::info!(
            target: "gb.llm_admission",
            "event=llm_admission_ready slots={} queue_interactive={} queue_agent={} wait_interactive_ms={} wait_agent_ms={} — local engine admission bounds",
            policy.slots(),
            policy.queue_limit(WorkClass::Interactive),
            policy.queue_limit(WorkClass::Agent),
            elapsed_ms(policy.wait(WorkClass::Interactive)),
            elapsed_ms(policy.wait(WorkClass::Agent))
        );
        LocalAdmission::with_policy(policy)
    })
}

#[cfg(test)]
#[path = "gate_tests.rs"]
mod gate_tests;
