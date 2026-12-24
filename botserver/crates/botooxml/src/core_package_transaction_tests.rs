//! XLSX/PPTX package transaction matrix tests split from the core tests.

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

const NS_S: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const NS_P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const NS_A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const XLSX_CONTENT_TYPES: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#;
const XLSX_ROOT_RELS: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
const XLSX_WORKBOOK: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#;
const XLSX_WORKBOOK_RELS: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#;
const PPTX_CONTENT_TYPES: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/><Override PartName="/ppt/slides/slide1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/></Types>"#;
const PPTX_ROOT_RELS: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/></Relationships>"#;
const PPTX_PRESENTATION: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?><p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId id="256" r:id="rId1"/></p:sldIdLst></p:presentation>"#;
const PPTX_PRESENTATION_RELS: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/></Relationships>"#;

fn xlsx_sheet(text: &str) -> Vec<u8> {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="{NS_S}"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>{text}</t></is></c></row></sheetData></worksheet>"#
    )
    .into_bytes()
}

fn make_xlsx(sheet_xml: &[u8]) -> Vec<u8> {
    stored_zip(&[
        ("[Content_Types].xml", XLSX_CONTENT_TYPES),
        ("_rels/.rels", XLSX_ROOT_RELS),
        ("xl/workbook.xml", XLSX_WORKBOOK),
        ("xl/_rels/workbook.xml.rels", XLSX_WORKBOOK_RELS),
        ("xl/worksheets/sheet1.xml", sheet_xml),
    ])
}

fn pptx_slide(text: &str) -> Vec<u8> {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><p:sld xmlns:p="{NS_P}" xmlns:a="{NS_A}"><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#
    )
    .into_bytes()
}

fn make_pptx(slide_xml: &[u8]) -> Vec<u8> {
    stored_zip(&[
        ("[Content_Types].xml", PPTX_CONTENT_TYPES),
        ("_rels/.rels", PPTX_ROOT_RELS),
        ("ppt/presentation.xml", PPTX_PRESENTATION),
        ("ppt/_rels/presentation.xml.rels", PPTX_PRESENTATION_RELS),
        ("ppt/slides/slide1.xml", slide_xml),
    ])
}

struct PackageMatrixCase<'a> {
    format: DocumentFormat,
    main_part: &'a str,
    part: &'a str,
    selector: &'a TargetSelector,
    allowed_start: usize,
    allowed_end: usize,
    replacement: &'a [u8],
    expected_value: &'a str,
    filename: &'a str,
}

