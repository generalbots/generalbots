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
use crate::opc::inventory::MemberRole;
use crate::opc::OpcPackage;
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

const NS_W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn build_zip(entries: &[(&str, u16, &[u8], &[u8])]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    for &(name, method, compressed, uncompressed) in entries {
        let name_bytes = name.as_bytes();
        let local_offset = out.len() as u32;
        let crc = crc32(uncompressed);
        push_u32(&mut out, 0x0403_4b50);
        push_u16(&mut out, 20);
        push_u16(&mut out, 0x0800);
        push_u16(&mut out, method);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u32(&mut out, crc);
        push_u32(&mut out, compressed.len() as u32);
        push_u32(&mut out, uncompressed.len() as u32);
        push_u16(&mut out, name_bytes.len() as u16);
        push_u16(&mut out, 0);
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(compressed);

        push_u32(&mut central, 0x0201_4b50);
        push_u16(&mut central, 0x0314);
        push_u16(&mut central, 20);
        push_u16(&mut central, 0x0800);
        push_u16(&mut central, method);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u32(&mut central, crc);
        push_u32(&mut central, compressed.len() as u32);
        push_u32(&mut central, uncompressed.len() as u32);
        push_u16(&mut central, name_bytes.len() as u16);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u32(&mut central, 0);
        push_u32(&mut central, local_offset);
        central.extend_from_slice(name_bytes);
    }
    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);
    push_u32(&mut out, 0x0605_4b50);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, entries.len() as u16);
    push_u16(&mut out, entries.len() as u16);
    push_u32(&mut out, cd_size);
    push_u32(&mut out, cd_offset);
    push_u16(&mut out, 0);
    out
}

fn stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let converted: Vec<(&str, u16, &[u8], &[u8])> = entries
        .iter()
        .map(|&(name, bytes)| (name, 0u16, bytes, bytes))
        .collect();
    build_zip(&converted)
}

const CONTENT_TYPES_DOCX: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
const ROOT_RELS_DOCX: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;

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

fn docx_document(body: &str) -> Vec<u8> {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="{NS_W}"><w:body>{body}</w:body></w:document>"#
    )
    .into_bytes()
}

fn make_docx(document_xml: &[u8]) -> Vec<u8> {
    stored_zip(&[
        ("[Content_Types].xml", CONTENT_TYPES_DOCX),
        ("_rels/.rels", ROOT_RELS_DOCX),
        ("word/document.xml", document_xml),
    ])
}

fn make_docx_with_media(document_xml: &[u8], media: &[u8]) -> Vec<u8> {
    stored_zip(&[
        ("[Content_Types].xml", CONTENT_TYPES_DOCX),
        ("_rels/.rels", ROOT_RELS_DOCX),
        ("word/document.xml", document_xml),
        ("word/media/image1.png", media),
        ("custom/unknown.bin", b"opaque"),
    ])
}

fn parse_map(source: &str) -> XmlSourceMap {
    XmlSourceMap::parse(source.as_bytes(), &Limits::default()).unwrap()
}

