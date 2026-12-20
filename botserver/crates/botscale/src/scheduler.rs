//! Leased, fenced scheduler/worker coordination (#4562).
//!
//! Claims use monotonic generation fences and short leases. Long work renews
//! only while current; completion/cancellation checks the fence. A provider
//! call that may have been accepted before a crash becomes `outcome_unknown`.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

use botcontracts::jobs::{AttemptRecord, JobRecord, JobState, Lease};

use crate::lock;

struct State {
    jobs: HashMap<String, JobRecord>,
    occurrences: HashMap<String, String>,
    attempts: Vec<AttemptRecord>,
    attempt_counter: u64,
    draining: bool,
}

pub struct SchedulerStore {
    state: Mutex<State>,
}

impl SchedulerStore {
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: Mutex::new(State {
                jobs: HashMap::new(),
                occurrences: HashMap::new(),
                attempts: Vec::new(),
                attempt_counter: 0,
                draining: false,
            }),
        }
    }

    /// Enqueue once per deterministic occurrence key. Repeated ticks/restarts
    /// return the existing job id.
    pub fn enqueue(&self, job: JobRecord) -> Result<String, String> {
        if job.job_id.trim().is_empty()
            || job.tenant_id.trim().is_empty()
            || job.occurrence_key.trim().is_empty()
            || job.idempotency_key.trim().is_empty()
        {
            return Err("job, tenant, occurrence and idempotency keys are required".to_string());
        }
        let mut state = lock(&self.state);
        if let Some(existing) = state.occurrences.get(&job.occurrence_key) {
            return Ok(existing.clone());
        }
        let id = job.job_id.clone();
        state
            .occurrences
            .insert(job.occurrence_key.clone(), id.clone());
        state.jobs.insert(id.clone(), job);
        Ok(id)
    }

    /// Atomically claim one due job for a role. Fairness selects the tenant
    /// with the fewest currently running jobs first.
    pub fn claim(
        &self,
        owner: &str,
        role: &str,
        now_ms: i64,
        lease_ms: i64,
    ) -> Result<Option<JobRecord>, String> {
        if owner.trim().is_empty() || role.trim().is_empty() || lease_ms <= 0 {
            return Err("owner, role and positive lease are required".to_string());
        }
        let mut state = lock(&self.state);
        if state.draining {
            return Ok(None);
        }
        let mut running_by_tenant: BTreeMap<String, u32> = BTreeMap::new();
        for job in state.jobs.values() {
            if job.state == JobState::Running {
                *running_by_tenant.entry(job.tenant_id.clone()).or_insert(0) += 1;
            }
        }
        let candidate_id = state
            .jobs
            .values()
            .filter(|job| {
                job.role.as_str() == role
                    && job.state.is_claimable()
                    && job.next_attempt_at_ms <= now_ms
                    && job.attempts < job.max_attempts
            })
            .min_by(|a, b| {
                let load_a = running_by_tenant.get(&a.tenant_id).copied().unwrap_or(0);
                let load_b = running_by_tenant.get(&b.tenant_id).copied().unwrap_or(0);
                load_a
                    .cmp(&load_b)
                    .then_with(|| a.attempts.cmp(&b.attempts))
                    .then_with(|| a.occurrence_key.cmp(&b.occurrence_key))
            })
            .map(|job| job.job_id.clone());
        let Some(job_id) = candidate_id else {
            return Ok(None);
        };
        state.attempt_counter += 1;
        let attempt_number = state.attempt_counter;
        let snapshot = {
            let Some(job) = state.jobs.get_mut(&job_id) else {
                return Ok(None);
            };
            job.generation = job.generation.saturating_add(1);
            job.attempts = job.attempts.saturating_add(1);
            job.state = JobState::Running;
            job.lease = Some(Lease {
                owner: owner.to_string(),
                generation: job.generation,
                expires_at_ms: now_ms.saturating_add(lease_ms),
            });
            job.clone()
        };
        state.attempts.push(AttemptRecord {
            attempt_id: format!("attempt-{attempt_number}"),
            job_id: job_id.clone(),
            owner: owner.to_string(),
            generation: snapshot.generation,
            started_at_ms: now_ms,
            finished_at_ms: None,
            status: "running".to_string(),
        });
        Ok(Some(snapshot))
    }

    pub fn renew(
        &self,
        job_id: &str,
        owner: &str,
        generation: u64,
        new_deadline_ms: i64,
    ) -> Result<(), String> {
        let mut state = lock(&self.state);
        let job = state
            .jobs
            .get_mut(job_id)
            .ok_or_else(|| "unknown job".to_string())?;
        let lease = job.lease.as_mut().ok_or_else(|| "job has no lease".to_string())?;
        if lease.owner.as_str() != owner || lease.generation != generation {
            return Err("stale fence on renew".to_string());
        }
        lease.renew(owner, generation, new_deadline_ms)
    }

    pub fn complete(
        &self,
        job_id: &str,
        owner: &str,
        generation: u64,
        result_ref: Option<String>,
        now_ms: i64,
    ) -> Result<(), String> {
        let mut state = lock(&self.state);
        let (result, generation_for_attempt) = {
            let job = state
                .jobs
                .get_mut(job_id)
                .ok_or_else(|| "unknown job".to_string())?;
            job.complete(owner, generation, result_ref)?;
            ((), job.generation)
        };
        if let Some(attempt) = state
            .attempts
            .iter_mut()
            .rev()
            .find(|attempt| attempt.job_id.as_str() == job_id && attempt.generation == generation_for_attempt)
        {
            attempt.finished_at_ms = Some(now_ms);
            attempt.status = "completed".to_string();
        }
        let _ = result;
        Ok(())
    }

    pub fn fail(
        &self,
        job_id: &str,
        owner: &str,
        generation: u64,
        retryable: bool,
        now_ms: i64,
        backoff_ms: i64,
    ) -> Result<(), String> {
        let mut state = lock(&self.state);
        let can_retry = {
            let job = state
                .jobs
                .get_mut(job_id)
                .ok_or_else(|| "unknown job".to_string())?;
            if !job.fence_matches(owner, generation) {
                return Err("stale fence on failure".to_string());
            }
            let can_retry = retryable && job.attempts < job.max_attempts;
            job.lease = None;
            if can_retry {
                job.state = JobState::Queued;
                job.next_attempt_at_ms = now_ms.saturating_add(backoff_ms.max(0));
            } else {
                job.state = JobState::Failed;
                job.outcome = Some("terminal failure".to_string());
            }
            can_retry
        };
        if let Some(attempt) = state
            .attempts
            .iter_mut()
            .rev()
            .find(|attempt| attempt.job_id.as_str() == job_id && attempt.generation == generation)
        {
            attempt.finished_at_ms = Some(now_ms);
            attempt.status = if can_retry { "retryable" } else { "failed" }.to_string();
        }
        Ok(())
    }

    pub fn mark_outcome_unknown(
        &self,
        job_id: &str,
        owner: &str,
        generation: u64,
        reason: &str,
        now_ms: i64,
    ) -> Result<(), String> {
        let mut state = lock(&self.state);
        {
            let job = state
                .jobs
                .get_mut(job_id)
                .ok_or_else(|| "unknown job".to_string())?;
            job.mark_outcome_unknown(owner, generation, reason)?;
        }
        if let Some(attempt) = state
            .attempts
            .iter_mut()
            .rev()
            .find(|attempt| attempt.job_id.as_str() == job_id && attempt.generation == generation)
        {
            attempt.finished_at_ms = Some(now_ms);
            attempt.status = "outcome_unknown".to_string();
        }
        Ok(())
    }

    pub fn drain(&self) {
        lock(&self.state).draining = true;
    }

    pub fn resume(&self) {
        lock(&self.state).draining = false;
    }

    #[must_use]
    pub fn is_draining(&self) -> bool {
        lock(&self.state).draining
    }

    #[must_use]
    pub fn job(&self, job_id: &str) -> Option<JobRecord> {
        lock(&self.state).jobs.get(job_id).cloned()
    }

    #[must_use]
    pub fn attempts(&self, job_id: &str) -> Vec<AttemptRecord> {
        lock(&self.state)
            .attempts
            .iter()
            .filter(|attempt| attempt.job_id.as_str() == job_id)
            .cloned()
            .collect()
    }

    #[must_use]
    pub fn queue_age_ms(&self, role: &str, now_ms: i64) -> Option<i64> {
        let state = lock(&self.state);
        state
            .jobs
            .values()
            .filter(|job| job.role.as_str() == role && job.state.is_claimable())
            .map(|job| now_ms.saturating_sub(job.next_attempt_at_ms).max(0))
            .max()
    }
}