fn assert_package_transaction_matrix(
    case: &PackageMatrixCase<'_>,
    original: &[u8],
    candidate: &[u8],
    tampered: &[u8],
    limits: &Limits,
) {
    // No-op: exact original bytes survive, cold reopen succeeds, one publish.
    let no_op_request = VerificationRequest {
        format: case.format,
        original_sha256: sha256(original),
        allowed_changes: Vec::new(),
        required_values: Vec::new(),
        required_evidence: Vec::new(),
        evidence: Vec::new(),
    };
    verify_and_require(&no_op_request, original, original, limits).unwrap();
    let no_op_prepared = prepare_verified_commit(
        CommitRequest {
            identity: identity_for(case.filename, "req-noop", "op-noop", "rev-1"),
            format: case.format,
            original: original.to_vec(),
            candidate: original.to_vec(),
        },
        &no_op_request,
        limits,
    )
    .unwrap();
    let mut no_op_backend = MemoryBackend::new();
    no_op_backend.seed(case.filename, "rev-1", original);
    let no_op_outcome = commit(&no_op_prepared, &mut no_op_backend, limits).unwrap();
    assert_eq!(no_op_outcome.status, CommitOutcomeStatus::Committed);
    assert_eq!(
        no_op_outcome.source_map.as_ref().unwrap().kind,
        case.format.as_str()
    );
    assert_eq!(no_op_backend.publish_count(), 1);
    assert_eq!(
        no_op_backend.published_bytes(case.filename).unwrap(),
        original
    );
    let no_op_published = no_op_backend.published_bytes(case.filename).unwrap().to_vec();
    drop(no_op_backend);
    let reopened_no_op = OpcPackage::parse(no_op_published, limits).unwrap();
    assert_eq!(reopened_no_op.document_format, case.format);
    assert_eq!(reopened_no_op.main_part, case.main_part);

    // Authorized edit: verification, publish and cold reopen of the part.
    let edit_request = VerificationRequest {
        format: case.format,
        original_sha256: sha256(original),
        allowed_changes: vec![AllowedChange {
            part: Some(case.part.to_string()),
            start: case.allowed_start,
            end: case.allowed_end,
            replacement: case.replacement.to_vec(),
            effect: SemanticEffect {
                kind: EffectKind::ReplaceText,
                target: case.part.to_string(),
            },
        }],
        required_values: vec![RequiredValue {
            part: Some(case.part.to_string()),
            selector: (*case.selector).clone(),
            expected: case.expected_value.to_string(),
        }],
        required_evidence: Vec::new(),
        evidence: Vec::new(),
    };
    let verified = verify_and_require(&edit_request, original, candidate, limits).unwrap();
    match verified.reopened.as_ref().unwrap() {
        crate::verify::ReopenedCandidate::Opc(package) => {
            assert_eq!(package.document_format, case.format);
            let part_map = package.read_xml_part(case.part, limits).unwrap().unwrap();
            assert_eq!(
                selector_value(&part_map, case.selector).unwrap(),
                case.expected_value
            );
        }
        _ => panic!("expected package reopen"),
    }
    let edit_prepared_a = prepare_verified_commit(
        CommitRequest {
            identity: identity_for(case.filename, "req-edit-a", "op-edit-a", "rev-1"),
            format: case.format,
            original: original.to_vec(),
            candidate: candidate.to_vec(),
        },
        &edit_request,
        limits,
    )
    .unwrap();
    let mut edit_backend = MemoryBackend::new();
    edit_backend.seed(case.filename, "rev-1", original);
    let edit_outcome = commit(&edit_prepared_a, &mut edit_backend, limits).unwrap();
    assert_eq!(edit_outcome.status, CommitOutcomeStatus::Committed);
    assert_eq!(
        edit_outcome.source_map.as_ref().unwrap().kind,
        case.format.as_str()
    );
    assert_eq!(edit_backend.publish_count(), 1);
    assert_eq!(
        edit_backend.staged(edit_prepared_a.identity()).unwrap(),
        candidate
    );
    assert_eq!(
        edit_backend.recoverable(case.filename, "rev-1").unwrap(),
        original
    );
    assert_eq!(
        edit_backend.published_bytes(case.filename).unwrap(),
        candidate
    );
    let published_edit = edit_backend.published_bytes(case.filename).unwrap().to_vec();
    drop(edit_backend);
    let reopened_edit = OpcPackage::parse(published_edit, limits).unwrap();
    assert_eq!(reopened_edit.document_format, case.format);
    let reopened_part = reopened_edit.read_xml_part(case.part, limits).unwrap().unwrap();
    assert_eq!(
        selector_value(&reopened_part, case.selector).unwrap(),
        case.expected_value
    );

    // Concurrency: two verified writers on one base yield one winner.
    let edit_prepared_b = prepare_verified_commit(
        CommitRequest {
            identity: identity_for(case.filename, "req-edit-b", "op-edit-b", "rev-1"),
            format: case.format,
            original: original.to_vec(),
            candidate: candidate.to_vec(),
        },
        &edit_request,
        limits,
    )
    .unwrap();
    let mut concurrency_backend = MemoryBackend::new();
    concurrency_backend.seed(case.filename, "rev-1", original);
    assert!(commit(&edit_prepared_a, &mut concurrency_backend, limits).is_ok());
    assert_eq!(
        commit(&edit_prepared_b, &mut concurrency_backend, limits)
            .unwrap_err()
            .code(),
        "conflict"
    );
    assert_eq!(concurrency_backend.publish_count(), 1);
    assert_eq!(
        concurrency_backend.published_bytes(case.filename).unwrap(),
        candidate
    );

    // Failure: a wrong edit is refused before storage, zero source writes.
    let mut untouched_backend = MemoryBackend::new();
    untouched_backend.seed(case.filename, "rev-1", original);
    match prepare_verified_commit(
        CommitRequest {
            identity: identity_for(case.filename, "req-tampered", "op-tampered", "rev-1"),
            format: case.format,
            original: original.to_vec(),
            candidate: tampered.to_vec(),
        },
        &edit_request,
        limits,
    ) {
        Ok(prepared) => {
            let _ = commit(&prepared, &mut untouched_backend, limits);
        }
        Err(error) => assert_eq!(error.code(), "verification_failed"),
    }
    let tampered_report = verify_candidate(&edit_request, original, tampered, limits);
    assert!(!tampered_report.report.passed());
    assert_eq!(untouched_backend.publish_count(), 0);
    assert_eq!(
        untouched_backend.published_bytes(case.filename).unwrap(),
        original
    );

    // Lost acknowledgement: publish once, then retry reconciles without republish.
    let lost_prepared = prepare_verified_commit(
        CommitRequest {
            identity: identity_for(case.filename, "req-lost", "op-lost", "rev-1"),
            format: case.format,
            original: original.to_vec(),
            candidate: candidate.to_vec(),
        },
        &edit_request,
        limits,
    )
    .unwrap();
    let mut lost_backend = MemoryBackend::new();
    lost_backend.seed(case.filename, "rev-1", original);
    lost_backend.lose_next_acknowledgement();
    assert_eq!(
        commit(&lost_prepared, &mut lost_backend, limits)
            .unwrap_err()
            .code(),
        "reconcile_required"
    );
    assert_eq!(lost_backend.publish_count(), 1);
    assert_eq!(
        lost_backend.published_bytes(case.filename).unwrap(),
        candidate
    );
    let blocked_prepared = prepare_commit(
        CommitRequest {
            identity: identity_for(case.filename, "req-blocked", "op-blocked", "rev-1"),
            format: case.format,
            original: original.to_vec(),
            candidate: candidate.to_vec(),
        },
        limits,
    )
    .unwrap();
    assert_eq!(
        commit(&blocked_prepared, &mut lost_backend, limits)
            .unwrap_err()
            .code(),
        "reconcile_required"
    );
    assert_eq!(lost_backend.publish_count(), 1);
    assert_eq!(
        lost_backend.published_bytes(case.filename).unwrap(),
        candidate
    );
    let retried_prepared = prepare_verified_commit(
        CommitRequest {
            identity: identity_for(case.filename, "req-lost", "op-lost", "rev-1"),
            format: case.format,
            original: original.to_vec(),
            candidate: candidate.to_vec(),
        },
        &edit_request,
        limits,
    )
    .unwrap();
    let reconciled = commit(&retried_prepared, &mut lost_backend, limits).unwrap();
    assert_eq!(reconciled.status, CommitOutcomeStatus::Committed);
    assert_eq!(
        reconciled.source_map.as_ref().unwrap().kind,
        case.format.as_str()
    );
    assert_eq!(lost_backend.publish_count(), 1);
    assert_eq!(
        lost_backend.published_bytes(case.filename).unwrap(),
        candidate
    );
}

