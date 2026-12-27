//! Shared synthetic DOCX builders for #4256 behavioral tests.

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};


pub(super) const DOC_NS: &str = concat!(
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" "#,
    r#"xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml""#
);
pub(super) const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
pub(super) const W14_NS: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
pub(super) const W15_NS: &str = "http://schemas.microsoft.com/office/word/2012/wordml";
pub(super) const W16CID_NS: &str = "http://schemas.microsoft.com/office/word/2016/wordml/cid";
pub(super) const W16CEX_NS: &str = "http://schemas.microsoft.com/office/word/2018/wordml/cex";
pub(super) const REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
pub(super) const OFFICE_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
pub(super) const COMMENTS_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments";

pub(super) fn document(body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {DOC_NS}><w:body>{body}<w:sectPr/></w:body></w:document>"#
    )
}

pub(super) fn relationships(entries: &[(&str, &str, &str)]) -> String {
    let mut body = String::new();
    for (id, kind, target) in entries {
        body.push_str(&format!(
            r#"<Relationship Id="{id}" Type="{kind}" Target="{target}"/>"#
        ));
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{REL_NS}">{body}</Relationships>"#
    )
}

pub(super) fn build_zip(parts: &[(&str, &str)]) -> Result<Vec<u8>, String> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, content) in parts {
        writer
            .start_file(*name, options)
            .map_err(|error| format!("start {name}: {error}"))?;
        writer
            .write_all(content.as_bytes())
            .map_err(|error| format!("write {name}: {error}"))?;
    }
    let cursor = writer.finish().map_err(|error| format!("finish: {error}"))?;
    Ok(cursor.into_inner())
}

pub(super) fn zip_parts(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes.to_vec())).map_err(|e| format!("open zip: {e}"))?;
    let mut parts = BTreeMap::new();
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| format!("zip entry {index}: {e}"))?;
        let name = entry
            .name()
            .map_err(|e| format!("zip entry {index} name: {e}"))?
            .to_string();
        let mut content = Vec::new();
        entry
            .read_to_end(&mut content)
            .map_err(|e| format!("read {name}: {e}"))?;
        parts.insert(name, content);
    }
    Ok(parts)
}

pub(super) fn content_types() -> String {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>"#.to_string()
}

pub(super) fn base_zip(document_xml: &str) -> Result<Vec<u8>, String> {
    let types = content_types();
    build_zip(&[
        ("[Content_Types].xml", types.as_str()),
        ("word/styles.xml", r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#),
        ("word/document.xml", document_xml),
    ])
}

pub(super) fn synthetic_comment_parts() -> Vec<(&'static str, String)> {
    let comments = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:comments xmlns:w="{w}" xmlns:w14="{w14}">"#,
            r#"<w:comment w:id="0" w:author="Author One" w:date="2026-01-01T00:00:00Z">"#,
            r#"<w:p w14:paraId="11111111"><w:r><w:t>Root comment</w:t></w:r></w:p></w:comment>"#,
            r#"<w:comment w:id="1" w:author="Author Two" w:date="2026-01-02T00:00:00Z">"#,
            r#"<w:p w14:paraId="22222222"><w:r><w:t>Reply one</w:t></w:r></w:p></w:comment>"#,
            r#"<w:comment w:id="2" w:author="Author Three" w:date="2026-01-03T00:00:00Z">"#,
            r#"<w:p w14:paraId="33333333"><w:r><w:t>Reply two</w:t></w:r></w:p></w:comment>"#,
            r#"</w:comments>"#
        ),
        w = W_NS,
        w14 = W14_NS
    );
    let extended = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w15:commentsEx xmlns:w15="{w15}">"#,
            r#"<w15:commentEx w15:paraId="11111111" w15:done="1"/>"#,
            r#"<w15:commentEx w15:paraId="22222222" w15:paraIdParent="11111111" w15:done="0"/>"#,
            r#"<w15:commentEx w15:paraId="33333333" w15:paraIdParent="11111111" w15:done="0"/>"#,
            r#"</w15:commentsEx>"#
        ),
        w15 = W15_NS
    );
    let ids = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w16cid:commentsIds xmlns:w16cid="{w16cid}">"#,
            r#"<w16cid:commentId w16cid:paraId="11111111" w16cid:durableId="DURABLE-0"/>"#,
            r#"<w16cid:commentId w16cid:paraId="22222222" w16cid:durableId="DURABLE-1"/>"#,
            r#"<w16cid:commentId w16cid:paraId="33333333" w16cid:durableId="DURABLE-2"/>"#,
            r#"</w16cid:commentsIds>"#
        ),
        w16cid = W16CID_NS
    );
    let extensible = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w16cex:commentsExtensible xmlns:w16cex="{w16cex}">"#,
            r#"<w16cex:commentExtensible w16cex:durableId="DURABLE-0" w16cex:dateUtc="2026-01-01T00:00:00Z"/>"#,
            r#"<w16cex:commentExtensible w16cex:durableId="DURABLE-1" w16cex:dateUtc="2026-01-02T00:00:00Z"/>"#,
            r#"<w16cex:commentExtensible w16cex:durableId="DURABLE-2" w16cex:dateUtc="2026-01-03T00:00:00Z"/>"#,
            r#"</w16cex:commentsExtensible>"#
        ),
        w16cex = W16CEX_NS
    );
    vec![
        ("word/comments.xml", comments),
        ("word/commentsExtended.xml", extended),
        ("word/commentsIds.xml", ids),
        ("word/commentsExtensible.xml", extensible),
    ]
}

