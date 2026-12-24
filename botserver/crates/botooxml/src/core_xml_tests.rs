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

// ---------------------------------------------------------------- C05 XML map

#[test]
fn xml_namespaces_resolve_prefixes_locally_and_restore_scope() {
    let source = r#"<root xmlns:a="urn:x" xmlns:b="urn:x"><a:item a:attr="1"/><b:item/><wrap xmlns:a="urn:y"><a:item/></wrap><a:item/></root>"#;
    let map = parse_map(source);
    assert_eq!(map.elements.len(), 6);
    let first = map.element(1).unwrap();
    assert_eq!(first.local, "item");
    assert_eq!(first.namespace_uri.as_deref(), Some("urn:x"));
    let second = map.element(2).unwrap();
    assert_eq!(second.namespace_uri.as_deref(), Some("urn:x"));
    assert_eq!(first.attributes[0].local, "attr");
    assert_eq!(first.attributes[0].namespace_uri.as_deref(), Some("urn:x"));
    assert_eq!(first.attributes[0].value, "1");
    let wrap = map.element(3).unwrap();
    assert_eq!(wrap.local, "wrap");
    assert_eq!(wrap.namespace_uri, None);
    let shadowed = map.element(4).unwrap();
    assert_eq!(shadowed.namespace_uri.as_deref(), Some("urn:y"));
    let restored = map.element(5).unwrap();
    assert_eq!(restored.namespace_uri.as_deref(), Some("urn:x"));
}

#[test]
fn xml_text_span_after_emoji_and_entity_maps_to_exact_bytes() {
    let source = "<root>😀 &amp; x</root>";
    let map = parse_map(source);
    let node = map.text(0).unwrap();
    assert_eq!(node.value, "😀 & x");
    assert_eq!(&map.bytes()[node.start..node.end], "😀 &amp; x".as_bytes());
    let amp_offset = map.decoded_to_raw_offset(0, 5).unwrap();
    assert_eq!(map.bytes()[amp_offset], b'&');
    let after_entity = map.decoded_to_raw_offset(0, 6).unwrap();
    assert_eq!(map.bytes()[after_entity], b' ');
    assert!(map.decoded_to_raw_offset(0, 1).is_err());
    let end = map.decoded_to_raw_offset(0, node.value.len()).unwrap();
    assert_eq!(end, node.end);

    let numeric = parse_map("<r>&#x1F600;x</r>");
    let node = numeric.text(0).unwrap();
    assert_eq!(node.value, "😀x");
    assert_eq!(&numeric.bytes()[node.start..node.end], b"&#x1F600;x");
    let entity_start = numeric.decoded_to_raw_offset(0, 0).unwrap();
    assert_eq!(
        &numeric.bytes()[entity_start..entity_start + 9],
        b"&#x1F600;"
    );
    assert!(numeric.decoded_to_raw_offset(0, 1).is_err());
    let after_entity = numeric.decoded_to_raw_offset(0, 4).unwrap();
    assert_eq!(numeric.bytes()[after_entity], b'x');
}

#[test]
fn xml_self_closing_tag_and_processing_instruction_spans_are_exact() {
    let map = parse_map("<?pi data?><root> <br/> </root>");
    assert_eq!(map.elements.len(), 2);
    assert_eq!(map.misc.len(), 1);
    assert_eq!(
        map.misc[0].kind,
        crate::xml::MiscKind::ProcessingInstruction
    );
    assert_eq!(map.misc[0].value, "pi data");
    let empty = map.element(1).unwrap();
    assert!(empty.self_closing);
    assert_eq!(&map.bytes()[empty.start..empty.end], b"<br/>");
}

#[test]
fn xml_preserves_bom_and_keeps_comment_and_cdata_lossless() {
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(b"<!-- <fake>tag</fake> --><root><![CDATA[<fake>]]></root>");
    let map = XmlSourceMap::parse(&bytes, &Limits::default()).unwrap();
    assert!(map.has_bom);
    assert_eq!(map.elements.len(), 1);
    assert_eq!(map.element(map.root).unwrap().start, 3 + b"<!-- <fake>tag</fake> -->".len());
    assert_eq!(map.misc.len(), 1);
    assert_eq!(map.misc[0].value, " <fake>tag</fake> ");
    assert_eq!(map.text(0).unwrap().value, "<fake>");
    assert_eq!(map.bytes(), bytes.as_slice());
}