#[test]
fn c11_package_transaction_matrix_xlsx() {
    let limits = Limits::default();
    let original_sheet = xlsx_sheet("Old");
    let map = XmlSourceMap::parse(&original_sheet, &limits).unwrap();
    let selector = TargetSelector::Text {
        path: vec![
            step(Some(NS_S), "worksheet", None),
            step(Some(NS_S), "sheetData", None),
            step(Some(NS_S), "row", None),
            step(Some(NS_S), "c", None),
            step(Some(NS_S), "is", None),
            step(Some(NS_S), "t", None),
        ],
        text_index: 0,
    };
    let operation = EditOperation {
        format: DocumentFormat::Xlsx,
        revision: sha256(&original_sheet),
        selector: selector.clone(),
        expected_original: "Old".to_string(),
        replacement: "New".to_string(),
        context: Vec::new(),
    };
    let splice = resolve_operation(&map, &operation, DocumentFormat::Xlsx).unwrap();
    let (start, end) = splice.range();
    let replacement = splice.replacement().to_vec();
    let new_sheet = apply_splices(&original_sheet, &[splice], &limits).unwrap();
    let evil_operation = EditOperation {
        replacement: "Evil".to_string(),
        ..operation
    };
    let evil_splice = resolve_operation(&map, &evil_operation, DocumentFormat::Xlsx).unwrap();
    let evil_sheet = apply_splices(&original_sheet, &[evil_splice], &limits).unwrap();
    let original = make_xlsx(&original_sheet);
    let candidate = make_xlsx(&new_sheet);
    let tampered = make_xlsx(&evil_sheet);
    let case = PackageMatrixCase {
        format: DocumentFormat::Xlsx,
        main_part: "xl/workbook.xml",
        part: "xl/worksheets/sheet1.xml",
        selector: &selector,
        allowed_start: start,
        allowed_end: end,
        replacement: &replacement,
        expected_value: "New",
        filename: "book.xlsx",
    };
    assert_package_transaction_matrix(&case, &original, &candidate, &tampered, &limits);
}

