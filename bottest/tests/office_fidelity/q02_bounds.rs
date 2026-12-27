//! Q02 (#4719) — bounded reader/graph probes for the hostile-file gate.
//!
//! Complements `hostile.rs` (malformed Docs/Slides reader corpus) with the
//! package-level bounds that run in memory without a scanner or disk writes:
//! the bounded XML read window, relationship chain depth and relationship edge
//! budget. The scanner requirement is disabled explicitly so these guards are
//! tested independently of process-wide scanner registration.

use std::io::{Cursor, Write};

use botsecurity_core::upload_error::UploadError;
use botsecurity_core::upload_hostile::{inspect_hostile_upload_with, HostileFilePolicy};

fn policy(max_entries: usize) -> HostileFilePolicy {
    HostileFilePolicy {
        max_entries,
        require_malware_scanner: false,
        ..HostileFilePolicy::default()
    }
}

fn zip_stored(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::FileOptions::<()>::default()
        .compression_method(zip::CompressionMethod::Stored);
    for (name, body) in entries {
        writer
            .start_file(name.as_str(), options)
            .expect("test zip entry must start");
        writer.write_all(body).expect("test zip entry must write");
    }
    writer.finish().expect("test zip must finish").into_inner()
}

#[test]
fn bounded_xml_read_covers_large_parts_without_unbounded_body_reads() {
    let mut doctype = b"<!DOCTYPE project [<!ENTITY x 'y'>]><root>".to_vec();
    doctype.extend(std::iter::repeat(b'a').take(2 * 1024 * 1024));
    doctype.extend_from_slice(b"</root>");
    let bytes = zip_stored(&[("word/document.xml".to_string(), doctype)]);
    let error = inspect_hostile_upload_with(&bytes, "doctype.docx", &policy(4096))
        .expect_err("DOCTYPE in a large XML part must be refused");
    assert_eq!(
        error,
        UploadError::ArchiveUnsafe {
            reason: "xml doctype"
        }
    );

    let mut safe = b"<root>".to_vec();
    safe.extend(std::iter::repeat(b'a').take(2 * 1024 * 1024));
    safe.extend_from_slice(b"</root>");
    let bytes = zip_stored(&[("word/document.xml".to_string(), safe)]);
    inspect_hostile_upload_with(&bytes, "large.docx", &policy(4096))
        .expect("a shallow XML part larger than the read window must stay accepted");
}

#[test]
fn relationship_chain_over_depth_budget_is_refused() {
    const NODES: usize = 65;
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    for index in 0..NODES {
        entries.push((format!("word/p{index}.xml"), b"<x/>".to_vec()));
        if index + 1 < NODES {
            let rel = format!(
                r#"<Relationships><Relationship Id="rId1" Target="p{}.xml"/></Relationships>"#,
                index + 1
            );
            entries.push((format!("word/_rels/p{index}.xml.rels"), rel.into_bytes()));
        }
    }
    let bytes = zip_stored(&entries);
    let error = inspect_hostile_upload_with(&bytes, "chain.docx", &policy(4096))
        .expect_err("a relationship chain beyond 64 hops must be refused");
    assert_eq!(
        error,
        UploadError::ArchiveUnsafe {
            reason: "relationship depth budget"
        }
    );
}

#[test]
fn relationship_edge_budget_is_enforced() {
    const EDGES: usize = 10_001;
    let mut entries: Vec<(String, Vec<u8>)> = Vec::with_capacity(EDGES + 2);
    entries.push(("word/hub.xml".to_string(), b"<hub/>".to_vec()));
    let mut rels = String::from("<Relationships>");
    for index in 0..EDGES {
        let target = format!("targets/t{index}.xml");
        entries.push((format!("word/{target}"), b"<t/>".to_vec()));
        rels.push_str(&format!(
            r#"<Relationship Id="rId{index}" Target="{target}"/>"#
        ));
    }
    rels.push_str("</Relationships>");
    entries.push(("word/_rels/hub.xml.rels".to_string(), rels.into_bytes()));
    let bytes = zip_stored(&entries);
    let error = inspect_hostile_upload_with(&bytes, "edges.docx", &policy(20_000))
        .expect_err("the relationship edge budget must be enforced");
    assert_eq!(
        error,
        UploadError::ArchiveUnsafe {
            reason: "relationship edge budget"
        }
    );
}
