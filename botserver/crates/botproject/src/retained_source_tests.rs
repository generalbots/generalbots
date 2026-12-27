//! P01/P08 — exact original bytes, integrity and binding metadata.
use super::*;

use uuid::Uuid;

#[test]
fn base64_round_trip_preserves_xml_and_binary_source_bytes() {
    let xml = b"<?xml version=\"1.0\"?>\n<Project><Name>A & B</Name></Project>\n";
    let encoded = encode_source_bytes(xml);
    assert_eq!(decode_source_bytes(&encoded).expect("decode xml"), xml);
    let binary: Vec<u8> = (0_u16..=255).map(|value| value as u8).collect();
    let encoded = encode_source_bytes(&binary);
    assert_eq!(decode_source_bytes(&encoded).expect("decode binary"), binary);
    assert_eq!(encode_source_bytes(b""), "");
    assert_eq!(decode_source_bytes("").expect("empty"), Vec::<u8>::new());
    assert_eq!(
        decode_source_bytes("SGVsbG8=").expect("hello"),
        b"Hello".to_vec()
    );
}

#[test]
fn malformed_base64_is_refused_instead_of_guessed() {
    assert!(decode_source_bytes("not base64").is_err());
    assert!(decode_source_bytes("AAA").is_err());
    assert!(decode_source_bytes("A===").is_err());
    assert!(decode_source_bytes("AA=A").is_err());
    assert!(decode_source_bytes("AA==AAAA").is_err());
    assert!(decode_source_bytes("!!!!").is_err());
}

#[test]
fn retained_source_binds_project_organization_revision_and_verifies_integrity() {
    let project_id = Uuid::from_u128(11);
    let organization_id = Uuid::from_u128(22);
    let bytes = b"original uploaded project bytes\n".to_vec();
    let source = RetainedProjectSource::from_input(
        project_id,
        organization_id,
        4,
        RetainedSourceInput {
            source_kind: "ms_project_mpp".to_string(),
            filename: "Contractor Plan.mpp".to_string(),
            content_type: canonical_content_type("ms_project_mpp").to_string(),
            bytes: bytes.clone(),
        },
    );
    assert_eq!(source.project_id, project_id);
    assert_eq!(source.organization_id, organization_id);
    assert_eq!(source.revision, 4);
    assert_eq!(source.source_kind, "ms_project_mpp");
    assert_eq!(source.filename, "Contractor Plan.mpp");
    assert_eq!(source.byte_len, bytes.len());
    assert_eq!(source.checksum, source_checksum(&bytes));
    assert!(source.bound_to(project_id, organization_id));
    assert!(!source.bound_to(project_id, Uuid::from_u128(99)));
    assert_eq!(source.decode_bytes().expect("verified original"), bytes);

    let mut corrupted = source.clone();
    corrupted.bytes_base64 = encode_source_bytes(b"tampered bytes");
    assert!(corrupted.decode_bytes().is_err());

    let mut bad_checksum = source.clone();
    bad_checksum.checksum = "0000000000000000".to_string();
    assert!(bad_checksum.decode_bytes().is_err());

    let mut bad_length = source.clone();
    bad_length.byte_len = bytes.len() + 1;
    assert!(bad_length.decode_bytes().is_err());

    let metadata = source.metadata_json();
    assert_eq!(metadata["available"], serde_json::json!(true));
    assert_eq!(metadata["revision"], serde_json::json!(4));
    assert_eq!(metadata["project_id"], serde_json::json!(project_id));
    assert_eq!(metadata["filename"], serde_json::json!("Contractor Plan.mpp"));
    assert!(metadata.get("bytes_base64").is_none());
}

#[test]
fn patched_candidate_preserves_original_bytes_and_verifies_candidate_integrity() {
    let project_id = Uuid::from_u128(11);
    let organization_id = Uuid::from_u128(22);
    let original = b"<Project><Tasks><Task><UID>7</UID><Name>Survey</Name></Task></Tasks></Project>"
        .to_vec();
    let source = RetainedProjectSource::from_input(
        project_id,
        organization_id,
        1,
        RetainedSourceInput {
            source_kind: "ms_project_xml".to_string(),
            filename: "plan.xml".to_string(),
            content_type: canonical_content_type("ms_project_xml").to_string(),
            bytes: original.clone(),
        },
    );
    let before = source
        .current_source_snapshot()
        .expect("original source snapshot");
    assert!(!before.edited);
    assert_eq!(before.revision, 1);
    assert_eq!(before.bytes, original);
    assert_eq!(source.candidate_bytes().expect("no candidate"), None);

    let patched = b"<Project><Tasks><Task><UID>7</UID><Name>Survey &amp; estimate</Name></Task></Tasks></Project>"
        .to_vec();
    let next = source.with_patched_candidate(patched.clone(), 2);
    assert_eq!(
        next.decode_bytes().expect("original stays exact"),
        original,
        "the original upload remains immutable for honest original download"
    );
    assert_eq!(
        next.candidate_bytes().expect("candidate verifies"),
        Some(patched.clone())
    );
    let current = next.current_source_snapshot().expect("current snapshot");
    assert!(current.edited);
    assert_eq!(current.revision, 2);
    assert_eq!(current.bytes, patched);

    let mut corrupt = next.clone();
    if let Some(candidate) = corrupt.candidate.as_mut() {
        candidate.bytes_base64 = encode_source_bytes(b"tampered candidate");
    }
    assert!(corrupt.candidate_bytes().is_err());
    assert!(corrupt.current_source_snapshot().is_err());
    assert_eq!(
        corrupt.decode_bytes().expect("original still verifies"),
        original
    );
    let metadata = next.metadata_json();
    assert_eq!(metadata["edited"], serde_json::json!(true));
    assert_eq!(metadata["candidate"]["available"], serde_json::json!(true));
    assert_eq!(metadata["candidate"]["revision"], serde_json::json!(2));
    assert!(metadata["candidate"].get("bytes_base64").is_none());
}

#[test]
fn canonical_types_and_extensions_follow_the_source_kind() {
    assert_eq!(canonical_content_type("ms_project_xml"), "application/xml");
    assert_eq!(
        canonical_content_type("ms_project_mpp"),
        "application/vnd.ms-project"
    );
    assert_eq!(canonical_content_type("csv"), "text/csv; charset=utf-8");
    assert_eq!(
        canonical_content_type("json"),
        "application/json; charset=utf-8"
    );
    assert_eq!(extension_for_source_kind("ms_project_xml"), "xml");
    assert_eq!(extension_for_source_kind("ms_project_mpp"), "mpp");
    assert_eq!(extension_for_source_kind("csv"), "csv");
    assert_eq!(extension_for_source_kind("json"), "json");
}
