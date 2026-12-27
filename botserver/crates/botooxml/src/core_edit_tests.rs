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

// -------------------------------------------------------- C06/C07 edit/splice

#[test]
fn target_selects_second_identical_word_and_refuses_stale_or_ambiguous() {
    let original = b"<root><p>same</p><p>same</p></root>";
    let map = XmlSourceMap::parse(original, &Limits::default()).unwrap();
    let revision = sha256(original);
    let selector = TargetSelector::Text {
        path: vec![root_step("root"), step(None, "p", Some(1))],
        text_index: 0,
    };
    let operation = EditOperation {
        format: DocumentFormat::Xml,
        revision,
        selector: selector.clone(),
        expected_original: "same".to_string(),
        replacement: "changed".to_string(),
        context: vec!["paragraph-2".to_string()],
    };
    let splice = resolve_operation(&map, &operation, DocumentFormat::Xml).unwrap();
    let (candidate, rebuilt) =
        apply_xml_splices(original, &[splice], &Limits::default()).unwrap();
    assert_eq!(candidate.as_slice(), &b"<root><p>same</p><p>changed</p></root>"[..]);
    assert_eq!(selector_value(&map, &selector).unwrap(), "same");
    assert_eq!(selector_value(&rebuilt, &selector).unwrap(), "changed");
    assert!(matches!(
        resolve_operation(&rebuilt, &operation, DocumentFormat::Xml),
        Err(CoreError::StaleRevision)
    ));

    let mut stale_value = operation.clone();
    stale_value.revision = sha256(&rebuilt.bytes().to_vec());
    stale_value.expected_original = "other".to_string();
    assert!(matches!(
        resolve_operation(&rebuilt, &stale_value, DocumentFormat::Xml),
        Err(CoreError::StaleValue(_))
    ));

    let ambiguous = EditOperation {
        selector: TargetSelector::Text {
            path: vec![root_step("root"), step(None, "p", None)],
            text_index: 0,
        },
        ..operation.clone()
    };
    assert!(matches!(
        resolve_operation(&map, &ambiguous, DocumentFormat::Xml),
        Err(CoreError::AmbiguousTarget(_))
    ));
    assert!(matches!(
        resolve_operation(&map, &operation, DocumentFormat::Docx),
        Err(CoreError::CrossAppOperation(_))
    ));
    assert_eq!(
        resolve_operation(&map, &operation, DocumentFormat::Docx)
            .unwrap_err()
            .code(),
        "cross_app_operation"
    );
}

#[test]
fn target_attribute_escapes_once_and_round_trips() {
    let original = b"<root><p id=\"a\"/></root>";
    let map = XmlSourceMap::parse(original, &Limits::default()).unwrap();
    let selector = TargetSelector::Attribute {
        path: vec![root_step("root"), step(None, "p", None)],
        namespace: None,
        local: "id".to_string(),
    };
    let operation = EditOperation {
        format: DocumentFormat::Xml,
        revision: sha256(original),
        selector: selector.clone(),
        expected_original: "a".to_string(),
        replacement: "b&c\"d<e".to_string(),
        context: Vec::new(),
    };
    let splice = resolve_operation(&map, &operation, DocumentFormat::Xml).unwrap();
    let (candidate, rebuilt) =
        apply_xml_splices(original, &[splice], &Limits::default()).unwrap();
    assert_eq!(
        candidate.as_slice(),
        &b"<root><p id=\"b&amp;c&quot;d&lt;e\"/></root>"[..]
    );
    assert_eq!(selector_value(&rebuilt, &selector).unwrap(), "b&c\"d<e");
}

