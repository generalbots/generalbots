//! Recoverable conditional-commit protocol with an in-memory test adapter.

use std::collections::{BTreeMap, HashSet};

use crate::error::CoreError;
use crate::format::{DocumentFormat, EnvelopeKind};
use crate::input::detect_envelope;
use crate::limits::Limits;
use crate::opc::inventory::OpcPackage;
use crate::sha256::sha256;
use crate::verify::{verify_and_require, VerificationRequest};
use crate::xml::XmlSourceMap;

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
    validate_envelope_for(request.format, &request.original)?;
    validate_envelope_for(request.format, &request.candidate)?;
    let _original_map = rebuild_source_map(request.format, &request.original, limits)?;
    let _candidate_map = rebuild_source_map(request.format, &request.candidate, limits)?;
    let original_sha256 = sha256(&request.original);
    let candidate_sha256 = sha256(&request.candidate);
    let binding = binding_digest(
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
                reconcile_required(prepared, backend, limits)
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
    publish_once(prepared, backend, limits)
}

fn publish_once(
    prepared: &PreparedCommit,
    backend: &mut impl CommitBackend,
    limits: &Limits,
) -> Result<CommitOutcome, CoreError> {
    match backend.conditional_publish(
        &prepared.identity.file,
        &prepared.identity.revision,
        &prepared.candidate,
    )? {
        PublishOutcome::Published { version } => finish_committed(prepared, version, backend, limits),
        PublishOutcome::PreconditionFailed => {
            Err(CoreError::Conflict("conditional publish precondition failed"))
        }
        PublishOutcome::AcknowledgementLost => {
            let pending = CommitOutcome {
                identity: prepared.identity.clone(),
                binding: prepared.binding,
                status: CommitOutcomeStatus::ReconcileRequired,
                published_version: String::new(),
                candidate_sha256: prepared.candidate_sha256,
                source_map: None,
                replayed: false,
            };
            backend.record_outcome(&pending)?;
            Err(CoreError::ReconcileRequired)
        }
    }
}

fn reconcile_required(
    prepared: &PreparedCommit,
    backend: &mut impl CommitBackend,
    limits: &Limits,
) -> Result<CommitOutcome, CoreError> {
    match backend.reconcile(&prepared.identity, &prepared.candidate_sha256)? {
        Reconciliation::Published { version } => {
            finish_committed(prepared, version, backend, limits)
        }
        Reconciliation::NotPublished => {
            if backend.recheck_access(&prepared.identity)? != AccessDecision::Allowed {
                return Err(CoreError::PermissionDenied);
            }
            let current = backend.current_version(&prepared.identity.file)?;
            match current.as_deref() {
                Some(version) if version == prepared.identity.revision.as_str() => {
                    publish_once(prepared, backend, limits)
                }
                Some(_) => Err(CoreError::Conflict("stale base revision")),
                None => Err(CoreError::Conflict("file is not present in provider")),
            }
        }
        Reconciliation::Unknown => Err(CoreError::ReconcileRequired),
    }
}

fn finish_committed(
    prepared: &PreparedCommit,
    version: String,
    backend: &mut impl CommitBackend,
    limits: &Limits,
) -> Result<CommitOutcome, CoreError> {
    let source_map = rebuild_source_map(prepared.format, &prepared.candidate, limits)?;
    let outcome = CommitOutcome {
        identity: prepared.identity.clone(),
        binding: prepared.binding,
        status: CommitOutcomeStatus::Committed,
        published_version: version,
        candidate_sha256: prepared.candidate_sha256,
        source_map: Some(source_map),
        replayed: false,
    };
    backend.record_outcome(&outcome)?;
    Ok(outcome)
}

fn validate_envelope_for(format: DocumentFormat, bytes: &[u8]) -> Result<(), CoreError> {
    let detected = detect_envelope(bytes);
    let matches = match format {
        DocumentFormat::Xml => detected == EnvelopeKind::Xml,
        DocumentFormat::Docx | DocumentFormat::Xlsx | DocumentFormat::Pptx => {
            detected == EnvelopeKind::OpcZip
        }
    };
    if matches {
        Ok(())
    } else {
        Err(CoreError::TypeMismatch {
            declared: format.as_str(),
            detected: detected.as_str(),
        })
    }
}

/// Rebuilds a fresh source-map summary from candidate bytes.
pub fn rebuild_source_map(
    format: DocumentFormat,
    bytes: &[u8],
    limits: &Limits,
) -> Result<SourceMapSummary, CoreError> {
    match format {
        DocumentFormat::Xml => {
            let map = XmlSourceMap::parse(bytes, limits)?;
            let root_local = match map.element(map.root) {
                Some(element) => element.local.clone(),
                None => String::new(),
            };
            let canonical = format!("xml:{}:{}", map.elements.len(), root_local);
            Ok(SourceMapSummary {
                kind: "xml",
                node_count: map.elements.len(),
                part_count: 0,
                main_entry: root_local,
                digest: sha256(canonical.as_bytes()),
            })
        }
        DocumentFormat::Docx | DocumentFormat::Xlsx | DocumentFormat::Pptx => {
            let package = OpcPackage::parse(bytes.to_vec(), limits)?;
            if package.document_format != format {
                return Err(CoreError::TypeMismatch {
                    declared: format.as_str(),
                    detected: package.document_format.as_str(),
                });
            }
            package.require_preservation_allowed()?;
            let canonical = format!(
                "{}:{}:{}:{}",
                format.as_str(),
                package.members.len(),
                package.main_part,
                crate::sha256::hex(&package.package_sha256)
            );
            Ok(SourceMapSummary {
                kind: format.as_str(),
                node_count: package.members.len(),
                part_count: package.members.len(),
                main_entry: package.main_part,
                digest: sha256(canonical.as_bytes()),
            })
        }
    }
}

fn binding_digest(
    identity: &CommitIdentity,
    format: DocumentFormat,
    original_sha256: [u8; 32],
    candidate_sha256: [u8; 32],
) -> [u8; 32] {
    let mut data: Vec<u8> = Vec::new();
    for field in [
        identity.actor.as_str(),
        identity.tenant.as_str(),
        identity.file.as_str(),
        identity.revision.as_str(),
        identity.request_id.as_str(),
        identity.operation_id.as_str(),
    ] {
        let bytes = field.as_bytes();
        data.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
        data.extend_from_slice(bytes);
    }
    data.extend_from_slice(format.as_str().as_bytes());
    data.extend_from_slice(&original_sha256);
    data.extend_from_slice(&candidate_sha256);
    sha256(&data)
}

fn stage_key(identity: &CommitIdentity) -> String {
    format!(
        "stage:{}:{}:{}:{}",
        identity.tenant, identity.file, identity.request_id, identity.operation_id
    )
}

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
