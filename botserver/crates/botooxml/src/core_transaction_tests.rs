//! Core OOXML tests split by domain (moved from the original long test module).

use super::*;
use crate::edit::splice::Splice;
use crate::edit::target::{resolve_operation, selector_value, EditOperation, ElementStep, TargetSelector};
use crate::edit::{apply_splices, apply_xml_splices, EscapeContext};
use crate::error::CoreError;
use crate::format::{DeclaredFormat, DocumentFormat, EnvelopeKind};
use crate::input::{detect_envelope, validate_envelope};
use crate::limits::Limits;
use crate::opc::relationships::{
    traverse_parts, verify_external_targets, Relationships, RELATIONSHIPS_NAMESPACE,
};
use crate::opc::inventory::{MemberRole, OpcPackage};
use crate::report::{CheckStatus, EvidenceItem};
use crate::sha256::sha256;
use crate::transaction::{
    commit, prepare_commit, prepare_verified_commit, CommitIdentity, CommitOutcomeStatus,
    CommitRequest, MemoryBackend,
};
use crate::verify::{
    verify_and_require, verify_candidate, AllowedChange, EffectKind, RequiredValue,
    SemanticEffect, VerificationRequest,
};
use crate::xml::XmlSourceMap;
use crate::zip::{crc32, ZipArchive};
use flate2::write::DeflateEncoder;
use flate2::Compression as FlateCompression;
use std::io::Write;

// ---------------------------------------------------------- C10/C11 transaction

fn identity(request_id: &str, operation_id: &str, revision: &str) -> CommitIdentity {
    identity_for("doc.xml", request_id, operation_id, revision)
}

fn xml_rename_request(original: &[u8], replacement: &str) -> (Vec<u8>, Vec<u8>) {
    let map = XmlSourceMap::parse(original, &Limits::default()).unwrap();
    let selector = TargetSelector::Text {
        path: vec![root_step("root"), step(None, "p", None)],
        text_index: 0,
    };
    let operation = EditOperation {
        format: DocumentFormat::Xml,
        revision: sha256(original),
        selector,
        expected_original: "old".to_string(),
        replacement: replacement.to_string(),
        context: Vec::new(),
    };
    let splice = resolve_operation(&map, &operation, DocumentFormat::Xml).unwrap();
    let candidate = apply_splices(original, &[splice], &Limits::default()).unwrap();
    (replacement.as_bytes().to_vec(), candidate)
}

