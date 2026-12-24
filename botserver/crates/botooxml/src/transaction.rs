//! Recoverable conditional-commit protocol with an in-memory test adapter.

use crate::error::CoreError;
use crate::format::DocumentFormat;
use crate::limits::Limits;
use crate::sha256::sha256;
use crate::verify::{verify_and_require, VerificationRequest};

#[path = "transaction_flow.rs"]
mod flow;
#[path = "transaction_memory.rs"]
mod memory;

pub use self::flow::rebuild_source_map;
pub use self::memory::MemoryBackend;

/// Actor, tenant, file, base revision, request and operation binding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitIdentity {
    pub actor: String,
    pub tenant: String,
    pub file: String,
    pub revision: String,
    pub request_id: String,
    pub operation_id: String,
}

impl CommitIdentity {
    fn validate(&self) -> Result<(), CoreError> {
        for field in [
            self.actor.as_str(),
            self.tenant.as_str(),
            self.file.as_str(),
            self.revision.as_str(),
            self.request_id.as_str(),
            self.operation_id.as_str(),
        ] {
            if field.trim().is_empty() {
                return Err(CoreError::InvalidEnvelope(
                    "commit identity field is empty",
                ));
            }
            if field
                .bytes()
                .any(|byte| byte == 0 || byte == b'\n' || byte == b'\r')
            {
                return Err(CoreError::InvalidEnvelope(
                    "commit identity field contains a control separator",
                ));
            }
        }
        Ok(())
    }
}

/// Input to the pure prepare step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitRequest {
    pub identity: CommitIdentity,
    pub format: DocumentFormat,
    pub original: Vec<u8>,
    pub candidate: Vec<u8>,
}

/// Summary of a freshly rebuilt source map after reopen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceMapSummary {
    pub kind: &'static str,
    pub node_count: usize,
    pub part_count: usize,
    pub main_entry: String,
    pub digest: [u8; 32],
}

/// Verified, immutable plan ready for a host-side commit.
#[derive(Debug, Clone)]
pub struct PreparedCommit {
    identity: CommitIdentity,
    format: DocumentFormat,
    original: Vec<u8>,
    candidate: Vec<u8>,
    original_sha256: [u8; 32],
    candidate_sha256: [u8; 32],
    binding: [u8; 32],
}

impl PreparedCommit {
    /// Bound commit identity.
    #[must_use]
    pub fn identity(&self) -> &CommitIdentity {
        &self.identity
    }

    /// Bound document format.
    #[must_use]
    pub fn format(&self) -> DocumentFormat {
        self.format
    }

    /// Exact original bytes.
    #[must_use]
    pub fn original(&self) -> &[u8] {
        &self.original
    }

    /// Exact candidate bytes.
    #[must_use]
    pub fn candidate(&self) -> &[u8] {
        &self.candidate
    }

    /// SHA-256 of the original bytes.
    #[must_use]
    pub fn original_sha256(&self) -> [u8; 32] {
        self.original_sha256
    }

    /// SHA-256 of the candidate bytes.
    #[must_use]
    pub fn candidate_sha256(&self) -> [u8; 32] {
        self.candidate_sha256
    }

    /// Binding digest over identity, format and both byte identities.
    #[must_use]
    pub fn binding(&self) -> [u8; 32] {
        self.binding
    }
}

/// Outcome status recorded in the provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitOutcomeStatus {
    Committed,
    ReconcileRequired,
}

/// Durable outcome record keyed by request id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitOutcome {
    pub identity: CommitIdentity,
    pub binding: [u8; 32],
    pub status: CommitOutcomeStatus,
    pub published_version: String,
    pub candidate_sha256: [u8; 32],
    pub source_map: Option<SourceMapSummary>,
    pub replayed: bool,
}

/// Access decision returned by a host adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessDecision {
    Allowed,
    Revoked,
}

/// Result of a conditional publish attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublishOutcome {
    Published { version: String },
    PreconditionFailed,
    AcknowledgementLost,
}

/// Result of reconciling a lost acknowledgement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reconciliation {
    Published { version: String },
    NotPublished,
    Unknown,
}

