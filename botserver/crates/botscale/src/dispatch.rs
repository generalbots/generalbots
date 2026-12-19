//! Role-aware dispatch with bounded queues and per-tenant quotas (#4570).

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

use botcontracts::dispatch::{
    DispatchLimits, WorkOutcome, WorkRequest, WorkerRegistration,
};
use botcontracts::roles::Capability;

use crate::lock;

struct State {
    workers: HashMap<String, WorkerRegistration>,
    queues: HashMap<Capability, VecDeque<WorkRequest>>,
    tenant_in_flight: HashMap<String, u32>,
    operation_tenant: HashMap<String, String>,
    completed: HashMap<String, WorkOutcome>,
    cancelled: HashMap<String, String>,
    heartbeat_ttl_ms: i64,
}

pub struct Dispatcher {
    state: Mutex<State>,
    limits: DispatchLimits,
}

impl Dispatcher {
    #[must_use]
    pub fn new(limits: DispatchLimits, heartbeat_ttl_ms: i64) -> Self {
        Self {
            state: Mutex::new(State {
                workers: HashMap::new(),
                queues: HashMap::new(),
                tenant_in_flight: HashMap::new(),
                operation_tenant: HashMap::new(),
                completed: HashMap::new(),
                cancelled: HashMap::new(),
                heartbeat_ttl_ms: heartbeat_ttl_ms.max(1),
            }),
            limits,
        }
    }

    pub fn register_worker(&self, registration: WorkerRegistration) -> Result<(), String> {
        if registration.worker_id.trim().is_empty() || registration.max_concurrency == 0 {
            return Err("worker id and positive concurrency are required".to_string());
        }
        lock(&self.state)
            .workers
            .insert(registration.worker_id.clone(), registration);
        Ok(())
    }

    pub fn unregister_worker(&self, worker_id: &str) -> bool {
        lock(&self.state).workers.remove(worker_id).is_some()
    }

    /// Enqueue a typed request. Returns `Pending` with the queue position when
    /// no eligible worker is connected yet, preserving existing synchronous
    /// response semantics without falling back to an unsafe local execution.
    pub fn dispatch(&self, request: WorkRequest, now_ms: i64) -> Result<WorkOutcome, String> {
        request.validate(now_ms)?;
        if let Some(done) = lock(&self.state).completed.get(&request.operation_id).cloned() {
            return Ok(done);
        }
        let capability = request.capability();
        let mut state = lock(&self.state);
        let queue_depth: usize = state.queues.values().map(VecDeque::len).sum();
        let in_flight = state
            .tenant_in_flight
            .get(&request.tenant_id)
            .copied()
            .unwrap_or(0);
        if let Err(reason) = self
            .limits
            .check(queue_depth, in_flight, request.input_bytes)
        {
            return Ok(WorkOutcome::Unavailable {
                operation_id: request.operation_id,
                capability,
                reason,
            });
        }
        let heartbeat_ttl_ms = state.heartbeat_ttl_ms;
        let worker_id = state
            .workers
            .values()
            .filter(|worker| worker.accepts(&request, now_ms, heartbeat_ttl_ms))
            .min_by_key(|worker| worker.active_jobs)
            .map(|worker| worker.worker_id.clone());
        if let Some(worker_id) = worker_id {
            if let Some(worker) = state.workers.get_mut(&worker_id) {
                worker.active_jobs = worker.active_jobs.saturating_add(1);
            }
            state
                .operation_tenant
                .insert(request.operation_id.clone(), request.tenant_id.clone());
            *state
                .tenant_in_flight
                .entry(request.tenant_id.clone())
                .or_insert(0) += 1;
            return Ok(WorkOutcome::Pending {
                operation_id: request.operation_id,
                reason: format!("assigned to worker {worker_id}"),
            });
        }
        let queue = state.queues.entry(capability).or_default();
        let position = queue.len();
        queue.push_back(request.clone());
        Ok(WorkOutcome::Pending {
            operation_id: request.operation_id,
            reason: format!("queued at position {position}"),
        })
    }

    /// Pull the next queued request for a worker that is now eligible.
    pub fn claim_next(&self, worker_id: &str, now_ms: i64) -> Result<Option<WorkRequest>, String> {
        let mut state = lock(&self.state);
        let Some(worker) = state.workers.get(worker_id).cloned() else {
            return Err("unknown worker".to_string());
        };
        let heartbeat_ttl_ms = state.heartbeat_ttl_ms;
        if now_ms.saturating_sub(worker.last_heartbeat_ms) > heartbeat_ttl_ms {
            return Err("worker heartbeat stale".to_string());
        }
        if worker.active_jobs >= worker.max_concurrency {
            return Ok(None);
        }
        let capabilities: Vec<Capability> = worker.capabilities.clone();
        let mut selected: Option<(Capability, usize)> = None;
        for capability in capabilities {
            if let Some(queue) = state.queues.get(&capability) {
                for (index, request) in queue.iter().enumerate() {
                    if request.deadline_ms <= now_ms {
                        continue;
                    }
                    if worker.accepts(request, now_ms, heartbeat_ttl_ms) {
                        selected = Some((capability, index));
                        break;
                    }
                }
            }
            if selected.is_some() {
                break;
            }
        }
        let Some((capability, index)) = selected else {
            return Ok(None);
        };
        let request = state
            .queues
            .get_mut(&capability)
            .and_then(|queue| queue.remove(index))
            .ok_or_else(|| "queued request disappeared".to_string())?;
        if let Some(worker) = state.workers.get_mut(worker_id) {
            worker.active_jobs = worker.active_jobs.saturating_add(1);
        }
        state
            .operation_tenant
            .insert(request.operation_id.clone(), request.tenant_id.clone());
        *state
            .tenant_in_flight
            .entry(request.tenant_id.clone())
            .or_insert(0) += 1;
        Ok(Some(request))
    }