#[test]
fn xml_rejects_dtd_entities_bad_nesting_prefixes_and_encodings() {
    let limits = Limits::default();
    let cases: &[&[u8]] = &[
        blob(b"<!DOCTYPE root [<!ENTITY xxe SYSTEM \"file:///etc/passwd\">]><root>&xxe;</root>"),
        blob(b"<root>&custom;</root>"),
        blob(b"<a:root/>"),
        blob(b"<root><a></root>"),
        blob(b"<root attr=\"1\" attr=\"2\"/>"),
        blob(b"<root></root><root/>"),
        blob(b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><root/>"),
        blob(b"<?xml version=\"1.0\"?><root><![CDATA[unterminated</root>"),
        blob(b"<root>\x01</root>"),
    ];
    for case in cases {
        assert!(
            XmlSourceMap::parse(case, &limits).is_err(),
            "expected refusal for {:?}",
            String::from_utf8_lossy(case)
        );
    }
    assert!(matches!(
        XmlSourceMap::parse(&[0xFF, 0xFE, 0x00], &limits),
        Err(CoreError::UnsupportedEncoding(_))
    ));
    assert!(matches!(
        XmlSourceMap::parse(b"<root>\xFF</root>", &limits),
        Err(CoreError::UnsupportedEncoding(_))
    ));
}

#[test]
fn xml_limits_accept_n_and_refuse_n_plus_one() {
    let source = b"<a x=\"1\"><b/></a>";
    let map = XmlSourceMap::parse(source, &Limits::default()).unwrap();
    assert_eq!(map.elements.len(), 2);
    let node_count = 2u64;
    let exact_work = source.len() as u64 + node_count;

    let pass = Limits {
        max_input_bytes: source.len() as u64,
        max_xml_depth: 2,
        max_xml_attributes: 1,
        max_xml_nodes: 2,
        max_xml_work_units: exact_work,
        ..Limits::default()
    };
    assert!(XmlSourceMap::parse(source, &pass).is_ok());

    let too_small_input = Limits {
        max_input_bytes: source.len() as u64 - 1,
        ..Limits::default()
    };
    assert!(matches!(
        XmlSourceMap::parse(source, &too_small_input),
        Err(CoreError::Limit { counter: "input_bytes", .. })
    ));
    let too_deep = Limits {
        max_xml_depth: 1,
        ..Limits::default()
    };
    assert!(matches!(
        XmlSourceMap::parse(source, &too_deep),
        Err(CoreError::Limit { counter: "xml_depth", .. })
    ));
    let too_many_attrs = Limits {
        max_xml_attributes: 0,
        ..Limits::default()
    };
    assert!(matches!(
        XmlSourceMap::parse(source, &too_many_attrs),
        Err(CoreError::Limit { counter: "xml_attributes", .. })
    ));
    let too_many_nodes = Limits {
        max_xml_nodes: 1,
        ..Limits::default()
    };
    assert!(matches!(
        XmlSourceMap::parse(source, &too_many_nodes),
        Err(CoreError::Limit { counter: "xml_nodes", .. })
    ));
    let too_little_work = Limits {
        max_xml_work_units: exact_work - 1,
        ..Limits::default()
    };
    assert!(matches!(
        XmlSourceMap::parse(source, &too_little_work),
        Err(CoreError::Limit { counter: "xml_work_units", .. })
    ));
}

// ----------------------------------------------------- C01/C02 envelopes/ZIP

#[test]
fn envelope_detection_routes_zip_xml_and_refuses_cfb_and_mismatches() {
    let xml = b"<root><p>hello</p></root>";
    assert_eq!(detect_envelope(xml), EnvelopeKind::Xml);
    assert_eq!(detect_envelope(b"\xEF\xBB\xBF  <?xml version=\"1.0\"?><root/>"), EnvelopeKind::Xml);
    assert_eq!(detect_envelope(b"PK\x03\x04rest"), EnvelopeKind::OpcZip);
    assert_eq!(
        detect_envelope(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]),
        EnvelopeKind::Cfb
    );
    assert_eq!(detect_envelope(b"plain bytes"), EnvelopeKind::Unknown);

    let limits = Limits::default();
    let xml_route = validate_envelope(xml, DeclaredFormat::Auto, &limits).unwrap();
    assert_eq!(xml_route.envelope(), EnvelopeKind::Xml);
    assert_eq!(xml_route.document_format(), DocumentFormat::Xml);
    assert!(matches!(
        validate_envelope(xml, DeclaredFormat::Docx, &limits),
        Err(CoreError::TypeMismatch { declared: "docx", detected: "xml" })
    ));

    let docx = make_docx(&docx_document("<w:p><w:r><w:t>Hi</w:t></w:r></w:p>"));
    let opc_route = validate_envelope(&docx, DeclaredFormat::Docx, &limits).unwrap();
    assert_eq!(opc_route.envelope(), EnvelopeKind::OpcZip);
    assert_eq!(opc_route.document_format(), DocumentFormat::Docx);
    assert!(matches!(
        validate_envelope(&docx, DeclaredFormat::Xlsx, &limits),
        Err(CoreError::TypeMismatch { declared: "xlsx", detected: "docx" })
    ));
    assert!(matches!(
        validate_envelope(
            &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0, 0],
            DeclaredFormat::Auto,
            &limits
        ),
        Err(CoreError::UnsupportedFormat(_))
    ));

    let tight = Limits {
        max_input_bytes: xml.len() as u64,
        ..Limits::default()
    };
    assert!(validate_envelope(xml, DeclaredFormat::Xml, &tight).is_ok());
    let too_tight = Limits {
        max_input_bytes: xml.len() as u64 - 1,
        ..Limits::default()
    };
    assert!(matches!(
        validate_envelope(xml, DeclaredFormat::Xml, &too_tight),
        Err(CoreError::Limit { counter: "input_bytes", .. })
    ));
}

