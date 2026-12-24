//! Core OOXML boundary tests, split by domain to stay under the 450-line cap.

#[path = "core_xml_tests.rs"]
mod core_xml_tests;
#[path = "core_opc_tests.rs"]
mod core_opc_tests;
#[path = "core_edit_tests.rs"]
mod core_edit_tests;
#[path = "core_verify_tests.rs"]
mod core_verify_tests;
#[path = "core_transaction_tests.rs"]
mod core_transaction_tests;
#[path = "core_package_transaction_tests.rs"]
mod core_package_transaction_tests;
#[path = "core_proof_tests.rs"]
mod core_proof_tests;

use crate::edit::target::ElementStep;
use crate::limits::Limits;
use crate::transaction::CommitIdentity;
use crate::xml::XmlSourceMap;
use crate::zip::crc32;
use flate2::write::DeflateEncoder;
use flate2::Compression as FlateCompression;
use std::io::Write;

const NS_W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

fn blob(bytes: &[u8]) -> &[u8] {
    bytes
}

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
        ("custom/unknown.bin", blob(b"opaque")),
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