#[test]
fn transaction_standalone_idempotent_conflict_revocation_and_reconciliation() {
    let limits = Limits::default();
    let original = b"<root><p>old</p></root>".to_vec();
    let (_, candidate) = xml_rename_request(&original, "new");
    let mut backend = MemoryBackend::new();
    backend.seed("doc.xml", "rev-1", &original);
    let request = CommitRequest {
        identity: identity("req-1", "op-1", "rev-1"),
        format: DocumentFormat::Xml,
        original: original.clone(),
        candidate: candidate.clone(),
    };
    let prepared = prepare_commit(request.clone(), &limits).unwrap();
    let outcome = commit(&prepared, &mut backend, &limits).unwrap();
    assert_eq!(outcome.status, CommitOutcomeStatus::Committed);
    assert!(!outcome.replayed);
    assert_eq!(outcome.published_version, "v1");
    assert_eq!(outcome.candidate_sha256, sha256(&candidate));
    assert_eq!(outcome.source_map.as_ref().unwrap().kind, "xml");
    assert_eq!(backend.publish_count(), 1);
    assert_eq!(backend.published_bytes("doc.xml").unwrap(), candidate.as_slice());
    assert_eq!(backend.recoverable("doc.xml", "rev-1").unwrap(), original.as_slice());
    assert_eq!(backend.staged(prepared.identity()).unwrap(), candidate.as_slice());
    let published = backend.published_bytes("doc.xml").unwrap().to_vec();
    drop(backend);
    let reopened = XmlSourceMap::parse(&published, &limits).unwrap();
    assert_eq!(reopened.text(0).unwrap().value, "new");

    let mut backend = MemoryBackend::new();
    backend.seed("doc.xml", "rev-1", &original);
    let prepared_a = prepare_commit(request.clone(), &limits).unwrap();
    let first = commit(&prepared_a, &mut backend, &limits).unwrap();
    let prepared_replay = prepare_commit(request.clone(), &limits).unwrap();
    let replay = commit(&prepared_replay, &mut backend, &limits).unwrap();
    assert!(replay.replayed);
    assert_eq!(replay.published_version, first.published_version);
    assert_eq!(backend.publish_count(), 1);

    let (_, changed_candidate) = xml_rename_request(&original, "changed-again");
    let changed = CommitRequest {
        candidate: changed_candidate,
        ..request.clone()
    };
    let changed_prepared = prepare_commit(changed, &limits).unwrap();
    let conflict = commit(&changed_prepared, &mut backend, &limits).unwrap_err();
    assert_eq!(conflict.code(), "conflict");
    assert_eq!(backend.publish_count(), 1);

    let stale = CommitRequest {
        identity: identity("req-2", "op-1", "rev-1"),
        ..request.clone()
    };
    let stale_prepared = prepare_commit(stale, &limits).unwrap();
    assert_eq!(
        commit(&stale_prepared, &mut backend, &limits)
            .unwrap_err()
            .code(),
        "conflict"
    );
    assert_eq!(backend.publish_count(), 1);

    let mut revoked_backend = MemoryBackend::new();
    revoked_backend.seed("doc.xml", "rev-1", &original);
    revoked_backend.revoke("alice", "doc.xml");
    let prepared_revoked =
        prepare_commit(request.clone(), &limits).unwrap();
    let denied = commit(&prepared_revoked, &mut revoked_backend, &limits).unwrap_err();
    assert_eq!(denied.code(), "permission_denied");
    assert_eq!(revoked_backend.publish_count(), 0);
    assert_eq!(revoked_backend.published_bytes("doc.xml").unwrap(), original.as_slice());

    let mut no_conditional = MemoryBackend::with_conditional_update(false);
    no_conditional.seed("doc.xml", "rev-1", &original);
    let prepared_no_conditional = prepare_commit(request, &limits).unwrap();
    let refused = commit(&prepared_no_conditional, &mut no_conditional, &limits).unwrap_err();
    assert_eq!(refused.code(), "commit_refused");
    assert_eq!(no_conditional.publish_count(), 0);
    assert_eq!(no_conditional.published_bytes("doc.xml").unwrap(), original.as_slice());
}