fn raw_deflate(data: &[u8]) -> Vec<u8> {
    let mut encoder = DeflateEncoder::new(Vec::new(), FlateCompression::best());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

fn step(namespace: Option<&str>, local: &str, occurrence: Option<usize>) -> ElementStep {
    ElementStep {
        namespace: namespace.map(str::to_string),
        local: local.to_string(),
        occurrence,
    }
}

fn root_step(local: &str) -> ElementStep {
    step(None, local, None)
}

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
        b"<!DOCTYPE root [<!ENTITY xxe SYSTEM \"file:///etc/passwd\">]><root>&xxe;</root>",
        b"<root>&custom;</root>",
        b"<a:root/>",
        b"<root><a></root>",
        b"<root attr=\"1\" attr=\"2\"/>",
        b"<root></root><root/>",
        b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><root/>",
        b"<?xml version=\"1.0\"?><root><![CDATA[unterminated</root>",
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
    let stored_bytes = b"hello stored";
    let zip = stored_zip(&[("a.txt", stored_bytes)]);
    let archive = ZipArchive::parse(zip.clone(), &Limits::default()).unwrap();
    assert_eq!(archive.read_member(0, &Limits::default()).unwrap().as_slice(), stored_bytes.as_slice());
    assert_eq!(archive.members()[0].raw_sha256, sha256(stored_bytes));

    let deflated_plain = b"<root>hello</root>";
    let compressed_plain = raw_deflate(deflated_plain);
    let deflated = build_zip(&[(
        "a.xml",
        8,
        compressed_plain.as_slice(),
        deflated_plain.as_slice(),
    )]);
    let archive = ZipArchive::parse(deflated, &Limits::default()).unwrap();
    assert_eq!(
        archive.read_member(0, &Limits::default()).unwrap().as_slice(),
        deflated_plain.as_slice()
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
    let ratio_ok = Limits {
        max_compression_ratio: 870,
        ..Limits::default()
    };
    let archive = ZipArchive::parse(bomb.clone(), &ratio_ok).unwrap();
    assert_eq!(archive.read_member(0, &ratio_ok).unwrap().len(), 100_000);
    let ratio_too_low = Limits {
        max_compression_ratio: 869,
        ..Limits::default()
    };
    assert!(matches!(
        ZipArchive::parse(bomb, &ratio_too_low),
        Err(CoreError::UnsafeSize(_))
    ));

    let bad_crc = build_zip(&[("bad.txt", 0, b"AAAA", b"BBBB")]);
    let archive = ZipArchive::parse(bad_crc, &Limits::default()).unwrap();
    assert!(matches!(
        archive.read_member(0, &Limits::default()),
        Err(CoreError::InvalidZip(_))
    ));

    let two = stored_zip(&[("a", b"1"), ("b", b"2")]);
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
    assert!(ZipArchive::parse(stored_zip(&[("a", b"1")]), &name_ok).is_ok());
    assert!(matches!(
        ZipArchive::parse(stored_zip(&[("long", b"1")]), &name_ok),
        Err(CoreError::Limit { counter: "name_bytes", .. })
    ));
    let part_ok = Limits {
        max_part_uncompressed_bytes: 4,
        ..Limits::default()
    };
    assert!(ZipArchive::parse(stored_zip(&[("a", b"1234")]), &part_ok).is_ok());
    assert!(matches!(
        ZipArchive::parse(stored_zip(&[("a", b"12345")]), &part_ok),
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
        let zip = stored_zip(&[(bad_name, b"x")]);
        assert!(
            matches!(
                ZipArchive::parse(zip, &limits),
                Err(CoreError::UnsafeEntryName(_))
            ),
            "expected unsafe name for {bad_name}"
        );
    }
    let duplicate = stored_zip(&[("word/document.xml", b"a"), ("WORD/document.xml", b"b")]);
    assert!(matches!(
        ZipArchive::parse(duplicate, &limits),
        Err(CoreError::DuplicateEntry(_))
    ));

    let mut encrypted = stored_zip(&[("a.txt", b"x")]);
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

    let unsupported_method = build_zip(&[("a.txt", 99, b"x", b"x")]);
    assert!(matches!(
        ZipArchive::parse(unsupported_method, &limits),
        Err(CoreError::UnsupportedEncoding(_))
    ));
}

// --------------------------------------------------------------- C03/C04 OPC

#[test]
fn opc_inventory_records_members_profile_and_content_types() {
    let document_xml = docx_document("<w:p><w:r><w:t>Hello</w:t></w:r></w:p>");
    let package_bytes = make_docx_with_media(&document_xml, b"PNGDATA");
    let package = OpcPackage::parse(package_bytes.clone(), &Limits::default()).unwrap();
    assert_eq!(package.document_format, DocumentFormat::Docx);
    assert_eq!(package.main_part, "word/document.xml");
    assert_eq!(package.main_part_name, "word/document.xml");
    assert!(package.preservation_allowed());
    assert_eq!(package.profile.label(), "standard");
    assert_eq!(package.package_sha256, sha256(&package_bytes));
    assert_eq!(package.members.len(), 5);
    assert_eq!(package.members[0].name, "[Content_Types].xml");
    assert_eq!(package.members[0].role, MemberRole::ContentTypes);
    assert_eq!(package.members[1].role, MemberRole::Relationships);
    assert_eq!(package.members[2].role, MemberRole::MainPart);
    assert_eq!(package.members[2].content_type.as_deref(), Some("application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"));
    assert_eq!(package.members[3].role, MemberRole::Media);
    assert_eq!(package.members[3].content_type.as_deref(), Some("image/png"));
    assert_eq!(package.members[4].role, MemberRole::Other);
    assert!(package.members.iter().all(|member| member.raw_copy_capable));
    let media = package.member("word/media/image1.png").unwrap();
    assert_eq!(media.compression.as_str(), "stored");
    assert_eq!(media.uncompressed_size, 7);
    assert_eq!(media.crc32, crc32(b"PNGDATA"));
    assert_eq!(media.raw_sha256, sha256(b"PNGDATA"));
    assert_eq!(
        package
            .read_part("word/media/image1.png", &Limits::default())
            .unwrap()
            .unwrap(),
        b"PNGDATA"
    );
    assert_eq!(package.content_types.defaults().len(), 3);
    assert_eq!(package.content_types.overrides().len(), 1);
    let main_edge = package.root_relationships.main_document().unwrap();
    assert_eq!(main_edge.resolved_part.as_deref(), Some("word/document.xml"));
    assert_eq!(main_edge.raw_target, "word/document.xml");
}

#[test]
fn opc_resolves_nonstandard_main_part_and_rejects_bad_packages() {
    let limits = Limits::default();
    let content_types = br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/custom/main.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    let rels = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="main" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="custom/main.xml"/></Relationships>"#;
    let main = br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#;
    let package_bytes = stored_zip(&[
        ("[Content_Types].xml", content_types),
        ("_rels/.rels", rels),
        ("custom/main.xml", main),
    ]);
    let package = OpcPackage::parse(package_bytes, &limits).unwrap();
    assert_eq!(package.main_part, "custom/main.xml");
    assert_eq!(package.document_format, DocumentFormat::Docx);

    let missing_main = stored_zip(&[
        ("[Content_Types].xml", cont_types_placeholder()),
        (
            "_rels/.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
        ),
    ]);
    assert!(matches!(
        OpcPackage::parse(missing_main, &limits),
        Err(CoreError::InvalidRelationship(_))
    ));

    let duplicate_id = stored_zip(&[
        ("[Content_Types].xml", cont_types_placeholder()),
        (
            "_rels/.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
        ),
        ("word/document.xml", br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#),
    ]);
    assert!(matches!(
        OpcPackage::parse(duplicate_id, &limits),
        Err(CoreError::InvalidRelationship(_))
    ));

    let escaping = stored_zip(&[
        ("[Content_Types].xml", cont_types_placeholder()),
        (
            "_rels/.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="../../evil.xml"/></Relationships>"#,
        ),
        ("word/document.xml", br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#),
    ]);
    assert!(matches!(
        OpcPackage::parse(escaping, &limits),
        Err(CoreError::InvalidRelationship(_))
    ));

    let dangling = stored_zip(&[
        ("[Content_Types].xml", cont_types_placeholder()),
        ("_rels/.rels", ROOT_RELS_DOCX),
        ("word/document.xml", br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#),
        (
            "word/_rels/document.xml.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/missing.png"/></Relationships>"#,
        ),
    ]);
    assert!(matches!(
        OpcPackage::parse(dangling, &limits),
        Err(CoreError::InvalidRelationship(_))
    ));

    let mismatched = stored_zip(&[
        (
            "[Content_Types].xml",
            br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/></Types>"#,
        ),
        ("_rels/.rels", ROOT_RELS_DOCX),
        ("word/document.xml", br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#),
    ]);
    assert!(matches!(
        validate_envelope(&mismatched, DeclaredFormat::Docx, &limits),
        Err(CoreError::TypeMismatch { declared: "docx", detected: "xlsx" })
    ));
}

fn cont_types_placeholder() -> &'static [u8] {
    CONTENT_TYPES_DOCX
}

#[test]
fn opc_relationships_resolve_per_owner_preserve_externals_and_cycle() {
    let limits = Limits::default();
    let ppt_content_types = br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/></Types>"#;
    let root_rels = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/></Relationships>"#;
    let presentation_rels = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide2.xml"/></Relationships>"#;
    let slide1_rels = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image1.png"/><Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.invalid/x" TargetMode="External"/></Relationships>"#;
    let slide2_rels = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image2.png"/></Relationships>"#;
    let pres = br#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"/>"#;
    let slide = br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"/>"#;
    let bytes = stored_zip(&[
        ("[Content_Types].xml", ppt_content_types),
        ("_rels/.rels", root_rels),
        ("ppt/presentation.xml", pres),
        ("ppt/slides/slide1.xml", slide),
        ("ppt/slides/slide2.xml", slide),
        ("ppt/media/image1.png", b"I1"),
        ("ppt/media/image2.png", b"I2"),
        ("ppt/_rels/presentation.xml.rels", presentation_rels),
        ("ppt/slides/_rels/slide1.xml.rels", slide1_rels),
        ("ppt/slides/_rels/slide2.xml.rels", slide2_rels),
    ]);
    let package = OpcPackage::parse(bytes, &limits).unwrap();
    assert_eq!(package.document_format, DocumentFormat::Pptx);
    let slide1 = package
        .relationships
        .iter()
        .find(|rels| rels.owner == "ppt/slides/slide1.xml")
        .unwrap();
    assert_eq!(
        slide1.by_id("rId1").unwrap().resolved_part.as_deref(),
        Some("ppt/media/image1.png")
    );
    assert_eq!(slide1.by_id("rId9").unwrap().raw_target, "https://example.invalid/x");
    assert_eq!(
        slide1.by_id("rId9").unwrap().target_mode,
        crate::opc::relationships::TargetMode::External
    );
    let slide2 = package
        .relationships
        .iter()
        .find(|rels| rels.owner == "ppt/slides/slide2.xml")
        .unwrap();
    assert_eq!(
        slide2.by_id("rId1").unwrap().resolved_part.as_deref(),
        Some("ppt/media/image2.png")
    );
    assert!(verify_external_targets(&package.relationships, &package.relationships).is_ok());
    let mut changed = package.relationships.clone();
    for rels in &mut changed {
        if rels.owner == "ppt/slides/slide1.xml" {
            let map = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image1.png"/><Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://evil.invalid/y" TargetMode="External"/></Relationships>"#;
            *rels = Relationships::parse_for_owner(
                "ppt/slides/slide1.xml",
                &XmlSourceMap::parse(map, &limits).unwrap(),
            )
            .unwrap();
        }
    }
    assert!(verify_external_targets(&package.relationships, &changed).is_err());

    let rels_a = format!(
        r#"<Relationships xmlns="{RELATIONSHIPS_NAMESPACE}"><Relationship Id="1" Type="t" Target="b.xml"/></Relationships>"#
    );
    let rels_b = format!(
        r#"<Relationships xmlns="{RELATIONSHIPS_NAMESPACE}"><Relationship Id="1" Type="t" Target="a.xml"/></Relationships>"#
    );
    let parsed_a =
        Relationships::parse_for_owner("a.xml", &parse_map(&rels_a)).unwrap();
    let parsed_b =
        Relationships::parse_for_owner("b.xml", &parse_map(&rels_b)).unwrap();
    let order = traverse_parts("a.xml", &[parsed_a, parsed_b]);
    assert_eq!(order.len(), 2);
    assert!(order.contains(&"a.xml".to_string()));
    assert!(order.contains(&"b.xml".to_string()));

    let escaping_rels = format!(
        r#"<Relationships xmlns="{RELATIONSHIPS_NAMESPACE}"><Relationship Id="1" Type="t" Target="../../../evil"/></Relationships>"#
    );
    assert!(Relationships::parse_for_owner("a/b.xml", &parse_map(&escaping_rels)).is_err());
}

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
    assert_eq!(candidate.as_slice(), b"<root><p>same</p><p>changed</p></root>");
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
        b"<root><p id=\"b&amp;c&quot;d&lt;e\"/></root>"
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
    assert_eq!(out.as_slice(), b"<r>&lt;a&amp;b&gt;</r>");
    assert_eq!(reparsed.text(0).unwrap().value, "<a&b>");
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
    assert_eq!(final_bytes.as_slice(), b"<root><p>ONE</p><p>TWO</p></root>");
    assert_eq!(final_map.elements.len(), 3);
}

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

// ---------------------------------------------------------- C10/C11 transaction

fn identity_for(
    file: &str,
    request_id: &str,
    operation_id: &str,
    revision: &str,
) -> CommitIdentity {
    CommitIdentity {
        actor: "alice".to_string(),
        tenant: "tenant-1".to_string(),
        file: file.to_string(),
        revision: revision.to_string(),
        request_id: request_id.to_string(),
        operation_id: operation_id.to_string(),
    }
}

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

#[test]
fn sha256_hex_is_stable() {
    assert_eq!(
        crate::sha256::hex(&sha256(b"abc")),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}
