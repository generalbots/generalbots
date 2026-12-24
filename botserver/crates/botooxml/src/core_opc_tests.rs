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
    traverse_parts, verify_external_targets, Relationships, TargetMode, RELATIONSHIPS_NAMESPACE,
};
use crate::opc::inventory::{MemberRole, OpcPackage, PackageProfile};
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
    assert!(package.members.iter().all(|member| member.order == member.index));
    let media = package.member("word/media/image1.png").unwrap();
    assert_eq!(media.compression.as_str(), "stored");
    assert_eq!(media.uncompressed_size, 7);
    assert_eq!(media.crc32, crc32(b"PNGDATA"));
    assert_eq!(media.raw_sha256, sha256(b"PNGDATA"));
    assert_eq!(
        package
            .read_part("word/media/image1.png", &Limits::default())
            .unwrap()
            .unwrap()
            .as_slice(),
        &b"PNGDATA"[..]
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
    let content_types: &[u8] = br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/custom/main.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    let rels: &[u8] = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="main" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="custom/main.xml"/></Relationships>"#;
    let main: &[u8] = br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#;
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
            blob(br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#),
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
            blob(br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#),
        ),
        ("word/document.xml", blob(br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#)),
    ]);
    assert!(matches!(
        OpcPackage::parse(duplicate_id, &limits),
        Err(CoreError::InvalidRelationship(_))
    ));

    let escaping = stored_zip(&[
        ("[Content_Types].xml", cont_types_placeholder()),
        (
            "_rels/.rels",
            blob(br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="../../evil.xml"/></Relationships>"#),
        ),
        ("word/document.xml", blob(br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#)),
    ]);
    assert!(matches!(
        OpcPackage::parse(escaping, &limits),
        Err(CoreError::InvalidRelationship(_))
    ));

    let dangling = stored_zip(&[
        ("[Content_Types].xml", cont_types_placeholder()),
        ("_rels/.rels", ROOT_RELS_DOCX),
        ("word/document.xml", blob(br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#)),
        (
            "word/_rels/document.xml.rels",
            blob(br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/missing.png"/></Relationships>"#),
        ),
    ]);
    assert!(matches!(
        OpcPackage::parse(dangling, &limits),
        Err(CoreError::InvalidRelationship(_))
    ));

    let mismatched = stored_zip(&[
        (
            "[Content_Types].xml",
            blob(br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/></Types>"#),
        ),
        ("_rels/.rels", ROOT_RELS_DOCX),
        ("word/document.xml", blob(br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#)),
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
    let ppt_content_types: &[u8] = br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/></Types>"#;
    let root_rels: &[u8] = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/></Relationships>"#;
    let presentation_rels: &[u8] = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide2.xml"/></Relationships>"#;
    let slide1_rels: &[u8] = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image1.png"/><Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.invalid/x" TargetMode="External"/></Relationships>"#;
    let slide2_rels: &[u8] = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image2.png"/></Relationships>"#;
    let pres: &[u8] = br#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"/>"#;
    let slide: &[u8] = br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"/>"#;
    let bytes = stored_zip(&[
        ("[Content_Types].xml", ppt_content_types),
        ("_rels/.rels", root_rels),
        ("ppt/presentation.xml", pres),
        ("ppt/slides/slide1.xml", slide),
        ("ppt/slides/slide2.xml", slide),
        ("ppt/media/image1.png", blob(b"I1")),
        ("ppt/media/image2.png", blob(b"I2")),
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
    assert_eq!(slide1.by_id("rId1").unwrap().raw_target, "../media/image1.png");
    assert_eq!(slide1.by_id("rId1").unwrap().target_mode, TargetMode::Internal);
    assert_eq!(slide1.by_id("rId9").unwrap().raw_target, "https://example.invalid/x");
    assert_eq!(
        slide1.by_id("rId9").unwrap().target_mode,
        TargetMode::External
    );
    assert_eq!(
        slide1.by_id("rId9").unwrap().external_target.as_deref(),
        Some("https://example.invalid/x")
    );
    assert!(slide1.external_targets().contains(&(
        "ppt/slides/slide1.xml".to_string(),
        "rId9".to_string(),
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink".to_string(),
        "https://example.invalid/x".to_string(),
    )));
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
            let map = blob(br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image1.png"/><Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://evil.invalid/y" TargetMode="External"/></Relationships>"#);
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

#[test]
fn opc_profile_flags_prohibit_preservation_writes() {
    let limits = Limits::default();
    let document = docx_document("<w:p><w:r><w:t>Hello</w:t></w:r></w:p>");

    let macro_content_types: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.ms-word.document.macroEnabled.main+xml"/></Types>"#;
    let macro_package = stored_zip(&[
        ("[Content_Types].xml", macro_content_types),
        ("_rels/.rels", ROOT_RELS_DOCX),
        ("word/document.xml", document.as_slice()),
        ("word/vbaProject.bin", blob(b"opaque macros")),
    ]);
    let parsed = OpcPackage::parse(macro_package, &limits).unwrap();
    assert!(parsed.profile.macro_enabled);
    assert!(parsed.profile.active_content);
    assert_eq!(parsed.profile.label(), "macro_enabled");
    assert!(!parsed.preservation_allowed());
    assert!(matches!(
        parsed.require_preservation_allowed(),
        Err(CoreError::UnsupportedFormat(_))
    ));

    let signed_package = stored_zip(&[
        ("[Content_Types].xml", CONTENT_TYPES_DOCX),
        ("_rels/.rels", ROOT_RELS_DOCX),
        ("word/document.xml", document.as_slice()),
        ("_xmlsignatures/origin.sigs", blob(b"opaque signature")),
    ]);
    let parsed = OpcPackage::parse(signed_package, &limits).unwrap();
    assert!(parsed.profile.signed);
    assert_eq!(parsed.profile.label(), "signed");
    assert!(!parsed.preservation_allowed());
    assert!(matches!(
        parsed.require_preservation_allowed(),
        Err(CoreError::UnsupportedFormat(_))
    ));

    let active_package = stored_zip(&[
        ("[Content_Types].xml", CONTENT_TYPES_DOCX),
        ("_rels/.rels", ROOT_RELS_DOCX),
        ("word/document.xml", document.as_slice()),
        ("word/embeddings/oleObject1.bin", blob(b"opaque embedded object")),
    ]);
    let parsed = OpcPackage::parse(active_package, &limits).unwrap();
    assert!(parsed.profile.active_content);
    assert_eq!(parsed.profile.label(), "active_content");
    assert!(!parsed.preservation_allowed());
    let embedded = parsed.member("word/embeddings/oleobject1.bin").unwrap();
    assert_eq!(embedded.name, "word/embeddings/oleObject1.bin");
    assert_eq!(embedded.role, MemberRole::EmbeddedObject);
    assert_eq!(embedded.content_type, None);
    assert!(matches!(
        parsed.require_preservation_allowed(),
        Err(CoreError::UnsupportedFormat(_))
    ));

    let mut encrypted_package = make_docx(&document);
    let central = encrypted_package
        .windows(4)
        .position(|window| window == &[0x50, 0x4b, 0x01, 0x02][..])
        .expect("central directory entry");
    encrypted_package[central + 8] |= 0x01;
    assert!(matches!(
        OpcPackage::parse(encrypted_package, &limits),
        Err(CoreError::UnsupportedFormat(_))
    ));

    let encrypted_profile = PackageProfile {
        encrypted: true,
        ..PackageProfile::default()
    };
    assert_eq!(encrypted_profile.label(), "encrypted");
    assert!(!encrypted_profile.preservation_allowed());
    let unsupported_profile = PackageProfile {
        unsupported: Some("legacy container".to_string()),
        ..PackageProfile::default()
    };
    assert_eq!(unsupported_profile.label(), "unsupported");
    assert!(!unsupported_profile.preservation_allowed());
}

#[test]
fn opc_rejects_duplicate_content_types_and_ambiguous_main_relationship() {
    let limits = Limits::default();
    let document = docx_document("<w:p><w:r><w:t>Hello</w:t></w:r></w:p>");

    let duplicate_member = stored_zip(&[
        ("[Content_Types].xml", CONTENT_TYPES_DOCX),
        ("_rels/.rels", ROOT_RELS_DOCX),
        ("word/document.xml", document.as_slice()),
        ("WORD/document.xml", document.as_slice()),
    ]);
    assert!(matches!(
        OpcPackage::parse(duplicate_member, &limits),
        Err(CoreError::DuplicateEntry(_))
    ));

    let duplicate_override: &[u8] = br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="word/DOCUMENT.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    let duplicate_override_pkg = stored_zip(&[
        ("[Content_Types].xml", duplicate_override),
        ("_rels/.rels", ROOT_RELS_DOCX),
        ("word/document.xml", document.as_slice()),
    ]);
    assert!(matches!(
        OpcPackage::parse(duplicate_override_pkg, &limits),
        Err(CoreError::InvalidXml(_))
    ));

    let duplicate_default: &[u8] = br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension=".XML" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    let duplicate_default_pkg = stored_zip(&[
        ("[Content_Types].xml", duplicate_default),
        ("_rels/.rels", ROOT_RELS_DOCX),
        ("word/document.xml", document.as_slice()),
    ]);
    assert!(matches!(
        OpcPackage::parse(duplicate_default_pkg, &limits),
        Err(CoreError::InvalidXml(_))
    ));

    let missing_main_type: &[u8] = br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/></Types>"#;
    let missing_type_pkg = stored_zip(&[
        ("[Content_Types].xml", missing_main_type),
        ("_rels/.rels", ROOT_RELS_DOCX),
        ("word/document.xml", document.as_slice()),
    ]);
    assert!(matches!(
        OpcPackage::parse(missing_type_pkg, &limits),
        Err(CoreError::InvalidRelationship(_))
    ));

    let ambiguous_rels: &[u8] = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/copy.xml"/></Relationships>"#;
    let ambiguous_main_pkg = stored_zip(&[
        ("[Content_Types].xml", CONTENT_TYPES_DOCX),
        ("_rels/.rels", ambiguous_rels),
        ("word/document.xml", document.as_slice()),
        ("word/copy.xml", document.as_slice()),
    ]);
    assert!(matches!(
        OpcPackage::parse(ambiguous_main_pkg, &limits),
        Err(CoreError::InvalidRelationship(_))
    ));
}
