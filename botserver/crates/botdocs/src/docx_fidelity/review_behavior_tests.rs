//! Behavioral regressions for #4256 review threads and range pairing.

use std::collections::BTreeMap;

use super::*;
use super::review_test_support::*;
use crate::docx_fidelity::package::validate_package_fidelity;

#[test]
fn comment_thread_metadata_parses_reply_ancestry_and_resolution() -> Result<(), String> {
    let parts = thread_parts();
    validate_comment_parts(&parts, &thread_document())?;
    let threads = comment_threads(&parts)?;
    assert_eq!(threads.len(), 3);
    let root = threads
        .iter()
        .find(|node| node.comment_id == "0")
        .ok_or("missing root comment")?;
    assert_eq!(root.parent_comment_id, None);
    assert_eq!(root.resolved, Some(true));
    assert_eq!(root.durable_id.as_deref(), Some("DURABLE-0"));
    assert_eq!(root.replies, vec!["1".to_string(), "2".to_string()]);
    let reply = threads
        .iter()
        .find(|node| node.comment_id == "1")
        .ok_or("missing reply comment")?;
    assert_eq!(reply.parent_comment_id.as_deref(), Some("0"));
    assert_eq!(reply.resolved, Some(false));
    assert_eq!(reply.durable_id.as_deref(), Some("DURABLE-1"));
    assert_eq!(reply.date_utc.as_deref(), Some("2026-01-02T00:00:00Z"));
    Ok(())
}

#[test]
fn comment_thread_metadata_rejects_orphans_cycles_and_bad_resolution_state() -> Result<(), String> {
    let document_xml = thread_document();
    let base = thread_parts();
    let mutate = |name: &str, from: &str, to: &str| -> Result<BTreeMap<String, Vec<u8>>, String> {
        let mut parts = base.clone();
        let text = String::from_utf8_lossy(parts.get(name).ok_or("missing part")?).to_string();
        let changed = text.replace(from, to);
        if changed == text {
            return Err(format!("mutation did not change {name}"));
        }
        parts.insert(name.to_string(), changed.into_bytes());
        Ok(parts)
    };
    let cases = [
        (
            "word/commentsExtended.xml",
            r#"w15:paraIdParent="11111111""#,
            r#"w15:paraIdParent="99999999""#,
            "parent paragraph id",
        ),
        (
            "word/commentsExtended.xml",
            r#"w15:done="1""#,
            r#"w15:done="maybe""#,
            "invalid value",
        ),
        (
            "word/commentsExtended.xml",
            r#"w15:paraId="11111111""#,
            r#"w15:paraId="99999999""#,
            "has no comment",
        ),
        (
            "word/commentsIds.xml",
            r#"w16cid:paraId="33333333""#,
            r#"w16cid:paraId="99999999""#,
            "has no comment",
        ),
        (
            "word/commentsExtensible.xml",
            r#"w16cex:durableId="DURABLE-2""#,
            r#"w16cex:durableId="MISSING""#,
            "commentsExtensible",
        ),
    ];
    for (part, from, to, expected) in cases {
        let parts = mutate(part, from, to)?;
        let error = validate_comment_parts(&parts, &document_xml)
            .err()
            .ok_or_else(|| format!("expected rejection for {part}: {from}"))?;
        assert!(error.contains(expected), "error {error:?} should contain {expected:?}");
    }
    let parts = mutate(
        "word/commentsIds.xml",
        r#"<w16cid:commentId w16cid:paraId="33333333" w16cid:durableId="DURABLE-2"/>"#,
        "",
    )?;
    let error = validate_comment_parts(&parts, &document_xml)
        .err()
        .ok_or("missing commentsIds entry must fail")?;
    assert!(error.contains("no commentsIds entry"), "unexpected {error}");
    let parts = mutate(
        "word/commentsExtended.xml",
        r#"<w15:commentEx w15:paraId="11111111" w15:done="1"/>"#,
        r#"<w15:commentEx w15:paraId="11111111" w15:paraIdParent="22222222" w15:done="1"/>"#,
    )?;
    let error = validate_comment_parts(&parts, &document_xml)
        .err()
        .ok_or("thread cycle must fail")?;
    assert!(error.contains("cycle"), "unexpected {error}");
    let mut parts = thread_parts();
    parts.remove("word/commentsExtended.xml");
    validate_comment_threads(&parts)?;
    Ok(())
}