#[test]
fn zip_reader_handles_stored_and_deflate_with_crc_and_limits() {
    let stored_bytes: &[u8] = b"hello stored";
    let zip = stored_zip(&[("a.txt", stored_bytes)]);
    let archive = ZipArchive::parse(zip.clone(), &Limits::default()).unwrap();
    assert_eq!(archive.read_member(0, &Limits::default()).unwrap().as_slice(), &stored_bytes[..]);
    assert_eq!(archive.members()[0].raw_sha256, sha256(stored_bytes));

    let deflated_plain: &[u8] = b"<root>hello</root>";
    let compressed_plain = raw_deflate(deflated_plain);
    let deflated = build_zip(&[(
        "a.xml",
        8,
        compressed_plain.as_slice(),
        &deflated_plain[..],
    )]);
    let archive = ZipArchive::parse(deflated, &Limits::default()).unwrap();
    assert_eq!(
        archive.read_member(0, &Limits::default()).unwrap().as_slice(),
        &deflated_plain[..]
    );

    let bomb_plain = vec![b'A'; 100_000];
    let bomb_compressed = raw_deflate(&bomb_plain);
    let bomb = build_zip(&[(
        "bomb.bin",
        8,
        bomb_compressed.as_slice(),
        bomb_plain.as_slice(),
    )]);
    assert!(matches!(
        ZipArchive::parse(bomb.clone(), &Limits::default()),
        Err(CoreError::UnsafeSize(_))
    ));
    let compressed_len = bomb_compressed.len() as u64;
    let ratio_needed = (100_000u64 + compressed_len - 1) / compressed_len;
    assert!(ratio_needed > Limits::default().max_compression_ratio);
    let ratio_ok = Limits {
        max_compression_ratio: ratio_needed,
        ..Limits::default()
    };
    let archive = ZipArchive::parse(bomb.clone(), &ratio_ok).unwrap();
    assert_eq!(archive.read_member(0, &ratio_ok).unwrap().len(), 100_000);
    let ratio_too_low = Limits {
        max_compression_ratio: ratio_needed - 1,
        ..Limits::default()
    };
    assert!(matches!(
        ZipArchive::parse(bomb, &ratio_too_low),
        Err(CoreError::UnsafeSize(_))
    ));

    let bad_crc = build_zip(&[("bad.txt", 0, blob(b"AAAA"), blob(b"BBBB"))]);
    let archive = ZipArchive::parse(bad_crc, &Limits::default()).unwrap();
    assert!(matches!(
        archive.read_member(0, &Limits::default()),
        Err(CoreError::InvalidZip(_))
    ));

    let two = stored_zip(&[("a", blob(b"1")), ("b", blob(b"2"))]);
    let entries_ok = Limits {
        max_entries: 2,
        ..Limits::default()
    };
    assert!(ZipArchive::parse(two.clone(), &entries_ok).is_ok());
    let entries_low = Limits {
        max_entries: 1,
        ..Limits::default()
    };
    assert!(matches!(
        ZipArchive::parse(two.clone(), &entries_low),
        Err(CoreError::Limit { counter: "entries", .. })
    ));
    let name_ok = Limits {
        max_name_bytes: 1,
        ..Limits::default()
    };
    assert!(ZipArchive::parse(stored_zip(&[("a", blob(b"1"))]), &name_ok).is_ok());
    assert!(matches!(
        ZipArchive::parse(stored_zip(&[("long", blob(b"1"))]), &name_ok),
        Err(CoreError::Limit { counter: "name_bytes", .. })
    ));
    let part_ok = Limits {
        max_part_uncompressed_bytes: 4,
        ..Limits::default()
    };
    assert!(ZipArchive::parse(stored_zip(&[("a", blob(b"1234"))]), &part_ok).is_ok());
    assert!(matches!(
        ZipArchive::parse(stored_zip(&[("a", blob(b"12345"))]), &part_ok),
        Err(CoreError::Limit { counter: "part_uncompressed_bytes", .. })
    ));
    let total_ok = Limits {
        max_total_uncompressed_bytes: 2,
        ..Limits::default()
    };
    assert!(ZipArchive::parse(two.clone(), &total_ok).is_ok());
    let total_low = Limits {
        max_total_uncompressed_bytes: 1,
        ..Limits::default()
    };
    assert!(matches!(
        ZipArchive::parse(two, &total_low),
        Err(CoreError::Limit { counter: "total_uncompressed_bytes", .. })
    ));
}