impl Default for SchedulerStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(id: &str, tenant: &str, occurrence: &str) -> JobRecord {
        let mut record = JobRecord::queued(id, tenant, "office", occurrence, format!("idem-{id}"));
        record.next_attempt_at_ms = 0;
        record
    }

    #[test]
    fn two_schedulers_create_one_intent_and_one_result() {
        let store = SchedulerStore::new();
        assert_eq!(
            store.enqueue(job("j1", "t1", "t1:digest:100")).ok(),
            Some("j1".to_string())
        );
        assert_eq!(
            store.enqueue(job("j2", "t1", "t1:digest:100")).ok(),
            Some("j1".to_string())
        );
        let first = store
            .claim("scheduler-a", "office", 10, 100)
            .unwrap_or_else(|e| panic!("{e}"));
        let second = store
            .claim("scheduler-b", "office", 11, 100)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(first.is_some());
        assert!(second.is_none());
        let claimed = first.unwrap_or_else(|| panic!("claim missing"));
        assert!(store.complete("j1", "scheduler-a", claimed.generation, Some("out".into()), 20).is_ok());
        assert!(store.complete("j1", "scheduler-b", claimed.generation, Some("out2".into()), 21).is_err());
    }

    #[test]
    fn stale_owner_cannot_finish_later_claim_after_lease_expiry() {
        let store = SchedulerStore::new();
        store.enqueue(job("j1", "t1", "occ-1")).unwrap_or_else(|e| panic!("{e}"));
        let first = store
            .claim("owner-a", "office", 10, 5)
            .unwrap_or_else(|e| panic!("{e}"))
            .unwrap_or_else(|| panic!("missing claim"));
        // Simulate expiry by failing with retryable and reclaiming
        assert!(store.fail("j1", "owner-a", first.generation, true, 20, 0).is_ok());
        let second = store
            .claim("owner-b", "office", 21, 50)
            .unwrap_or_else(|e| panic!("{e}"))
            .unwrap_or_else(|| panic!("missing claim"));
        assert_eq!(second.generation, first.generation + 1);
        assert!(store.complete("j1", "owner-a", first.generation, Some("old".into()), 22).is_err());
        assert!(store.complete("j1", "owner-b", second.generation, Some("new".into()), 23).is_ok());
    }

    #[test]
    fn busy_tenant_cannot_starve_other_tenant_and_drain_stops_claims() {
        let store = SchedulerStore::new();
        for n in 0..3 {
            store
                .enqueue(job(&format!("a{n}"), "tenant-a", &format!("a-occ-{n}")))
                .unwrap_or_else(|e| panic!("{e}"));
        }
        store
            .enqueue(job("b0", "tenant-b", "b-occ-0"))
            .unwrap_or_else(|e| panic!("{e}"));
        let first = store
            .claim("w1", "office", 10, 100)
            .unwrap_or_else(|e| panic!("{e}"))
            .unwrap_or_else(|| panic!("missing"));
        assert_eq!(first.tenant_id, "tenant-a");
        let second = store
            .claim("w2", "office", 10, 100)
            .unwrap_or_else(|e| panic!("{e}"))
            .unwrap_or_else(|| panic!("missing"));
        assert_eq!(second.tenant_id, "tenant-b");
        store.drain();
        assert!(store
            .claim("w3", "office", 10, 100)
            .map(|job| job.is_none())
            .unwrap_or(false));
    }

    #[test]
    fn provider_acceptance_without_response_becomes_outcome_unknown() {
        let store = SchedulerStore::new();
        store.enqueue(job("mail-1", "t1", "occ-mail")).unwrap_or_else(|e| panic!("{e}"));
        let claimed = store
            .claim("w1", "office", 10, 100)
            .unwrap_or_else(|e| panic!("{e}"))
            .unwrap_or_else(|| panic!("missing"));
        assert!(store
            .mark_outcome_unknown("mail-1", "w1", claimed.generation, "provider accepted, response lost", 20)
            .is_ok());
        assert_eq!(
            store.job("mail-1").map(|job| job.state),
            Some(JobState::OutcomeUnknown)
        );
        assert!(store
            .claim("w2", "office", 30, 100)
            .map(|job| job.is_none())
            .unwrap_or(false));
    }
}