#[test]
fn c11_package_transaction_matrix_pptx() {
    let limits = Limits::default();
    let original_slide = pptx_slide("Old slide");
    let map = XmlSourceMap::parse(&original_slide, &limits).unwrap();
    let selector = TargetSelector::Text {
        path: vec![
            step(Some(NS_P), "sld", None),
            step(Some(NS_P), "cSld", None),
            step(Some(NS_P), "spTree", None),
            step(Some(NS_P), "sp", None),
            step(Some(NS_P), "txBody", None),
            step(Some(NS_A), "p", None),
            step(Some(NS_A), "r", None),
            step(Some(NS_A), "t", None),
        ],
        text_index: 0,
    };
    let operation = EditOperation {
        format: DocumentFormat::Pptx,
        revision: sha256(&original_slide),
        selector: selector.clone(),
        expected_original: "Old slide".to_string(),
        replacement: "New slide".to_string(),
        context: Vec::new(),
    };
    let splice = resolve_operation(&map, &operation, DocumentFormat::Pptx).unwrap();
    let (start, end) = splice.range();
    let replacement = splice.replacement().to_vec();
    let new_slide = apply_splices(&original_slide, &[splice], &limits).unwrap();
    let evil_operation = EditOperation {
        replacement: "Evil slide".to_string(),
        ..operation
    };
    let evil_splice = resolve_operation(&map, &evil_operation, DocumentFormat::Pptx).unwrap();
    let evil_slide = apply_splices(&original_slide, &[evil_splice], &limits).unwrap();
    let original = make_pptx(&original_slide);
    let candidate = make_pptx(&new_slide);
    let tampered = make_pptx(&evil_slide);
    let case = PackageMatrixCase {
        format: DocumentFormat::Pptx,
        main_part: "ppt/presentation.xml",
        part: "ppt/slides/slide1.xml",
        selector: &selector,
        allowed_start: start,
        allowed_end: end,
        replacement: &replacement,
        expected_value: "New slide",
        filename: "deck.pptx",
    };
    assert_package_transaction_matrix(&case, &original, &candidate, &tampered, &limits);
}