    pub fn cancel(&self, operation_id: &str, actor_id: &str, _now_ms: i64) -> WorkOutcome {
        let mut state = lock(&self.state);
        state
            .cancelled
            .insert(operation_id.to_string(), actor_id.to_string());
        for queue in state.queues.values_mut() {
            queue.retain(|request| request.operation_id.as_str() != operation_id);
        }
        let outcome = WorkOutcome::Cancelled {
            operation_id: operation_id.to_string(),
        };
        state.completed.insert(operation_id.to_string(), outcome.clone());
        outcome
    }

    pub fn complete(
        &self,
        operation_id: &str,
        output_ref: String,
        output_version: u64,
        owner: &str,
        generation: u64,
        _now_ms: i64,
    ) -> WorkOutcome {
        let mut state = lock(&self.state);
        if state.cancelled.contains_key(operation_id) {
            return WorkOutcome::Cancelled {
                operation_id: operation_id.to_string(),
            };
        }
        let outcome = WorkOutcome::Completed {
            operation_id: operation_id.to_string(),
            output_ref,
            output_version,
            owner: owner.to_string(),
            generation,
        };
        state.completed.insert(operation_id.to_string(), outcome.clone());
        if let Some(worker) = state.workers.get_mut(owner) {
            worker.active_jobs = worker.active_jobs.saturating_sub(1);
        }
        // Decrement the tenant in-flight count when the operation was assigned.
        if let Some(tenant) = state.operation_tenant.remove(operation_id) {
            if let Some(count) = state.tenant_in_flight.get_mut(&tenant) {
                *count = count.saturating_sub(1);
            }
        }
        outcome
    }

    #[must_use]
    pub fn outcome(&self, operation_id: &str) -> Option<WorkOutcome> {
        lock(&self.state).completed.get(operation_id).cloned()
    }

    #[must_use]
    pub fn queue_depth(&self, capability: Capability) -> usize {
        lock(&self.state)
            .queues
            .get(&capability)
            .map(VecDeque::len)
            .unwrap_or(0)
    }

    #[must_use]
    pub fn active_workers(&self, now_ms: i64) -> usize {
        let state = lock(&self.state);
        state
            .workers
            .values()
            .filter(|worker| {
                now_ms.saturating_sub(worker.last_heartbeat_ms) <= state.heartbeat_ttl_ms
            })
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use botcontracts::dispatch::WorkOperation;

    fn request(id: &str, tenant: &str, deadline: i64) -> WorkRequest {
        WorkRequest {
            operation_id: id.to_string(),
            idempotency_key: format!("idem-{id}"),
            tenant_id: tenant.to_string(),
            actor_id: "u1".to_string(),
            branch_id: "b1".to_string(),
            operation: WorkOperation::OfficeConvert,
            input_ref: "gbdrive://bucket/in.docx@v1".to_string(),
            input_version: Some(1),
            deadline_ms: deadline,
            correlation_id: None,
            required_labels: vec![],
            input_bytes: Some(100),
        }
    }

    fn worker(id: &str, active: u32, heartbeat: i64) -> WorkerRegistration {
        WorkerRegistration {
            worker_id: id.to_string(),
            replica_id: "r1".to_string(),
            role: "office".to_string(),
            capabilities: vec![Capability::Office],
            labels: vec![],
            max_concurrency: 2,
            active_jobs: active,
            version: "7.1.3".to_string(),
            last_heartbeat_ms: heartbeat,
        }
    }

    #[test]
    fn worker_removal_keeps_pending_visible_and_rejoin_drains() {
        let dispatcher = Dispatcher::new(
            DispatchLimits {
                max_queue_depth: 4,
                max_per_tenant_in_flight: 4,
                max_input_bytes: 1_000,
            },
            1_000,
        );
        dispatcher.register_worker(worker("w1", 0, 0)).unwrap_or_else(|e| panic!("{e}"));
        let first = dispatcher.dispatch(request("op1", "t1", 5_000), 100);
        assert!(matches!(first, Ok(WorkOutcome::Pending { .. })));
        dispatcher.unregister_worker("w1");
        let queued = dispatcher.dispatch(request("op2", "t1", 5_000), 100);
        assert!(matches!(queued, Ok(WorkOutcome::Pending { reason, .. }) if reason.contains("queued")));
        assert_eq!(dispatcher.queue_depth(Capability::Office), 1);
        dispatcher.register_worker(worker("w2", 0, 100)).unwrap_or_else(|e| panic!("{e}"));
        let claimed = dispatcher
            .claim_next("w2", 110)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(claimed.map(|r| r.operation_id), Some("op2".to_string()));
    }

    #[test]
    fn cancellation_and_tenant_quota_are_enforced() {
        let dispatcher = Dispatcher::new(
            DispatchLimits {
                max_queue_depth: 10,
                max_per_tenant_in_flight: 1,
                max_input_bytes: 1_000,
            },
            1_000,
        );
        dispatcher.register_worker(worker("w1", 0, 100)).unwrap_or_else(|e| panic!("{e}"));
        let first = dispatcher
            .dispatch(request("op1", "t1", 5_000), 100)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(matches!(first, WorkOutcome::Pending { .. }));
        let second = dispatcher
            .dispatch(request("op2", "t1", 5_000), 101)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(matches!(second, WorkOutcome::Unavailable { .. }));
        let cancelled = dispatcher.cancel("op1", "u1", 102);
        assert!(matches!(cancelled, WorkOutcome::Cancelled { .. }));
    }
}