#[test]
fn splices_apply_in_any_order_preserve_bytes_and_refuse_unsafe_edits() {
    let original = "line1\n😀 &amp; tail\nline3".as_bytes();
    let line3_start = std::str::from_utf8(original)
        .unwrap()
        .find("line3")
        .unwrap();
    let first = Splice::text(0, 5, "LONGER-LINE-1", EscapeContext::Text).unwrap();
    let second = Splice::text(
        line3_start,
        line3_start + 5,
        "x",
        EscapeContext::Text,
    )
    .unwrap();
    let candidate_a =
        apply_splices(original, &[first.clone(), second.clone()], &Limits::default()).unwrap();
    let candidate_b =
        apply_splices(original, &[second, first], &Limits::default()).unwrap();
    assert_eq!(candidate_a, candidate_b);
    assert_eq!(
        candidate_a.as_slice(),
        "LONGER-LINE-1\n😀 &amp; tail\nx".as_bytes()
    );

    let emoji_source = "😀".as_bytes();
    let inside_emoji = Splice::raw(1, 2, b"x".to_vec());
    assert!(matches!(
        apply_splices(emoji_source, &[inside_emoji], &Limits::default()),
        Err(CoreError::InvalidSplice(_))
    ));
    let entity_source = b"<r>&amp;</r>";
    let inside_entity = Splice::raw(5, 7, b"x".to_vec());
    assert!(matches!(
        apply_splices(entity_source, &[inside_entity], &Limits::default()),
        Err(CoreError::InvalidSplice(_))
    ));
    let overlap_a = Splice::text(0, 3, "a", EscapeContext::Text).unwrap();
    let overlap_b = Splice::text(2, 5, "b", EscapeContext::Text).unwrap();
    assert!(matches!(
        apply_splices(original, &[overlap_a, overlap_b], &Limits::default()),
        Err(CoreError::InvalidSplice(_))
    ));
    let insert_a = Splice::text(2, 2, "a", EscapeContext::Text).unwrap();
    let insert_b = Splice::text(2, 2, "b", EscapeContext::Text).unwrap();
    assert!(matches!(
        apply_splices(original, &[insert_a, insert_b], &Limits::default()),
        Err(CoreError::InvalidSplice(_))
    ));
    let replacement = Splice::text(0, 2, "a", EscapeContext::Text).unwrap();
    let boundary_insert = Splice::text(2, 2, "b", EscapeContext::Text).unwrap();
    assert!(matches!(
        apply_splices(original, &[replacement, boundary_insert], &Limits::default()),
        Err(CoreError::InvalidSplice(_))
    ));

    let expansion = Splice::text(0, 1, "much longer", EscapeContext::Text).unwrap();
    let tight = Limits {
        max_candidate_bytes: original.len() as u64 + 5,
        ..Limits::default()
    };
    assert!(matches!(
        apply_splices(original, &[expansion], &tight),
        Err(CoreError::Limit { counter: "candidate_bytes", .. })
    ));
    let exact_candidate_len = original.len() as u64 + "much longer".len() as u64 - 1;
    let exact = Limits {
        max_candidate_bytes: exact_candidate_len,
        ..Limits::default()
    };
    assert!(apply_splices(
        original,
        &[Splice::text(0, 1, "much longer", EscapeContext::Text).unwrap()],
        &exact
    )
    .is_ok());

    let two_splices = [first_text(), second_text()];
    let splice_ok = Limits {
        max_splices: 2,
        ..Limits::default()
    };
    assert!(apply_splices(original, &two_splices, &splice_ok).is_ok());
    let splice_low = Limits {
        max_splices: 1,
        ..Limits::default()
    };
    assert!(matches!(
        apply_splices(original, &two_splices, &splice_low),
        Err(CoreError::Limit { counter: "splices", .. })
    ));

    assert!(matches!(
        Splice::text(0, 1, "\u{0001}", EscapeContext::Text),
        Err(CoreError::InvalidSplice(_))
    ));
    let malformed = Splice::raw(5, 9, b"<".to_vec());
    assert!(apply_xml_splices(b"<r>abcd</r>", &[malformed], &Limits::default()).is_err());

    let escaped = Splice::text(3, 4, "<a&b>", EscapeContext::Text).unwrap();
    let (out, reparsed) =
        apply_xml_splices(b"<r>x</r>", &[escaped], &Limits::default()).unwrap();
    assert_eq!(out.as_slice(), &b"<r>&lt;a&amp;b&gt;</r>"[..]);
    assert_eq!(reparsed.text(0).unwrap().value, "<a&b>");
}

#[test]
fn failed_splice_operation_discards_entire_candidate() {
    let limits = Limits::default();
    let original = b"<root><p>old</p><p>keep</p></root>";
    let good = Splice::text(9, 12, "new", EscapeContext::Text).unwrap();
    let overlap = Splice::raw(11, 13, b"X".to_vec());
    assert!(matches!(
        apply_splices(original, &[good.clone(), overlap], &limits),
        Err(CoreError::InvalidSplice(_))
    ));
    assert_eq!(&original[..], &b"<root><p>old</p><p>keep</p></root>"[..]);

    let malformed = Splice::raw(19, 23, b"<broken".to_vec());
    assert!(matches!(
        apply_xml_splices(original, &[good, malformed], &limits),
        Err(CoreError::InvalidXml(_))
    ));
    assert_eq!(&original[..], &b"<root><p>old</p><p>keep</p></root>"[..]);
}

fn first_text() -> Splice {
    Splice::text(0, 1, "X", EscapeContext::Text).unwrap()
}

fn second_text() -> Splice {
    Splice::text(2, 3, "Y", EscapeContext::Text).unwrap()
}

#[test]
fn second_edit_resolves_against_new_revision() {
    let original = b"<root><p>one</p><p>two</p></root>";
    let first_map = XmlSourceMap::parse(original, &Limits::default()).unwrap();
    let selector = |path: Vec<ElementStep>| TargetSelector::Text { path, text_index: 0 };
    let first = EditOperation {
        format: DocumentFormat::Xml,
        revision: sha256(original),
        selector: selector(vec![root_step("root"), step(None, "p", Some(0))]),
        expected_original: "one".to_string(),
        replacement: "ONE".to_string(),
        context: Vec::new(),
    };
    let splice = resolve_operation(&first_map, &first, DocumentFormat::Xml).unwrap();
    let (middle, middle_map) =
        apply_xml_splices(original, &[splice], &Limits::default()).unwrap();
    let second = EditOperation {
        format: DocumentFormat::Xml,
        revision: sha256(&middle),
        selector: selector(vec![root_step("root"), step(None, "p", Some(1))]),
        expected_original: "two".to_string(),
        replacement: "TWO".to_string(),
        context: Vec::new(),
    };
    let splice = resolve_operation(&middle_map, &second, DocumentFormat::Xml).unwrap();
    let (final_bytes, final_map) =
        apply_xml_splices(&middle, &[splice], &Limits::default()).unwrap();
    assert_eq!(final_bytes.as_slice(), &b"<root><p>ONE</p><p>TWO</p></root>"[..]);
    assert_eq!(final_map.elements.len(), 3);
}