#[test]
fn empty_orphan_comments_part_is_accepted_but_populated_orphan_is_refused() -> Result<(), String> {
    let document_xml = document(r#"<w:p><w:r><w:t>Body</w:t></w:r></w:p>"#);
    let mut parts = docx_rs_empty_comment_parts();
    validate_comment_parts(&parts, &document_xml)?;
    validate_comment_threads(&parts)?;

    let bare_comments = BTreeMap::from([(
        "word/comments.xml".to_string(),
        DOCX_RS_EMPTY_COMMENTS_XML.as_bytes().to_vec(),
    )]);
    validate_comment_parts(&bare_comments, &document_xml)?;

    let populated = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:comments xmlns:w="{w}" xmlns:w14="{w14}">"#,
            r#"<w:comment w:id="0" w:author="Author One" w:date="2026-01-01T00:00:00Z">"#,
            r#"<w:p w14:paraId="11111111"><w:r><w:t>Loose</w:t></w:r></w:p></w:comment>"#,
            r#"</w:comments>"#
        ),
        w = W_NS,
        w14 = W14_NS
    );
    parts.insert("word/comments.xml".to_string(), populated.into_bytes());
    let error = validate_comment_parts(&parts, &document_xml)
        .err()
        .ok_or("populated orphan comments must be refused")?;
    assert!(error.contains("orphan comment id 0"), "unexpected {error}");

    let anchored_doc = document(concat!(
        r#"<w:p><w:commentRangeStart w:id="0"/><w:r><w:t>Body</w:t></w:r>"#,
        r#"<w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p>"#
    ));
    let error = validate_comment_parts(&parts, &anchored_doc)
        .err()
        .ok_or("populated comments without a relationship must be refused")?;
    assert!(
        error.contains("word/comments.xml has no document relationship"),
        "unexpected {error}"
    );

    let unexpected_child = format!(
        r#"<w:comments xmlns:w="{W_NS}"><w:comment w:author="Author One"/></w:comments>"#
    );
    parts.insert("word/comments.xml".to_string(), unexpected_child.into_bytes());
    let error = validate_comment_parts(&parts, &document_xml)
        .err()
        .ok_or("comments part with child content must not be stripped as empty")?;
    assert!(error.contains("word/comments.xml"), "unexpected {error}");

    validate_comment_parts(&thread_parts(), &thread_document())?;
    let mut missing_relationship = thread_parts();
    missing_relationship.remove("word/_rels/document.xml.rels");
    let error = validate_comment_parts(&missing_relationship, &thread_document())
        .err()
        .ok_or("real comments without a relationship must be refused")?;
    assert!(
        error.contains("word/comments.xml has no document relationship"),
        "unexpected {error}"
    );
    Ok(())
}

