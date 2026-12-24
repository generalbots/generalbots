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

// -------------------------------------------------------------- C09 verification

#[test]
fn verification_passes_standalone_rename_and_denies_unchanged_or_extra_edits() {
    let original = b"<root><p>old</p></root>";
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
        replacement: "new".to_string(),
        context: Vec::new(),
    };
    let splice = resolve_operation(&map, &operation, DocumentFormat::Xml).unwrap();
    let (start, end) = splice.range();
    let candidate =
        apply_splices(original, std::slice::from_ref(&splice), &Limits::default()).unwrap();
    let allowed = AllowedChange {
        part: None,
        start,
        end,
        replacement: splice.replacement().to_vec(),
        effect: SemanticEffect {
            kind: EffectKind::ReplaceText,
            target: "root/p".to_string(),
        },
    };
    let request = VerificationRequest {
        format: DocumentFormat::Xml,
        original_sha256: sha256(original),
        allowed_changes: vec![allowed.clone()],
        required_values: vec![RequiredValue {
            part: None,
            selector: selector.clone(),
            expected: "new".to_string(),
        }],
        required_evidence: vec!["visual".to_string()],
        evidence: vec![EvidenceItem {
            name: "visual".to_string(),
            required: true,
            status: CheckStatus::Passed,
            detail: "optional visual check passed".to_string(),
        }],
    };
    let outcome =
        verify_and_require(&request, original, &candidate, &Limits::default()).unwrap();
    assert!(outcome.report.passed());
    assert!(outcome.report.first_failure().is_none());
    assert!(outcome.reopened.is_some());

    let unchanged = verify_candidate(&request, original, original, &Limits::default());
    assert!(!unchanged.report.passed());
    assert!(unchanged.report.checks.iter().any(|check| {
        check.name == "intended_value[0]" && check.status == CheckStatus::Failed
    }));
    assert_eq!(
        unchanged.require_verified().unwrap_err().code(),
        "verification_failed"
    );

    let extra_original = b"<root><p>old</p><p>keep</p></root>".to_vec();
    let extra_map = XmlSourceMap::parse(&extra_original, &Limits::default()).unwrap();
    let mut extra_operation = operation.clone();
    extra_operation.revision = sha256(&extra_original);
    extra_operation.selector = TargetSelector::Text {
        path: vec![root_step("root"), step(None, "p", Some(0))],
        text_index: 0,
    };
    let splice = resolve_operation(&extra_map, &extra_operation, DocumentFormat::Xml).unwrap();
    let extra_second = Splice::text(19, 23, "BOOM", EscapeContext::Text).unwrap();
    let (allowed_range_start, allowed_range_end) = splice.range();
    let candidate_with_extra = apply_splices(
        &extra_original,
        &[splice, extra_second],
        &Limits::default(),
    )
    .unwrap();
    let extra_request = VerificationRequest {
        format: DocumentFormat::Xml,
        original_sha256: sha256(&extra_original),
        allowed_changes: vec![AllowedChange {
            part: None,
            start: allowed_range_start,
            end: allowed_range_end,
            replacement: b"new".to_vec(),
            effect: SemanticEffect {
                kind: EffectKind::ReplaceText,
                target: "root/p[0]".to_string(),
            },
        }],
        required_values: vec![RequiredValue {
            part: None,
            selector: extra_operation.selector.clone(),
            expected: "new".to_string(),
        }],
        required_evidence: Vec::new(),
        evidence: Vec::new(),
    };
    let extra_report =
        verify_candidate(&extra_request, &extra_original, &candidate_with_extra, &Limits::default());
    assert!(!extra_report.report.passed());
    assert!(extra_report.report.checks.iter().any(|check| {
        check.name == "intended_byte_ranges" && check.status == CheckStatus::Failed
    }));
}

#[test]
fn verification_missing_required_evidence_denies_and_optional_unverified_is_visible() {
    let original = b"<root/>";
    let request = VerificationRequest {
        format: DocumentFormat::Xml,
        original_sha256: sha256(original),
        allowed_changes: Vec::new(),
        required_values: Vec::new(),
        required_evidence: vec!["required-proof".to_string()],
        evidence: vec![EvidenceItem {
            name: "optional-visual".to_string(),
            required: false,
            status: CheckStatus::Unverified,
            detail: "visual comparison not run".to_string(),
        }],
    };
    let outcome = verify_candidate(&request, original, original, &Limits::default());
    assert!(!outcome.report.passed());
    assert!(outcome.report.optional_unverified.contains(&"optional-visual".to_string()));
    assert!(outcome.report.checks.iter().any(|check| {
        check.name == "evidence:required-proof" && check.status == CheckStatus::Failed
    }));

    let optional_only = VerificationRequest {
        required_evidence: Vec::new(),
        ..request
    };
    let ok = verify_and_require(&optional_only, original, original, &Limits::default()).unwrap();
    assert!(ok.report.passed());
    assert!(ok.report.optional_unverified.contains(&"optional-visual".to_string()));
    assert!(ok.report.checks.iter().any(|check| {
        check.name == "evidence:optional-visual"
            && check.status == CheckStatus::Unverified
            && !check.required
    }));
}

