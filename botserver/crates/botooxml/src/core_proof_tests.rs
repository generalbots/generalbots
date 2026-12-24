//! C11 standalone XML matrix and host adapter error-translation proofs.

use super::*;
use crate::edit::target::{resolve_operation, EditOperation, TargetSelector};
use crate::edit::apply_splices;
use crate::error::CoreError;
use crate::format::DocumentFormat;
use crate::sha256::sha256;
use crate::transaction::{
    commit, prepare_verified_commit, CommitOutcome, CommitOutcomeStatus, CommitRequest,
    MemoryBackend, PreparedCommit,
};
use crate::verify::{
    verify_and_require, verify_candidate, AllowedChange, EffectKind, RequiredValue,
    SemanticEffect, VerificationRequest,
};

#[derive(Debug, Clone, PartialEq, Eq)]
struct HostError {
    code: &'static str,
    message: String,
}

impl From<CoreError> for HostError {
    fn from(error: CoreError) -> Self {
        Self {
            code: error.code(),
            message: error.to_string(),
        }
    }
}

/// Minimal host-side facade proving the app adapter pattern preserves stable
/// machine-readable core refusal codes.
struct HostOfficeAdapter {
    backend: MemoryBackend,
}

impl HostOfficeAdapter {
    fn new(backend: MemoryBackend) -> Self {
        Self { backend }
    }

    fn prepare_verified(
        &self,
        request: CommitRequest,
        verification: &VerificationRequest,
        limits: &Limits,
    ) -> Result<PreparedCommit, HostError> {
        prepare_verified_commit(request, verification, limits).map_err(HostError::from)
    }

    fn commit(
        &mut self,
        prepared: &PreparedCommit,
        limits: &Limits,
    ) -> Result<CommitOutcome, HostError> {
        commit(prepared, &mut self.backend, limits).map_err(HostError::from)
    }
}

fn rename_fixture(
    original: &[u8],
    replacement: &str,
) -> (TargetSelector, usize, usize, Vec<u8>, Vec<u8>) {
    let map = XmlSourceMap::parse(original, &Limits::default()).unwrap();
    let selector = TargetSelector::Text {
        path: vec![root_step("root"), step(None, "p", None)],
        text_index: 0,
    };
    let operation = EditOperation {
        format: DocumentFormat::Xml,
        revision: sha256(original),
        selector: selector.clone(),
        expected_original: "old".to_string(),
        replacement: replacement.to_string(),
        context: Vec::new(),
    };
    let splice = resolve_operation(&map, &operation, DocumentFormat::Xml).unwrap();
    let (start, end) = splice.range();
    let replacement_bytes = splice.replacement().to_vec();
    let candidate = apply_splices(original, &[splice], &Limits::default()).unwrap();
    (selector, start, end, replacement_bytes, candidate)
}

fn rename_verification(
    original: &[u8],
    selector: &TargetSelector,
    start: usize,
    end: usize,
    replacement: &[u8],
) -> VerificationRequest {
    VerificationRequest {
        format: DocumentFormat::Xml,
        original_sha256: sha256(original),
        allowed_changes: vec![AllowedChange {
            part: None,
            start,
            end,
            replacement: replacement.to_vec(),
            effect: SemanticEffect {
                kind: EffectKind::ReplaceText,
                target: "root/p".to_string(),
            },
        }],
        required_values: vec![RequiredValue {
            part: None,
            selector: selector.clone(),
            expected: "new".to_string(),
        }],
        required_evidence: Vec::new(),
        evidence: Vec::new(),
    }
}

fn standalone_request(
    request_id: &str,
    operation_id: &str,
    original: &[u8],
    candidate: &[u8],
) -> CommitRequest {
    CommitRequest {
        identity: identity_for("doc.xml", request_id, operation_id, "rev-1"),
        format: DocumentFormat::Xml,
        original: original.to_vec(),
        candidate: candidate.to_vec(),
    }
}

