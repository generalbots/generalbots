//! Pure commit flow helpers: publish, reconcile, reopen and bindings.

use super::{
    AccessDecision, CommitBackend, CommitIdentity, CommitOutcome, CommitOutcomeStatus,
    PreparedCommit, PublishOutcome, Reconciliation, SourceMapSummary,
};
use crate::error::CoreError;
use crate::format::{DocumentFormat, EnvelopeKind};
use crate::input::detect_envelope;
use crate::limits::Limits;
use crate::opc::inventory::OpcPackage;
use crate::sha256::sha256;
use crate::xml::XmlSourceMap;

pub(super) fn publish_once(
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

pub(super) fn reconcile_required(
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

pub(super) fn validate_envelope_for(format: DocumentFormat, bytes: &[u8]) -> Result<(), CoreError> {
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

pub(super) fn binding_digest(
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
