//! #4210/#4206 — generated DOCX packages must not ship empty comment parts.

use std::io::{Cursor, Read, Write};

use super::strip_orphan_comment_parts;
use crate::math_omml_scan::next_tag;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

fn zip_parts(bytes: &[u8]) -> Result<std::collections::BTreeMap<String, Vec<u8>>, String> {
    let mut archive =
        ZipArchive::new(Cursor::new(bytes.to_vec())).map_err(|error| format!("open zip: {error}"))?;
    let mut parts = std::collections::BTreeMap::new();
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("zip entry {index}: {error}"))?;
        let name = entry
            .name()
            .map_err(|error| format!("zip entry {index} name: {error}"))?
            .to_string();
        let mut content = Vec::new();
        entry
            .read_to_end(&mut content)
            .map_err(|error| format!("read {name}: {error}"))?;
        parts.insert(name, content);
    }
    Ok(parts)
}

fn has_comment_relationship(xml: &str) -> bool {
    let mut pos = 0;
    while let Some(tag) = next_tag(xml, pos) {
        pos = tag.end;
        if tag.local != "Relationship" || tag.closing {
            continue;
        }
        if let Some(kind) = crate::docx_fidelity::fingerprint::attr_from_tag(tag.body, "Type") {
            if let Some(suffix) = kind.rsplit('/').next() {
                if matches!(
                    suffix,
                    "comments" | "commentsExtended" | "commentsIds" | "commentsExtensible"
                ) {
                    return true;
                }
            }
        }
    }
    false
}

fn synthetic_package(comments_xml: &str) -> Result<Vec<u8>, String> {
    let document = r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Body</w:t></w:r></w:p></w:body></w:document>"#;
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/commentsExtended" Target="commentsExtended.xml"/></Relationships>"#;
    let content_types = r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Override PartName="/word/comments.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml"/><Override PartName="/word/commentsExtended.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.commentsExtended+xml"/></Types>"#;
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, data) in [
        ("[Content_Types].xml", content_types.as_bytes()),
        ("word/document.xml", document.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
        ("word/comments.xml", comments_xml.as_bytes()),
        (
            "word/commentsExtended.xml",
            br#"<w15:commentsEx xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml"/>"#,
        ),
    ] {
        writer
            .start_file(name, options)
            .map_err(|error| format!("start {name}: {error}"))?;
        writer
            .write_all(data)
            .map_err(|error| format!("write {name}: {error}"))?;
    }
    Ok(writer
        .finish()
        .map_err(|error| format!("finish: {error}"))?
        .into_inner())
}

#[test]
fn generated_docx_has_no_orphan_comment_parts_relationships_or_content_types() -> Result<(), String> {
    let bytes = crate::storage_docx::convert_html_to_docx(
        "Report",
        "<p>Body</p><table><tr><td>Cell</td></tr></table>",
    )
    .map_err(|error| format!("build generated DOCX: {error}"))?;
    let parts = zip_parts(&bytes)?;
    for part in [
        "word/comments.xml",
        "word/commentsExtended.xml",
        "word/commentsIds.xml",
        "word/commentsExtensible.xml",
    ] {
        assert!(
            !parts.contains_key(part),
            "generated package must not ship orphan {part}"
        );
    }
    let rels = String::from_utf8_lossy(
        parts
            .get("word/_rels/document.xml.rels")
            .ok_or("document relationships must exist")?,
    );
    assert!(
        !has_comment_relationship(&rels),
        "generated package keeps an orphan comment relationship: {rels}"
    );
    let content_types = String::from_utf8_lossy(
        parts
            .get("[Content_Types].xml")
            .ok_or("content types must exist")?,
    );
    assert!(
        !content_types.contains("/word/comments.xml") &&
            !content_types.contains("/word/commentsExtended.xml"),
        "generated package keeps stale comment content-type overrides: {content_types}"
    );
    docx_rs::read_docx(&bytes).map_err(|error| format!("generated DOCX needs repair: {error}"))?;
    Ok(())
}

#[test]
fn synthetic_empty_comment_parts_are_removed_together() -> Result<(), String> {
    let original = synthetic_package(
        r#"<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#,
    )?;
    let cleaned = strip_orphan_comment_parts(&original)?;
    let parts = zip_parts(&cleaned)?;
    assert!(!parts.contains_key("word/comments.xml"));
    assert!(!parts.contains_key("word/commentsExtended.xml"));
    let rels = String::from_utf8_lossy(
        parts
            .get("word/_rels/document.xml.rels")
            .ok_or("relationships remain")?,
    );
    assert!(!has_comment_relationship(&rels), "{rels}");
    assert!(!String::from_utf8_lossy(
        parts
            .get("[Content_Types].xml")
            .ok_or("content types remain")?
    )
    .contains("comments"));
    Ok(())
}

#[test]
fn populated_comments_are_never_stripped() -> Result<(), String> {
    let original = synthetic_package(concat!(
        r#"<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:comment w:id="0" w:author="Author"><w:p><w:r><w:t>Keep</w:t></w:r></w:p></w:comment>"#,
        r#"</w:comments>"#
    ))?;
    let cleaned = strip_orphan_comment_parts(&original)?;
    assert_eq!(cleaned, original, "real comments must be preserved verbatim");
    Ok(())
}