#[test]
fn transaction_two_writers_one_winner_and_lost_ack_requires_reconciliation() {
    let limits = Limits::default();
    let original = b"<root><p>old</p></root>".to_vec();
    let (_, candidate_a) = xml_rename_request(&original, "writer-a");
    let (_, candidate_b) = xml_rename_request(&original, "writer-b");
    let mut backend = MemoryBackend::new();
    backend.seed("doc.xml", "rev-1", &original);
    let request_a = CommitRequest {
        identity: identity("req-a", "op-a", "rev-1"),
        format: DocumentFormat::Xml,
        original: original.clone(),
        candidate: candidate_a.clone(),
    };
    let request_b = CommitRequest {
        identity: identity("req-b", "op-b", "rev-1"),
        format: DocumentFormat::Xml,
        original: original.clone(),
        candidate: candidate_b,
    };
    let prepared_a = prepare_commit(request_a, &limits).unwrap();
    let prepared_b = prepare_commit(request_b, &limits).unwrap();
    assert!(commit(&prepared_a, &mut backend, &limits).is_ok());
    assert_eq!(
        commit(&prepared_b, &mut backend, &limits)
            .unwrap_err()
            .code(),
        "conflict"
    );
    assert_eq!(backend.publish_count(), 1);
    assert_eq!(backend.published_bytes("doc.xml").unwrap(), candidate_a.as_slice());
    assert_eq!(
        commit(&prepared_b, &mut backend, &limits)
            .unwrap_err()
            .code(),
        "conflict"
    );
    assert_eq!(backend.publish_count(), 1);
    assert_eq!(backend.published_bytes("doc.xml").unwrap(), candidate_a.as_slice());

    let mut lost_backend = MemoryBackend::new();
    lost_backend.seed("doc.xml", "rev-1", &original);
    lost_backend.lose_next_acknowledgement();
    let request_lost = CommitRequest {
        identity: identity("req-lost", "op-lost", "rev-1"),
        format: DocumentFormat::Xml,
        original: original.clone(),
        candidate: candidate_a.clone(),
    };
    let prepared_lost = prepare_commit(request_lost.clone(), &limits).unwrap();
    assert_eq!(
        commit(&prepared_lost, &mut lost_backend, &limits)
            .unwrap_err()
            .code(),
        "reconcile_required"
    );
    assert_eq!(lost_backend.publish_count(), 1);
    assert_eq!(lost_backend.published_bytes("doc.xml").unwrap(), candidate_a.as_slice());

    let (_, other_candidate) = xml_rename_request(&original, "other-writer");
    let other_request = CommitRequest {
        identity: identity("req-other", "op-other", "rev-1"),
        format: DocumentFormat::Xml,
        original: original.clone(),
        candidate: other_candidate,
    };
    let prepared_other = prepare_commit(other_request, &limits).unwrap();
    assert_eq!(
        commit(&prepared_other, &mut lost_backend, &limits)
            .unwrap_err()
            .code(),
        "reconcile_required"
    );
    assert_eq!(lost_backend.publish_count(), 1);

    let reconciled_prepared = prepare_commit(request_lost, &limits).unwrap();
    let reconciled = commit(&reconciled_prepared, &mut lost_backend, &limits).unwrap();
    assert_eq!(reconciled.status, CommitOutcomeStatus::Committed);
    assert_eq!(reconciled.published_version, "v1");
    assert_eq!(lost_backend.publish_count(), 1);
    assert_eq!(lost_backend.published_bytes("doc.xml").unwrap(), candidate_a.as_slice());
}