#[test]
fn docx_rs_empty_comments_package_can_be_patched_without_review_refusal() -> Result<(), String> {
    use std::io::Cursor;

    let mut buffer = Cursor::new(Vec::new());
    docx_rs::Docx::new()
        .add_paragraph(docx_rs::Paragraph::new().add_run(docx_rs::Run::new().add_text("Keep me")))
        .add_paragraph(docx_rs::Paragraph::new().add_run(docx_rs::Run::new().add_text("Edit me")))
        .build()
        .pack(&mut buffer)
        .map_err(|error| format!("pack docx-rs seed: {error}"))?;
    let original = buffer.into_inner();
    let parts = zip_parts(&original)?;
    let comments = parts
        .get("word/comments.xml")
        .ok_or("docx-rs seed must contain word/comments.xml")?;
    assert_eq!(
        comments.as_slice(),
        DOCX_RS_EMPTY_COMMENTS_XML.as_bytes(),
        "docx-rs seed should carry its content-free comments part"
    );
    let rels = String::from_utf8_lossy(
        parts
            .get("word/_rels/document.xml.rels")
            .ok_or("docx-rs seed must contain document relationships")?,
    );
    assert!(
        !rels.contains(r#"Target="comments.xml""#),
        "docx-rs seed should omit the comments relationship: {rels}"
    );
    let document_xml = String::from_utf8_lossy(
        parts
            .get("word/document.xml")
            .ok_or("docx-rs seed must contain word/document.xml")?,
    );
    validate_comment_parts(&parts, &document_xml)?;
    validate_package_fidelity(&original, &original).map_err(|errors| errors.join("; "))?;

    let outcome = crate::docx_patch::patch_docx(
        &original,
        &["Keep me".to_string(), "Edited".to_string()],
    )
    .map_err(|error| error.code().to_string())?;
    assert!(
        outcome.patched(),
        "docx-rs seed was refused: {}",
        outcome.report.warning_codes()
    );
    let patched = outcome.bytes.ok_or("patched bytes expected")?;
    validate_package_fidelity(&original, &patched).map_err(|errors| errors.join("; "))?;
    let patched_xml = crate::ooxml::main_document_xml(&patched)?;
    assert!(patched_xml.contains("Keep me"), "untouched text lost: {patched_xml}");
    assert!(patched_xml.contains("Edited"), "edit did not land: {patched_xml}");
    assert_eq!(
        zip_parts(&patched)?.get("word/comments.xml"),
        parts.get("word/comments.xml"),
        "the tolerated orphan comments part is preserved verbatim"
    );
    Ok(())
}

#[test]
fn review_pairing_zero_width_and_range_semantics_are_enforced() -> Result<(), String> {
    let zero = document(
        r#"<w:p><w:commentRangeStart w:id="0"/><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p>"#,
    );
    validate_review_pairing(&zero)?;
    let wide = document(
        r#"<w:p><w:commentRangeStart w:id="0"/><w:r><w:t>text</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p>"#,
    );
    validate_review_pairing(&wide)?;
    let error = validate_comment_range_semantics(&zero, &wide)
        .err()
        .ok_or("zero-width anchor widening must fail")?;
    assert!(error.contains("zero-width anchor changed width"), "unexpected {error}");
    let orphan_end = document(r#"<w:p><w:commentRangeEnd w:id="5"/></w:p>"#);
    assert_eq!(
        validate_review_pairing(&orphan_end).err().as_deref(),
        Some("orphan comment range end id 5")
    );
    let orphan_ref = document(r#"<w:p><w:r><w:commentReference w:id="5"/></w:r></w:p>"#);
    assert_eq!(
        validate_review_pairing(&orphan_ref).err().as_deref(),
        Some("orphan comment reference id 5")
    );
    let missing_ref = document(
        r#"<w:p><w:commentRangeStart w:id="0"/><w:commentRangeEnd w:id="0"/></w:p>"#,
    );
    assert_eq!(
        validate_review_pairing(&missing_ref).err().as_deref(),
        Some("comment range id 0 has no reference")
    );
    let early_ref = document(
        r#"<w:p><w:commentRangeStart w:id="0"/><w:r><w:commentReference w:id="0"/></w:r><w:commentRangeEnd w:id="0"/></w:p>"#,
    );
    let error = validate_review_pairing(&early_ref)
        .err()
        .ok_or("reference before range end must fail")?;
    assert!(error.contains("precedes its range end"), "unexpected {error}");
    let duplicate = document(
        r#"<w:p><w:commentRangeStart w:id="0"/><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r><w:commentRangeStart w:id="0"/></w:p>"#,
    );
    let error = validate_review_pairing(&duplicate)
        .err()
        .ok_or("duplicate marker must fail")?;
    assert!(error.contains("duplicate commentRangeStart id 0"), "unexpected {error}");
    Ok(())
}


#[test]
fn synthetic_docx_fixtures_keep_review_markup_and_threads() -> Result<(), String> {
    let delins = include_bytes!("../../tests/fixtures/synthetic_delins.docx");
    let review = include_bytes!("../../tests/fixtures/synthetic_review_markup.docx");
    let delins_doc = crate::ooxml::main_document_xml(delins)?;
    assert_eq!(delins_doc.matches("<w:ins ").count(), 32);
    assert_eq!(delins_doc.matches("<w:del ").count(), 4);
    assert_eq!(delins_doc.matches("<w:fldChar ").count(), 42);
    assert_eq!(delins_doc.matches("<w:numPr>").count(), 19);
    let delins_paragraphs: Vec<&str> = delins_doc.split("<w:p>").skip(1).collect();
    assert!(
        delins_paragraphs
            .get(4)
            .map(|paragraph| paragraph.contains("<w:ins "))
            .unwrap_or(false)
    );
    assert!(
        delins_paragraphs
            .get(8)
            .map(|paragraph| {
                paragraph.contains("<w:del ") && paragraph.contains("<w:fldChar ")
            })
            .unwrap_or(false)
    );
    validate_package_fidelity(delins, delins).map_err(|errors| errors.join("; "))?;

    let review_doc = crate::ooxml::main_document_xml(review)?;
    validate_review_pairing(&review_doc)?;
    let parts = zip_parts(review)?;
    validate_package_fidelity(review, review).map_err(|errors| errors.join("; "))?;
    validate_comment_parts(&parts, &review_doc)?;
    let threads = comment_threads(&parts)?;
    let root = threads
        .iter()
        .find(|node| node.comment_id == "0")
        .ok_or("missing fixture root comment")?;
    assert_eq!(root.resolved, Some(true));
    assert_eq!(root.replies.len(), 2);
    Ok(())
}