#[test]
fn c11_standalone_xml_noop_commit_preserves_exact_bytes_and_reopens() {
    let limits = Limits::default();
    let original = b"<root><p>old</p></root>".to_vec();
    let verification = VerificationRequest {
        format: DocumentFormat::Xml,
        original_sha256: sha256(&original),
        allowed_changes: Vec::new(),
        required_values: Vec::new(),
        required_evidence: Vec::new(),
        evidence: Vec::new(),
    };
    verify_and_require(&verification, &original, &original, &limits).unwrap();
    let prepared = prepare_verified_commit(
        standalone_request("req-noop", "op-noop", &original, &original),
        &verification,
        &limits,
    )
    .unwrap();
    let mut backend = MemoryBackend::new();
    backend.seed("doc.xml", "rev-1", &original);
    let outcome = commit(&prepared, &mut backend, &limits).unwrap();
    assert_eq!(outcome.status, CommitOutcomeStatus::Committed);
    assert_eq!(outcome.source_map.as_ref().unwrap().kind, "xml");
    assert_eq!(backend.publish_count(), 1);
    assert_eq!(backend.staged(prepared.identity()).unwrap(), original.as_slice());
    assert_eq!(backend.published_bytes("doc.xml").unwrap(), original.as_slice());
    let published = backend.published_bytes("doc.xml").unwrap().to_vec();
    drop(backend);
    let reopened = XmlSourceMap::parse(&published, &limits).unwrap();
    assert_eq!(reopened.bytes(), original.as_slice());
    assert_eq!(reopened.text(0).unwrap().value, "old");
}

#[test]
fn c11_standalone_xml_tampered_local_draft_refused_before_publish() {
    let limits = Limits::default();
    let original = b"<root><p>old</p></root>".to_vec();
    let (selector, start, end, replacement, _) = rename_fixture(&original, "new");
    let (_, _, _, _, tampered) = rename_fixture(&original, "evil");
    let verification = rename_verification(&original, &selector, start, end, &replacement);
    let mut backend = MemoryBackend::new();
    backend.seed("doc.xml", "rev-1", &original);
    let result = prepare_verified_commit(
        standalone_request("req-tampered", "op-tampered", &original, &tampered),
        &verification,
        &limits,
    );
    assert_eq!(
        result.err().map(|error| error.code()),
        Some("verification_failed")
    );
    assert_eq!(backend.publish_count(), 0);
    assert_eq!(backend.published_bytes("doc.xml").unwrap(), original.as_slice());
    let report = verify_candidate(&verification, &original, &tampered, &limits);
    assert!(!report.report.passed());
}