#[test]
fn zip_reader_rejects_traversal_duplicates_and_encrypted_or_unsupported() {
    let limits = Limits::default();
    for bad_name in [
        "../evil.xml",
        "/absolute.xml",
        "a\\b.xml",
        "a//b.xml",
        "a/./b.xml",
        "a/%2e%2e/b.xml",
    ] {
        let zip = stored_zip(&[(bad_name, blob(b"x"))]);
        assert!(
            matches!(
                ZipArchive::parse(zip, &limits),
                Err(CoreError::UnsafeEntryName(_))
            ),
            "expected unsafe name for {bad_name}"
        );
    }
    let duplicate = stored_zip(&[("word/document.xml", blob(b"a")), ("WORD/document.xml", blob(b"b"))]);
    assert!(matches!(
        ZipArchive::parse(duplicate, &limits),
        Err(CoreError::DuplicateEntry(_))
    ));

    let mut encrypted = stored_zip(&[("a.txt", blob(b"x"))]);
    if let Some(position) = encrypted
        .windows(4)
        .position(|window| window == &[0x50, 0x4b, 0x01, 0x02][..])
    {
        encrypted[position + 8] |= 0x01;
    }
    assert!(matches!(
        ZipArchive::parse(encrypted, &limits),
        Err(CoreError::UnsupportedFormat(_))
    ));

    let unsupported_method = build_zip(&[("a.txt", 99, blob(b"x"), blob(b"x"))]);
    assert!(matches!(
        ZipArchive::parse(unsupported_method, &limits),
        Err(CoreError::UnsupportedEncoding(_))
    ));
}

#[test]
fn zip_reader_rejects_inflated_overflow_bad_encoding_and_input_limit() {
    let limits = Limits::default();
    let plain = vec![b'A'; 10];
    let compressed = raw_deflate(&plain);
    let declared_too_small = build_zip(&[("a.txt", 8, compressed.as_slice(), &plain[..6])]);
    let archive = ZipArchive::parse(declared_too_small, &limits).unwrap();
    assert!(matches!(archive.read_member(0, &limits), Err(CoreError::InvalidZip(_))));

    let stored_mismatch = build_zip(&[("a.txt", 0, blob(b"AA"), blob(b"BBB"))]);
    assert!(matches!(ZipArchive::parse(stored_mismatch, &limits), Err(CoreError::InvalidZip(_))));

    let mut bad_name = stored_zip(&[("x", blob(b"1"))]);
    let central = bad_name
        .windows(4)
        .position(|window| window == &[0x50, 0x4b, 0x01, 0x02][..])
        .expect("central directory entry");
    bad_name[30] = 0xFF;
    bad_name[central + 46] = 0xFF;
    assert!(matches!(ZipArchive::parse(bad_name, &limits), Err(CoreError::UnsupportedEncoding(_))));

    let zip = stored_zip(&[("a", blob(b"1"))]);
    let exact = Limits { max_input_bytes: zip.len() as u64, ..Limits::default() };
    assert!(ZipArchive::parse(zip.clone(), &exact).is_ok());
    let tight = Limits { max_input_bytes: zip.len() as u64 - 1, ..Limits::default() };
    assert!(matches!(
        ZipArchive::parse(zip, &tight),
        Err(CoreError::Limit { counter: "input_bytes", .. })
    ));
}

// --------------------------------------------------------------- C03/C04 OPC
