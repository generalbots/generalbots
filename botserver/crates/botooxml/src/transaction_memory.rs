//! In-memory adapter used by the conditional-commit tests.

use std::collections::{BTreeMap, HashSet};

use super::{
    stage_key, AccessDecision, CommitBackend, CommitIdentity, CommitOutcome,
    CommitOutcomeStatus, PublishOutcome, Reconciliation,
};
use crate::error::CoreError;
use crate::sha256::sha256;

#[derive(Debug, Clone)]
struct MemoryFile {
    version: String,
    bytes: Vec<u8>,
}

/// In-memory test adapter implementing [`CommitBackend`].
#[derive(Debug, Clone, Default)]
pub struct MemoryBackend {
    supports_conditional: bool,
    files: BTreeMap<String, MemoryFile>,
    recoverable: BTreeMap<(String, String), Vec<u8>>,
    stages: BTreeMap<String, Vec<u8>>,
    outcomes: BTreeMap<String, CommitOutcome>,
    revoked: HashSet<(String, String)>,
    next_sequence: u64,
    publish_count: usize,
    lost_ack_once: bool,
    precondition_failure_once: bool,
}

impl MemoryBackend {
    /// Creates an empty adapter that supports conditional updates.
    #[must_use]
    pub fn new() -> Self {
        Self {
            supports_conditional: true,
            ..Self::default()
        }
    }

    /// Creates an empty adapter with an explicit conditional-update capability.
    #[must_use]
    pub fn with_conditional_update(supports_conditional: bool) -> Self {
        Self {
            supports_conditional,
            ..Self::default()
        }
    }

    /// Seeds a file at a revision.
    pub fn seed(&mut self, file: &str, version: &str, bytes: &[u8]) {
        self.files.insert(
            file.to_string(),
            MemoryFile {
                version: version.to_string(),
                bytes: bytes.to_vec(),
            },
        );
    }

    /// Revokes an actor's access to a file.
    pub fn revoke(&mut self, actor: &str, file: &str) {
        self.revoked.insert((actor.to_string(), file.to_string()));
    }

    /// Simulates one lost publish acknowledgement (the write still happens).
    pub fn lose_next_acknowledgement(&mut self) {
        self.lost_ack_once = true;
    }

    /// Simulates one conditional-publish precondition failure without writing.
    pub fn fail_next_precondition(&mut self) {
        self.precondition_failure_once = true;
    }

    /// Current published bytes of a file.
    #[must_use]
    pub fn published_bytes(&self, file: &str) -> Option<&[u8]> {
        self.files.get(file).map(|entry| entry.bytes.as_slice())
    }

    /// Current published version of a file.
    #[must_use]
    pub fn published_version(&self, file: &str) -> Option<&str> {
        self.files.get(file).map(|entry| entry.version.as_str())
    }

    /// Number of successful conditional publishes performed.
    #[must_use]
    pub fn publish_count(&self) -> usize {
        self.publish_count
    }

    /// Staged bytes for an identity, if any.
    #[must_use]
    pub fn staged(&self, identity: &CommitIdentity) -> Option<&[u8]> {
        let key = stage_key(identity);
        self.stages.get(&key).map(Vec::as_slice)
    }

    /// Saved recoverable original for a file/revision, if any.
    #[must_use]
    pub fn recoverable(&self, file: &str, revision: &str) -> Option<&[u8]> {
        self.recoverable
            .get(&(file.to_string(), revision.to_string()))
            .map(Vec::as_slice)
    }
}

impl CommitBackend for MemoryBackend {
    fn supports_conditional_update(&self) -> bool {
        self.supports_conditional
    }

    fn save_recoverable(
        &mut self,
        file: &str,
        revision: &str,
        bytes: &[u8],
    ) -> Result<(), CoreError> {
        self.recoverable
            .insert((file.to_string(), revision.to_string()), bytes.to_vec());
        Ok(())
    }

    fn stage(&mut self, stage_key: &str, bytes: &[u8]) -> Result<(), CoreError> {
        self.stages.insert(stage_key.to_string(), bytes.to_vec());
        Ok(())
    }

    fn recheck_access(
        &mut self,
        identity: &CommitIdentity,
    ) -> Result<AccessDecision, CoreError> {
        if self
            .revoked
            .contains(&(identity.actor.clone(), identity.file.clone()))
        {
            Ok(AccessDecision::Revoked)
        } else {
            Ok(AccessDecision::Allowed)
        }
    }

    fn current_version(&mut self, file: &str) -> Result<Option<String>, CoreError> {
        Ok(self.files.get(file).map(|entry| entry.version.clone()))
    }

    fn conditional_publish(
        &mut self,
        file: &str,
        expected_version: &str,
        bytes: &[u8],
    ) -> Result<PublishOutcome, CoreError> {
        if !self.supports_conditional {
            return Err(CoreError::CommitRefused(
                "provider cannot guarantee conditional update",
            ));
        }
        if self.precondition_failure_once {
            self.precondition_failure_once = false;
            return Ok(PublishOutcome::PreconditionFailed);
        }
        let Some(existing) = self.files.get(file) else {
            return Ok(PublishOutcome::PreconditionFailed);
        };
        if existing.version.as_str() != expected_version {
            return Ok(PublishOutcome::PreconditionFailed);
        }
        self.next_sequence = self.next_sequence.saturating_add(1);
        let version = format!("v{}", self.next_sequence);
        self.files.insert(
            file.to_string(),
            MemoryFile {
                version: version.clone(),
                bytes: bytes.to_vec(),
            },
        );
        self.publish_count += 1;
        if self.lost_ack_once {
            self.lost_ack_once = false;
            Ok(PublishOutcome::AcknowledgementLost)
        } else {
            Ok(PublishOutcome::Published { version })
        }
    }

    fn load_outcome(&mut self, request_id: &str) -> Result<Option<CommitOutcome>, CoreError> {
        Ok(self.outcomes.get(request_id).cloned())
    }

    fn record_outcome(&mut self, outcome: &CommitOutcome) -> Result<(), CoreError> {
        self.outcomes
            .insert(outcome.identity.request_id.clone(), outcome.clone());
        Ok(())
    }

    fn reconcile(
        &mut self,
        identity: &CommitIdentity,
        candidate_sha256: &[u8; 32],
    ) -> Result<Reconciliation, CoreError> {
        let key = stage_key(identity);
        let Some(staged) = self.stages.get(&key) else {
            return Ok(Reconciliation::Unknown);
        };
        if sha256(staged) != *candidate_sha256 {
            return Ok(Reconciliation::Unknown);
        }
        let Some(current) = self.files.get(&identity.file) else {
            return Ok(Reconciliation::NotPublished);
        };
        if sha256(&current.bytes) == *candidate_sha256 {
            Ok(Reconciliation::Published {
                version: current.version.clone(),
            })
        } else {
            Ok(Reconciliation::NotPublished)
        }
    }

    fn has_unresolved_reconciliation(&mut self, file: &str) -> Result<bool, CoreError> {
        Ok(self.outcomes.values().any(|outcome| {
            outcome.status == CommitOutcomeStatus::ReconcileRequired
                && outcome.identity.file.as_str() == file
        }))
    }
}