#[test]
fn c11_adapter_translation_preserves_error_codes_and_zero_tampered_publish() {
    let limits = Limits::default();
    let original = b"<root><p>old</p></root>".to_vec();
    let (selector, start, end, replacement, candidate) = rename_fixture(&original, "new");
    let verification = rename_verification(&original, &selector, start, end, &replacement);
    let (_, _, _, _, tampered) = rename_fixture(&original, "evil");

    let mut tampered_adapter = HostOfficeAdapter::new(MemoryBackend::new());
    tampered_adapter.backend.seed("doc.xml", "rev-1", &original);
    let error = tampered_adapter
        .prepare_verified(
            standalone_request("req-tampered", "op-tampered", &original, &tampered),
            &verification,
            &limits,
        )
        .unwrap_err();
    assert_eq!(error.code, "verification_failed");
    assert!(!error.message.is_empty());
    assert_eq!(tampered_adapter.backend.publish_count(), 0);
    assert_eq!(
        tampered_adapter.backend.published_bytes("doc.xml").unwrap(),
        original.as_slice()
    );

    let mut revoked_adapter = HostOfficeAdapter::new(MemoryBackend::new());
    revoked_adapter.backend.seed("doc.xml", "rev-1", &original);
    revoked_adapter.backend.revoke("alice", "doc.xml");
    let prepared = revoked_adapter
        .prepare_verified(
            standalone_request("req-revoked", "op-revoked", &original, &candidate),
            &verification,
            &limits,
        )
        .unwrap();
    let error = revoked_adapter.commit(&prepared, &limits).unwrap_err();
    assert_eq!(error.code, "permission_denied");
    assert_eq!(revoked_adapter.backend.publish_count(), 0);
    assert_eq!(
        revoked_adapter.backend.published_bytes("doc.xml").unwrap(),
        original.as_slice()
    );

    let mut no_conditional_adapter =
        HostOfficeAdapter::new(MemoryBackend::with_conditional_update(false));
    no_conditional_adapter.backend.seed("doc.xml", "rev-1", &original);
    let prepared = no_conditional_adapter
        .prepare_verified(
            standalone_request("req-no-cond", "op-no-cond", &original, &candidate),
            &verification,
            &limits,
        )
        .unwrap();
    let error = no_conditional_adapter.commit(&prepared, &limits).unwrap_err();
    assert_eq!(error.code, "commit_refused");
    assert_eq!(no_conditional_adapter.backend.publish_count(), 0);
    assert_eq!(
        no_conditional_adapter
            .backend
            .published_bytes("doc.xml")
            .unwrap(),
        original.as_slice()
    );

    let mut stale_adapter = HostOfficeAdapter::new(MemoryBackend::new());
    stale_adapter.backend.seed("doc.xml", "rev-2", &original);
    let prepared = stale_adapter
        .prepare_verified(
            standalone_request("req-stale", "op-stale", &original, &candidate),
            &verification,
            &limits,
        )
        .unwrap();
    let error = stale_adapter.commit(&prepared, &limits).unwrap_err();
    assert_eq!(error.code, "conflict");
    assert_eq!(stale_adapter.backend.publish_count(), 0);
    assert_eq!(
        stale_adapter.backend.published_bytes("doc.xml").unwrap(),
        original.as_slice()
    );

    let mut lost_adapter = HostOfficeAdapter::new(MemoryBackend::new());
    lost_adapter.backend.seed("doc.xml", "rev-1", &original);
    lost_adapter.backend.lose_next_acknowledgement();
    let lost_request = standalone_request("req-lost", "op-lost", &original, &candidate);
    let prepared = lost_adapter
        .prepare_verified(lost_request.clone(), &verification, &limits)
        .unwrap();
    let error = lost_adapter.commit(&prepared, &limits).unwrap_err();
    assert_eq!(error.code, "reconcile_required");
    assert_eq!(lost_adapter.backend.publish_count(), 1);
    assert_eq!(
        lost_adapter.backend.published_bytes("doc.xml").unwrap(),
        candidate.as_slice()
    );
    let retried = lost_adapter
        .prepare_verified(lost_request, &verification, &limits)
        .unwrap();
    let reconciled = lost_adapter.commit(&retried, &limits).unwrap();
    assert_eq!(reconciled.status, CommitOutcomeStatus::Committed);
    assert_eq!(lost_adapter.backend.publish_count(), 1);
}

#[test]
fn c11_package_adapter_translates_refusal_codes_and_preserves_original() {
    let limits = Limits::default();
    let original = make_docx(&docx_document("<w:p><w:r><w:t>Hello</w:t></w:r></w:p>"));
    let verification = VerificationRequest {
        format: DocumentFormat::Docx,
        original_sha256: sha256(&original),
        allowed_changes: Vec::new(),
        required_values: Vec::new(),
        required_evidence: Vec::new(),
        evidence: Vec::new(),
    };
    let request = CommitRequest {
        identity: identity_for("doc.docx", "req-pkg-adapter", "op-pkg-adapter", "rev-1"),
        format: DocumentFormat::Docx,
        original: original.clone(),
        candidate: original.clone(),
    };
    let mut adapter = HostOfficeAdapter::new(MemoryBackend::new());
    adapter.backend.seed("doc.docx", "rev-1", &original);
    adapter.backend.revoke("alice", "doc.docx");
    let prepared = adapter
        .prepare_verified(request, &verification, &limits)
        .unwrap();
    let error = adapter.commit(&prepared, &limits).unwrap_err();
    assert_eq!(error.code, "permission_denied");
    assert_eq!(adapter.backend.publish_count(), 0);
    assert_eq!(
        adapter.backend.staged(prepared.identity()).unwrap(),
        original.as_slice()
    );
    assert_eq!(
        adapter.backend.published_bytes("doc.docx").unwrap(),
        original.as_slice()
    );
}