pub(super) const DOCX_RS_EMPTY_COMMENTS_XML: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<w:comments xmlns:o="urn:schemas-microsoft-com:office:office" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:v="urn:schemas-microsoft-com:vml" "#,
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
    r#"xmlns:w10="urn:schemas-microsoft-com:office:word" "#,
    r#"xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" "#,
    r#"xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" "#,
    r#"xmlns:wpg="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup" "#,
    r#"xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" "#,
    r#"xmlns:wp14="http://schemas.microsoft.com/office/word/2010/wordprocessingDrawing" "#,
    r#"xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" "#,
    r#"mc:Ignorable="w14 wp14" />"#
);

/// The comment parts and relationships docx-rs writes for a document without
/// comments: an empty `word/comments.xml` with no document relationship, plus
/// the unconditional empty `commentsExtended` relationship.
pub(super) fn docx_rs_empty_comment_parts() -> BTreeMap<String, Vec<u8>> {
    let extended = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w15:commentsEx xmlns:w15="{W15_NS}" />"#
    );
    let rels = relationships(&[(
        "rId5",
        "http://schemas.microsoft.com/office/2011/relationships/commentsExtended",
        "commentsExtended.xml",
    )]);
    BTreeMap::from([
        (
            "word/comments.xml".to_string(),
            DOCX_RS_EMPTY_COMMENTS_XML.as_bytes().to_vec(),
        ),
        (
            "word/commentsExtended.xml".to_string(),
            extended.into_bytes(),
        ),
        (
            "word/_rels/document.xml.rels".to_string(),
            rels.into_bytes(),
        ),
    ])
}

pub(super) fn thread_parts() -> BTreeMap<String, Vec<u8>> {
    let rels = relationships(&[
        ("rId1", COMMENTS_REL, "comments.xml"),
        (
            "rId2",
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/commentsExtended",
            "commentsExtended.xml",
        ),
        (
            "rId3",
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/commentsIds",
            "commentsIds.xml",
        ),
        (
            "rId4",
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/commentsExtensible",
            "commentsExtensible.xml",
        ),
    ]);
    let mut parts: BTreeMap<String, Vec<u8>> = synthetic_comment_parts()
        .into_iter()
        .map(|(name, content)| (name.to_string(), content.into_bytes()))
        .collect();
    parts.insert(
        "word/_rels/document.xml.rels".to_string(),
        rels.into_bytes(),
    );
    parts
}

pub(super) fn thread_document() -> String {
    document(concat!(
        r#"<w:p><w:commentRangeStart w:id="0"/><w:r><w:t>Root</w:t></w:r><w:commentRangeEnd w:id="0"/>"#,
        r#"<w:r><w:commentReference w:id="0"/></w:r>"#,
        r#"<w:commentRangeStart w:id="1"/><w:r><w:t>reply</w:t></w:r><w:commentRangeEnd w:id="1"/>"#,
        r#"<w:r><w:commentReference w:id="1"/></w:r>"#,
        r#"<w:commentRangeStart w:id="2"/><w:r><w:t>reply</w:t></w:r><w:commentRangeEnd w:id="2"/>"#,
        r#"<w:r><w:commentReference w:id="2"/></w:r></w:p>"#
    ))
}

pub(super) fn single_comment_zip(document_xml: &str) -> Result<Vec<u8>, String> {
    single_comment_zip_with_author(document_xml, "Author One")
}

pub(super) fn single_comment_zip_with_author(
    document_xml: &str,
    author: &str,
) -> Result<Vec<u8>, String> {
    let comments = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:comments xmlns:w="{w}" xmlns:w14="{w14}">"#,
            r#"<w:comment w:id="0" w:author="{author}" w:date="2026-01-01T00:00:00Z">"#,
            r#"<w:p w14:paraId="11111111"><w:r><w:t>Comment</w:t></w:r></w:p></w:comment>"#,
            r#"</w:comments>"#
        ),
        w = W_NS,
        w14 = W14_NS,
        author = author
    );
    let chapter_rels = relationships(&[("rId1", COMMENTS_REL, "comments.xml")]);
    let document_rels = relationships(&[("rId1", OFFICE_REL, "word/document.xml")]);
    let types = content_types();
    build_zip(&[
        ("[Content_Types].xml", types.as_str()),
        ("_rels/.rels", document_rels.as_str()),
        ("word/comments.xml", comments.as_str()),
        ("word/_rels/document.xml.rels", chapter_rels.as_str()),
        ("word/document.xml", document_xml),
    ])
}