#[test]
fn verification_package_edit_preserves_untouched_members_and_reopens_cold() {
    let limits = Limits::default();
    let original_document = docx_document("<w:p><w:r><w:t>Hello</w:t></w:r></w:p>");
    let original = make_docx_with_media(&original_document, b"PNGDATA");
    let package = OpcPackage::parse(original.clone(), &limits).unwrap();
    let document_map = package
        .read_xml_part("word/document.xml", &limits)
        .unwrap()
        .unwrap();
    let t_path = vec![
        step(Some(NS_W), "document", None),
        step(Some(NS_W), "body", None),
        step(Some(NS_W), "p", None),
        step(Some(NS_W), "r", None),
        step(Some(NS_W), "t", None),
    ];
    let selector = TargetSelector::Text {
        path: t_path,
        text_index: 0,
    };
    let operation = EditOperation {
        format: DocumentFormat::Docx,
        revision: sha256(document_map.bytes()),
        selector: selector.clone(),
        expected_original: "Hello".to_string(),
        replacement: "Hello World".to_string(),
        context: vec!["paragraph 1".to_string()],
    };
    let splice =
        resolve_operation(&document_map, &operation, DocumentFormat::Docx).unwrap();
    let (start, end) = splice.range();
    let new_document =
        apply_splices(document_map.bytes(), std::slice::from_ref(&splice), &limits).unwrap();
    let candidate = make_docx_with_media(&new_document, b"PNGDATA");
    let request = VerificationRequest {
        format: DocumentFormat::Docx,
        original_sha256: sha256(&original),
        allowed_changes: vec![AllowedChange {
            part: Some("word/document.xml".to_string()),
            start,
            end,
            replacement: splice.replacement().to_vec(),
            effect: SemanticEffect {
                kind: EffectKind::ReplaceText,
                target: "w:document/w:body/w:p/w:r/w:t".to_string(),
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
    let outcome = verify_and_require(&request, &original, &candidate, &limits).unwrap();
    assert!(outcome.report.passed());
    match outcome.reopened.as_ref().unwrap() {
        crate::verify::ReopenedCandidate::Opc(reopened) => {
            assert_eq!(reopened.document_format, DocumentFormat::Docx);
            let document = reopened
                .read_xml_part("word/document.xml", &limits)
                .unwrap()
                .unwrap();
            let t_nodes = document
                .elements
                .iter()
                .filter(|element| element.local == "t")
                .collect::<Vec<_>>();
            assert_eq!(document.text(t_nodes[0].text_nodes[0]).unwrap().value, "Hello World");
        }
        _ => panic!("expected OPC reopen"),
    }

    let tampered = make_docx_with_media(&new_document, b"EVIL");
    let tampered_report = verify_candidate(&request, &original, &tampered, &limits);
    assert!(!tampered_report.report.passed());
    assert!(tampered_report.report.checks.iter().any(|check| {
        check.name == "intended_byte_ranges" && check.status == CheckStatus::Failed
    }));
}

#[test]
fn verification_rejects_protected_profiles_and_identity_mismatch() {
    let limits = Limits::default();
    let original_document = docx_document("<w:p><w:r><w:t>Hello</w:t></w:r></w:p>");
    let original = make_docx(&original_document);
    let map = XmlSourceMap::parse(&original_document, &limits).unwrap();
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
        revision: sha256(&original_document),
        selector: selector.clone(),
        expected_original: "Hello".to_string(),
        replacement: "Hi".to_string(),
        context: Vec::new(),
    };
    let splice = resolve_operation(&map, &operation, DocumentFormat::Docx).unwrap();
    let (start, end) = splice.range();
    let new_document =
        apply_splices(&original_document, std::slice::from_ref(&splice), &limits).unwrap();
    let request = VerificationRequest {
        format: DocumentFormat::Docx,
        original_sha256: sha256(&original),
        allowed_changes: vec![AllowedChange {
            part: Some("word/document.xml".to_string()),
            start,
            end,
            replacement: b"Hi".to_vec(),
            effect: SemanticEffect {
                kind: EffectKind::ReplaceText,
                target: "w:document/w:body/w:p/w:r/w:t".to_string(),
            },
        }],
        required_values: vec![RequiredValue {
            part: Some("word/document.xml".to_string()),
            selector: selector.clone(),
            expected: "Hi".to_string(),
        }],
        required_evidence: Vec::new(),
        evidence: Vec::new(),
    };

    let standard = make_docx(&new_document);
    assert!(verify_and_require(&request, &original, &standard, &limits).is_ok());

    let signed = stored_zip(&[
        ("[Content_Types].xml", CONTENT_TYPES_DOCX),
        ("_rels/.rels", ROOT_RELS_DOCX),
        ("word/document.xml", new_document.as_slice()),
        ("_xmlsignatures/origin.sigs", blob(b"opaque signature")),
    ]);
    let macro_content_types: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.ms-word.document.macroEnabled.main+xml"/></Types>"#;
    let macro_enabled = stored_zip(&[
        ("[Content_Types].xml", macro_content_types),
        ("_rels/.rels", ROOT_RELS_DOCX),
        ("word/document.xml", new_document.as_slice()),
        ("word/vbaProject.bin", blob(b"opaque macros")),
    ]);
    let active = stored_zip(&[
        ("[Content_Types].xml", CONTENT_TYPES_DOCX),
        ("_rels/.rels", ROOT_RELS_DOCX),
        ("word/document.xml", new_document.as_slice()),
        ("word/embeddings/oleObject1.bin", blob(b"opaque embedded object")),
    ]);
    for (candidate, label) in [
        (&signed, "signed"),
        (&macro_enabled, "macro_enabled"),
        (&active, "active_content"),
    ] {
        let report = verify_candidate(&request, &original, candidate, &limits);
        assert!(!report.report.passed());
        assert!(report.report.checks.iter().any(|check| {
            check.name == "opc_profile"
                && check.status == CheckStatus::Failed
                && check.detail == format!("package profile is {label}")
        }));
    }

    let mismatched_identity = VerificationRequest {
        original_sha256: [0u8; 32],
        ..request
    };
    let report = verify_candidate(&mismatched_identity, &original, &standard, &limits);
    assert!(!report.report.passed());
    assert!(report.report.checks.iter().any(|check| {
        check.name == "identity_binding" && check.status == CheckStatus::Failed
    }));
}

#[test]
fn verification_rejects_changed_external_relationship_target() {
    let limits = Limits::default();
    let document = docx_document("<w:p><w:r><w:t>Hello</w:t></w:r></w:p>");
    let original_rels: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.invalid/original" TargetMode="External"/></Relationships>"#;
    let original = stored_zip(&[
        ("[Content_Types].xml", CONTENT_TYPES_DOCX),
        ("_rels/.rels", original_rels),
        ("word/document.xml", document.as_slice()),
    ]);
    let original_text = std::str::from_utf8(original_rels).unwrap();
    let target = "https://example.invalid/original";
    let start = original_text.find(target).unwrap();
    let end = start + target.len();
    let replacement = b"https://evil.invalid/changed".to_vec();
    let changed_text = original_text.replace(target, std::str::from_utf8(&replacement).unwrap());
    let candidate = stored_zip(&[
        ("[Content_Types].xml", CONTENT_TYPES_DOCX),
        ("_rels/.rels", changed_text.as_bytes()),
        ("word/document.xml", document.as_slice()),
    ]);
    let request = VerificationRequest {
        format: DocumentFormat::Docx,
        original_sha256: sha256(&original),
        allowed_changes: vec![AllowedChange {
            part: Some("_rels/.rels".to_string()),
            start,
            end,
            replacement,
            effect: SemanticEffect {
                kind: EffectKind::ReplaceAttribute,
                target: "_rels/.rels".to_string(),
            },
        }],
        required_values: Vec::new(),
        required_evidence: Vec::new(),
        evidence: Vec::new(),
    };
    let outcome = verify_candidate(&request, &original, &candidate, &limits);
    assert!(!outcome.report.passed());
    assert!(outcome.report.checks.iter().any(|check| {
        check.name == "intended_byte_ranges" && check.status == CheckStatus::Passed
    }));
    assert!(outcome.report.checks.iter().any(|check| {
        check.name == "opc_identity_bindings" && check.status == CheckStatus::Failed
    }));
    assert_eq!(
        outcome.require_verified().unwrap_err().code(),
        "verification_failed"
    );
}