#[test]
fn transaction_package_authorized_edit_cold_reopens_and_denies_extra_edit() {
    let limits = Limits::default();
    let original_document = docx_document("<w:p><w:r><w:t>Hello</w:t></w:r></w:p>");
    let original = make_docx_with_media(&original_document, b"PNGDATA");
    let package = OpcPackage::parse(original.clone(), &limits).unwrap();
    let document_map = package
        .read_xml_part("word/document.xml", &limits)
        .unwrap()
        .unwrap();
    let selector = TargetSelector::Text {
        path: vec![
            step(Some(NS_W), "document", None),
            step(Some(NS_W), "body", None),
            step(Some(NS_W), "p", None),
            step(Some(NS_W), "r", None),
            step(Some(NS_W), "t", None),
        ],
        text_index: 0,
    };
    let operation = EditOperation {
        format: DocumentFormat::Docx,
        revision: sha256(document_map.bytes()),
        selector: selector.clone(),
        expected_original: "Hello".to_string(),
        replacement: "Hello World".to_string(),
        context: Vec::new(),
    };
    let splice =
        resolve_operation(&document_map, &operation, DocumentFormat::Docx).unwrap();
    let (start, end) = splice.range();
    let new_document =
        apply_splices(document_map.bytes(), std::slice::from_ref(&splice), &limits).unwrap();
    let candidate = make_docx_with_media(&new_document, b"PNGDATA");
    let verify_request = VerificationRequest {
        format: DocumentFormat::Docx,
        original_sha256: sha256(&original),
        allowed_changes: vec![AllowedChange {
            part: Some("word/document.xml".to_string()),
            start,
            end,
            replacement: splice.replacement().to_vec(),
            effect: SemanticEffect {
                kind: EffectKind::ReplaceText,
                target: "w:t".to_string(),
            },
        }],
        required_values: vec![RequiredValue {
            part: Some("word/document.xml".to_string()),
            selector,
            expected: "Hello World".to_string(),
        }],
        required_evidence: Vec::new(),
        evidence: Vec::new(),
    };
    verify_and_require(&verify_request, &original, &candidate, &limits).unwrap();

    let mut backend = MemoryBackend::new();
    backend.seed("doc.docx", "rev-pkg-1", &original);
    let mut request_identity = identity("req-pkg", "op-pkg", "rev-pkg-1");
    request_identity.file = "doc.docx".to_string();
    let prepared = prepare_verified_commit(
        CommitRequest {
            identity: request_identity.clone(),
            format: DocumentFormat::Docx,
            original: original.clone(),
            candidate: candidate.clone(),
        },
        &verify_request,
        &limits,
    )
    .unwrap();
    let outcome = commit(&prepared, &mut backend, &limits).unwrap();
    assert_eq!(outcome.status, CommitOutcomeStatus::Committed);
    assert_eq!(outcome.source_map.as_ref().unwrap().kind, "docx");
    assert_eq!(backend.publish_count(), 1);
    let published = backend.published_bytes("doc.docx").unwrap().to_vec();
    drop(backend);
    let reopened = OpcPackage::parse(published, &limits).unwrap();
    assert_eq!(reopened.document_format, DocumentFormat::Docx);
    let reopened_doc = reopened
        .read_xml_part("word/document.xml", &limits)
        .unwrap()
        .unwrap();
    let t_nodes = reopened_doc
        .elements
        .iter()
        .filter(|element| element.local == "t")
        .collect::<Vec<_>>();
    assert_eq!(
        reopened_doc.text(t_nodes[0].text_nodes[0]).unwrap().value,
        "Hello World"
    );

    let tampered = make_docx_with_media(&new_document, b"EVIL");
    let tampered_report = verify_candidate(&verify_request, &original, &tampered, &limits);
    assert!(!tampered_report.report.passed());
    let mut untouched_backend = MemoryBackend::new();
    untouched_backend.seed("doc.docx", "rev-pkg-1", &original);
    let tampered_result = prepare_verified_commit(
        CommitRequest {
            identity: request_identity,
            format: DocumentFormat::Docx,
            original: original.clone(),
            candidate: tampered,
        },
        &verify_request,
        &limits,
    );
    assert_eq!(
        tampered_result.err().map(|error| error.code()),
        Some("verification_failed")
    );
    assert_eq!(untouched_backend.publish_count(), 0);
}

#[test]
fn transaction_identity_validation_and_failed_precondition_leave_source_unchanged() {
    let limits = Limits::default();
    let original = b"<root><p>old</p></root>".to_vec();
    let (_, candidate) = xml_rename_request(&original, "new");
    let request = CommitRequest {
        identity: identity("req-pre", "op-pre", "rev-1"),
        format: DocumentFormat::Xml,
        original: original.clone(),
        candidate: candidate.clone(),
    };

    let mut bad_actor = request.clone();
    bad_actor.identity.actor = "   ".to_string();
    assert!(matches!(
        prepare_commit(bad_actor, &limits),
        Err(CoreError::InvalidEnvelope(_))
    ));
    let mut bad_file = request.clone();
    bad_file.identity.file = "doc\n.xml".to_string();
    assert!(matches!(
        prepare_commit(bad_file, &limits),
        Err(CoreError::InvalidEnvelope(_))
    ));

    let mut backend = MemoryBackend::new();
    backend.seed("doc.xml", "rev-1", &original);
    backend.fail_next_precondition();
    let prepared = prepare_commit(request, &limits).unwrap();
    assert_eq!(
        commit(&prepared, &mut backend, &limits)
            .unwrap_err()
            .code(),
        "conflict"
    );
    assert_eq!(backend.publish_count(), 0);
    assert_eq!(backend.published_bytes("doc.xml").unwrap(), original.as_slice());
    assert_eq!(backend.staged(prepared.identity()).unwrap(), candidate.as_slice());
}

#[test]
fn sha256_hex_is_stable() {
    assert_eq!(
        crate::sha256::hex(&sha256(b"abc")),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}