/// Host-side adapter contract. The pure core never touches storage directly.
pub trait CommitBackend {
    fn supports_conditional_update(&self) -> bool;
    fn save_recoverable(
        &mut self,
        file: &str,
        revision: &str,
        bytes: &[u8],
    ) -> Result<(), CoreError>;
    fn stage(&mut self, stage_key: &str, bytes: &[u8]) -> Result<(), CoreError>;
    fn recheck_access(&mut self, identity: &CommitIdentity)
        -> Result<AccessDecision, CoreError>;
    fn current_version(&mut self, file: &str) -> Result<Option<String>, CoreError>;
    fn conditional_publish(
        &mut self,
        file: &str,
        expected_version: &str,
        bytes: &[u8],
    ) -> Result<PublishOutcome, CoreError>;
    fn load_outcome(&mut self, request_id: &str) -> Result<Option<CommitOutcome>, CoreError>;
    fn record_outcome(&mut self, outcome: &CommitOutcome) -> Result<(), CoreError>;
    fn reconcile(
        &mut self,
        identity: &CommitIdentity,
        candidate_sha256: &[u8; 32],
    ) -> Result<Reconciliation, CoreError>;
    fn has_unresolved_reconciliation(&mut self, file: &str) -> Result<bool, CoreError>;
}

/// Pure prepare/verify step: validates identity, envelope and cold reopen.
pub fn prepare_commit(
    request: CommitRequest,
    limits: &Limits,
) -> Result<PreparedCommit, CoreError> {
    request.identity.validate()?;
    limits.check_input_len(request.original.len())?;
    limits.check_input_len(request.candidate.len())?;
    flow::validate_envelope_for(request.format, &request.original)?;
    flow::validate_envelope_for(request.format, &request.candidate)?;
    let _original_map = rebuild_source_map(request.format, &request.original, limits)?;
    let _candidate_map = rebuild_source_map(request.format, &request.candidate, limits)?;
    let original_sha256 = sha256(&request.original);
    let candidate_sha256 = sha256(&request.candidate);
    let binding = flow::binding_digest(
        &request.identity,
        request.format,
        original_sha256,
        candidate_sha256,
    );
    Ok(PreparedCommit {
        identity: request.identity,
        format: request.format,
        original: request.original,
        candidate: request.candidate,
        original_sha256,
        candidate_sha256,
        binding,
    })
}

/// Verifies candidate bytes, then builds a verified immutable commit plan.
///
/// This is the normal verify -> prepare chain: a failed or extra edit is
/// refused before any backend call can happen.
pub fn prepare_verified_commit(
    request: CommitRequest,
    verification: &VerificationRequest,
    limits: &Limits,
) -> Result<PreparedCommit, CoreError> {
    if verification.format != request.format {
        return Err(CoreError::CrossAppOperation(
            "verification format does not match commit format",
        ));
    }
    let outcome = verify_and_require(
        verification,
        &request.original,
        &request.candidate,
        limits,
    )?;
    let _reopened = outcome.reopened;
    prepare_commit(request, limits)
}

/// Pure commit step over a host adapter.
///
/// Two writers on one base yield one winner; an identical retried request
/// returns the recorded outcome without publishing twice; a changed request
/// reusing a request id is refused; a lost acknowledgement records a
/// reconciliation marker and blocks other writes to the file until resolved.
pub fn commit(
    prepared: &PreparedCommit,
    backend: &mut impl CommitBackend,
    limits: &Limits,
) -> Result<CommitOutcome, CoreError> {
    if let Some(existing) = backend.load_outcome(&prepared.identity.request_id)? {
        if existing.binding != prepared.binding || existing.identity != prepared.identity {
            return Err(CoreError::Conflict(
                "request id reused for a different request",
            ));
        }
        return match existing.status {
            CommitOutcomeStatus::Committed => {
                let mut replay = existing;
                replay.replayed = true;
                Ok(replay)
            }
            CommitOutcomeStatus::ReconcileRequired => {
                flow::reconcile_required(prepared, backend, limits)
            }
        };
    }
    if backend.has_unresolved_reconciliation(&prepared.identity.file)? {
        return Err(CoreError::ReconcileRequired);
    }
    if !backend.supports_conditional_update() {
        return Err(CoreError::CommitRefused(
            "provider cannot guarantee a conditional update",
        ));
    }
    backend.save_recoverable(
        &prepared.identity.file,
        &prepared.identity.revision,
        &prepared.original,
    )?;
    backend.stage(&stage_key(&prepared.identity), &prepared.candidate)?;
    if backend.recheck_access(&prepared.identity)? != AccessDecision::Allowed {
        return Err(CoreError::PermissionDenied);
    }
    let current = backend.current_version(&prepared.identity.file)?;
    match current.as_deref() {
        Some(version) if version == prepared.identity.revision.as_str() => {}
        Some(_) => return Err(CoreError::Conflict("stale base revision")),
        None => return Err(CoreError::Conflict("file is not present in provider")),
    }
    flow::publish_once(prepared, backend, limits)
}

fn stage_key(identity: &CommitIdentity) -> String {
    format!(
        "stage:{}:{}:{}:{}",
        identity.tenant, identity.file, identity.request_id, identity.operation_id
    )
}
