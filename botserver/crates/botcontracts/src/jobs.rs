//! Durable job, lease and fencing contracts (#4562).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
    OutcomeUnknown,
}

impl JobState {
    #[must_use]
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }

    #[must_use]
    pub fn is_claimable(self) -> bool {
        matches!(self, Self::Queued | Self::Failed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lease {
    pub owner: String,
    pub generation: u64,
    pub expires_at_ms: i64,
}

impl Lease {
    #[must_use]
    pub fn active(&self, now_ms: i64) -> bool {
        !self.owner.trim().is_empty() && self.generation > 0 && now_ms < self.expires_at_ms
    }

    pub fn renew(&mut self, owner: &str, generation: u64, new_expiry_ms: i64) -> Result<(), String> {
        if self.owner.as_str() != owner || self.generation != generation {
            return Err("stale lease owner or generation".to_string());
        }
        if new_expiry_ms <= self.expires_at_ms {
            return Err("lease deadline must advance".to_string());
        }
        self.expires_at_ms = new_expiry_ms;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobRecord {
    pub job_id: String,
    pub tenant_id: String,
    pub role: String,
    pub occurrence_key: String,
    pub state: JobState,
    pub generation: u64,
    pub lease: Option<Lease>,
    pub attempts: u32,
    pub max_attempts: u32,
    pub next_attempt_at_ms: i64,
    pub idempotency_key: String,
    pub outcome: Option<String>,
    pub result_ref: Option<String>,
}

impl JobRecord {
    pub fn queued(
        job_id: impl Into<String>,
        tenant_id: impl Into<String>,
        role: impl Into<String>,
        occurrence_key: impl Into<String>,
        idempotency_key: impl Into<String>,
    ) -> Self {
        Self {
            job_id: job_id.into(),
            tenant_id: tenant_id.into(),
            role: role.into(),
            occurrence_key: occurrence_key.into(),
            state: JobState::Queued,
            generation: 0,
            lease: None,
            attempts: 0,
            max_attempts: 5,
            next_attempt_at_ms: 0,
            idempotency_key: idempotency_key.into(),
            outcome: None,
            result_ref: None,
        }
    }

    #[must_use]
    pub fn fence_matches(&self, owner: &str, generation: u64) -> bool {
        self.lease
            .as_ref()
            .is_some_and(|lease| lease.owner.as_str() == owner && lease.generation == generation)
    }

    /// Completion/cancellation must be fenced: a former owner cannot finish or
    /// unlock a later claim.
    pub fn complete(
        &mut self,
        owner: &str,
        generation: u64,
        result_ref: Option<String>,
    ) -> Result<(), String> {
        if !self.fence_matches(owner, generation) {
            return Err("stale fence on completion".to_string());
        }
        self.state = JobState::Completed;
        self.result_ref = result_ref;
        self.lease = None;
        Ok(())
    }

    /// A provider may have accepted a non-idempotent operation. Never retry
    /// blindly; record explicit unknown until reconciliation.
    pub fn mark_outcome_unknown(
        &mut self,
        owner: &str,
        generation: u64,
        reason: impl Into<String>,
    ) -> Result<(), String> {
        if !self.fence_matches(owner, generation) {
            return Err("stale fence on outcome_unknown".to_string());
        }
        self.state = JobState::OutcomeUnknown;
        self.outcome = Some(reason.into());
        self.lease = None;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttemptRecord {
    pub attempt_id: String,
    pub job_id: String,
    pub owner: String,
    pub generation: u64,
    pub started_at_ms: i64,
    pub finished_at_ms: Option<i64>,
    pub status: String,
}

/// Deterministic occurrence key prevents repeated ticks, restarts or DST
/// changes from creating multiple intents for one schedule instant.
#[must_use]
pub fn occurrence_key(tenant_id: &str, job_name: &str, intended_instant_ms: i64) -> String {
    let bucket = intended_instant_ms.div_euclid(60_000) * 60_000;
    format!("{tenant_id}:{job_name}:{bucket}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn occurrence_key_is_stable_for_same_minute() {
        let a = occurrence_key("t1", "digest", 1_700_000_001_000);
        let b = occurrence_key("t1", "digest", 1_700_000_059_999);
        assert_eq!(a, b);
        assert_ne!(a, occurrence_key("t2", "digest", 1_700_000_001_000));
    }

    #[test]
    fn stale_owner_cannot_complete_or_unlock_later_claim() {
        let mut job = JobRecord::queued("j1", "t1", "office", "occ", "idem");
        job.lease = Some(Lease {
            owner: "a".to_string(),
            generation: 3,
            expires_at_ms: 100,
        });
        assert!(job.complete("a", 2, None).is_err());
        assert!(job.complete("b", 3, None).is_err());
        assert!(job.complete("a", 3, Some("out".to_string())).is_ok());
        assert_eq!(job.state, JobState::Completed);
    }

    #[test]
    fn ambiguous_external_effect_is_explicit_unknown() {
        let mut job = JobRecord::queued("j2", "t1", "mail", "occ", "idem");
        job.lease = Some(Lease {
            owner: "w1".to_string(),
            generation: 1,
            expires_at_ms: 50,
        });
        assert!(job.mark_outcome_unknown("w1", 1, "provider accepted, response lost").is_ok());
        assert_eq!(job.state, JobState::OutcomeUnknown);
        assert!(!job.state.is_claimable());
    }
}
