//! #4681 / D01 wiring — story-scoped paragraph edits through the DOCX package
//! path use the unified story map to select one story part/paragraph and leave
//! every other part byte-exact.

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::*;
use crate::docx_fidelity::StoryMapError;

const NAMESPACES: &str = concat!(
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml""#
);

fn story_package() -> Result<Vec<u8>, String> {
    let document = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:document {NAMESPACES}><w:body>"#,
            r#"<w:p w14:paraId="BODY_A"><w:r><w:t>Repeated</w:t></w:r></w:p>"#,
            r#"<w:p w14:paraId="BODY_B"><w:r><w:t>Repeated</w:t></w:r></w:p>"#,
            r#"<w:sectPr><w:headerReference w:type="default" r:id="rId1"/>"#,
            r#"<w:footerReference w:type="default" r:id="rId2"/></w:sectPr>"#,
            r#"</w:body></w:document>"#
        ),
        NAMESPACES = NAMESPACES
    );
    story_package_with_document(&document)
}

fn story_package_with_document(document: &str) -> Result<Vec<u8>, String> {
    let header = format!(
        concat!(
            r#"<w:hdr {NAMESPACES}>"#,
            r#"<w:p w14:paraId="HDR_ONCE"><w:r><w:t>Repeated</w:t></w:r></w:p>"#,
            r#"<w:p w14:paraId="HDR_FIELD"><w:fldSimple w:instr=" PAGE ">"#,
            r#"<w:r><w:t>1</w:t></w:r></w:fldSimple></w:p></w:hdr>"#
        ),
        NAMESPACES = NAMESPACES
    );
    let footer = format!(
        concat!(
            r#"<w:ftr {NAMESPACES}>"#,
            r#"<w:p w14:paraId="FOOT_ONCE"><w:r><w:rPr><w:b/></w:rPr>"#,
            r#"<w:t>Repeated</w:t></w:r><w:r><w:rPr><w:i/></w:rPr>"#,
            r#"<w:t xml:space="preserve"> tail</w:t></w:r></w:p>"#,
            r#"<w:p w14:paraId="FOOT_SECOND"><w:r><w:t>Repeated unchanged footer</w:t></w:r></w:p>"#,
            r#"</w:ftr>"#
        ),
        NAMESPACES = NAMESPACES
    );
    let footnotes = format!(
        concat!(
            r#"<w:footnotes {NAMESPACES}><w:footnote w:id="2">"#,
            r#"<w:p w14:paraId="FN_ONCE"><w:r><w:t>Repeated</w:t></w:r></w:p>"#,
            r#"</w:footnote></w:footnotes>"#
        ),
        NAMESPACES = NAMESPACES
    );
    let endnotes = format!(
        concat!(
            r#"<w:endnotes {NAMESPACES}><w:endnote w:id="3">"#,
            r#"<w:p w14:paraId="EN_ONCE"><w:r><w:t>Repeated</w:t></w:r></w:p>"#,
            r#"</w:endnote></w:endnotes>"#
        ),
        NAMESPACES = NAMESPACES
    );
    let rels = concat!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>"#,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>"#,
        r#"</Relationships>"#
    );
    let media: &[u8] = &[0, 159, 146, 150, 255, 1, 2, 3];
    let content_types: &[u8] = br#"<Types/>"#;
    build_package(&[
        ("[Content_Types].xml", content_types),
        ("word/document.xml", document.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
        ("word/header1.xml", header.as_bytes()),
        ("word/footer1.xml", footer.as_bytes()),
        ("word/footnotes.xml", footnotes.as_bytes()),
        ("word/endnotes.xml", endnotes.as_bytes()),
        ("word/media/image1.bin", media),
    ])
}

fn build_package(parts: &[(&str, &[u8])]) -> Result<Vec<u8>, String> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, content) in parts {
        writer
            .start_file(*name, options)
            .map_err(|error| format!("start {name}: {error}"))?;
        writer
            .write_all(content)
            .map_err(|error| format!("write {name}: {error}"))?;
    }
    let cursor = writer.finish().map_err(|error| format!("finish: {error}"))?;
    Ok(cursor.into_inner())
}

fn zip_parts(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut archive =
        ZipArchive::new(Cursor::new(bytes.to_vec())).map_err(|error| format!("open zip: {error}"))?;
    let mut parts = BTreeMap::new();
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

fn paragraph_fragments(xml: &str) -> Vec<String> {
    scan_paragraphs(xml)
        .iter()
        .map(|span| xml[span.start..span.end].to_string())
        .collect()
}

fn text_part(parts: &BTreeMap<String, Vec<u8>>, name: &str) -> Result<String, String> {
    let bytes = parts
        .get(name)
        .ok_or_else(|| format!("part {name} missing"))?;
    String::from_utf8(bytes.clone()).map_err(|error| format!("part {name} utf8: {error}"))
}

#[test]
fn story_edit_targets_each_story_and_preserves_every_other_part_and_paragraph()
-> Result<(), String> {
    let original = story_package()?;
    let targets = [
        ("word/header1.xml", "HDR_ONCE", "Repeated header"),
        ("word/footer1.xml", "FOOT_ONCE", "Repeated footer"),
        ("word/footnotes.xml", "FN_ONCE", "Repeated footnote"),
        ("word/endnotes.xml", "EN_ONCE", "Repeated endnote"),
        ("word/document.xml", "BODY_B", "Repeated second body"),
    ];
    for (part, para_id, replacement) in targets {
        let outcome = patch_story_paragraph(&original, part, para_id, replacement)
            .map_err(|error| format!("{part}#{para_id}: {error}"))?;
        assert_eq!(
            outcome.report.warnings,
            Vec::new(),
            "{part}#{para_id} refused: {}",
            outcome.report.warning_codes()
        );
        assert_eq!(outcome.report.re_emitted, 1, "{part}#{para_id} edit count");
        let patched = outcome
            .bytes
            .ok_or_else(|| format!("{part}#{para_id} produced no package"))?;
        assert_ne!(patched, original, "{part}#{para_id} must change package bytes");

        let before = zip_parts(&original)?;
        let after = zip_parts(&patched)?;
        assert_eq!(
            before.keys().collect::<Vec<_>>(),
            after.keys().collect::<Vec<_>>(),
            "{part}#{para_id} changed the package part list"
        );
        for (name, content) in &before {
            if name == part {
                assert_ne!(
                    after.get(name),
                    Some(content),
                    "{part}#{para_id} must change its own story part"
                );
                continue;
            }
            assert_eq!(
                after.get(name),
                Some(content),
                "{part}#{para_id} touched unrelated part {name}"
            );
        }

        let before_xml = text_part(&before, part)?;
        let after_xml = text_part(&after, part)?;
        let before_paragraphs = paragraph_fragments(&before_xml);
        let after_paragraphs = paragraph_fragments(&after_xml);
        assert_eq!(
            before_paragraphs.len(),
            after_paragraphs.len(),
            "{part}#{para_id} shifted paragraph count"
        );
        let marker = format!("w14:paraId=\"{para_id}\"");
        let target_index = before_paragraphs
            .iter()
            .position(|fragment| fragment.contains(&marker))
            .ok_or_else(|| format!("{part}#{para_id} paragraph missing"))?;
        for (index, (old, new)) in before_paragraphs
            .iter()
            .zip(after_paragraphs.iter())
            .enumerate()
        {
            if index == target_index {
                assert_ne!(old, new, "{part}#{para_id} target paragraph must change");
                let after_spans = scan_paragraphs(&after_xml);
                let target_span = after_spans
                    .get(index)
                    .ok_or_else(|| format!("{part}#{para_id} target span missing"))?;
                let target_text = crate::docx_fidelity::parse_source_paragraph(
                    &after_xml,
                    target_span.start,
                    target_span.end,
                )
                .display_text;
                assert_eq!(
                    target_text, replacement,
                    "{part}#{para_id} new text mismatch"
                );
            } else {
                assert_eq!(
                    old, new,
                    "{part}#{para_id} touched sibling paragraph {index}"
                );
            }
        }
        if part == "word/footer1.xml" {
            let target = &after_paragraphs[target_index];
            assert!(target.contains("<w:rPr><w:b/></w:rPr>"), "bold run kept: {target}");
            assert!(
                target.contains("<w:r><w:rPr><w:i/></w:rPr>"),
                "italic sibling run kept: {target}"
            );
            assert!(
                after_xml.contains("Repeated unchanged footer"),
                "second footer paragraph stayed unchanged"
            );
        }
        if part == "word/header1.xml" {
            assert!(
                after_xml.contains("w:instr=\" PAGE \""),
                "protected field paragraph stayed byte-identical"
            );
        }
    }

    let body_outcome = patch_story_paragraph(
        &original,
        "word/document.xml",
        "BODY_B",
        "Repeated second body",
    )
    .map_err(|error| error.to_string())?;
    let body_patched = body_outcome
        .bytes
        .ok_or_else(|| "BODY_B package missing".to_string())?;
    let body_parts = zip_parts(&body_patched)?;
    let document_after = text_part(&body_parts, "word/document.xml")?;
    assert!(
        document_after.contains(r#"<w:p w14:paraId="BODY_A"><w:r><w:t>Repeated</w:t></w:r></w:p>"#),
        "targeting BODY_B must leave duplicate BODY_A byte-identical"
    );
    Ok(())
}

#[test]
fn story_edit_noop_returns_original_package_bytes() -> Result<(), String> {
    let original = story_package()?;
    let outcome = patch_story_paragraph(
        &original,
        "word/footer1.xml",
        "FOOT_ONCE",
        "Repeated tail",
    )
        .map_err(|error| error.to_string())?;
    assert_eq!(outcome.bytes.as_deref(), Some(original.as_slice()));
    assert_eq!(outcome.report.re_emitted, 0);
    assert_eq!(outcome.report.preserved, 2, "both footer paragraphs preserved");
    Ok(())
}

#[test]
fn story_edit_skips_tracked_change_and_content_control_boundaries()
-> Result<(), String> {
    let document = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:document {NAMESPACES}><w:body>"#,
            r#"<w:p w14:paraId="PLAIN"><w:r><w:t>Plain</w:t></w:r></w:p>"#,
            r#"<w:p w14:paraId="TRACKED"><w:ins w:id="1" w:author="A">"#,
            r#"<w:r><w:t>Tracked</w:t></w:r></w:ins></w:p>"#,
            r#"<w:sdt><w:sdtPr/><w:sdtContent>"#,
            r#"<w:p w14:paraId="CONTROL"><w:r><w:t>Controlled</w:t></w:r></w:p>"#,
            r#"</w:sdtContent></w:sdt>"#,
            r#"</w:body></w:document>"#
        ),
        NAMESPACES = NAMESPACES
    );
    let original = story_package_with_document(&document)?;
    let edited = patch_story_paragraph(&original, "word/document.xml", "PLAIN", "Plain edited")
        .map_err(|error| error.to_string())?;
    let edited_bytes = edited.bytes.ok_or("plain sibling must remain editable")?;
    let edited_parts = zip_parts(&edited_bytes)?;
    let edited_xml = text_part(&edited_parts, "word/document.xml")?;
    assert!(edited_xml.contains("Plain edited"));
    assert!(edited_xml.contains("w:author=\"A\"") && edited_xml.contains("Tracked"));
    assert!(edited_xml.contains("Controlled"));

    for para_id in ["TRACKED", "CONTROL"] {
        let refused = patch_story_paragraph(&original, "word/document.xml", para_id, "Edited")
            .map_err(|error| error.to_string())?;
        assert!(refused.bytes.is_none(), "{para_id} protected markup must not edit");
        assert_eq!(
            refused.report.warning_codes(),
            "docx_preservation_conflict",
            "{para_id} must name the protected boundary refusal"
        );
    }
    Ok(())
}

#[test]
fn story_edit_refuses_ambiguous_id_protected_field_and_invalid_targets() -> Result<(), String> {
    let duplicate_document = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:document {NAMESPACES}><w:body>"#,
            r#"<w:p w14:paraId="DUP"><w:r><w:t>One</w:t></w:r></w:p>"#,
            r#"<w:p w14:paraId="DUP"><w:r><w:t>Two</w:t></w:r></w:p>"#,
            r#"</w:body></w:document>"#
        ),
        NAMESPACES = NAMESPACES
    );
    let duplicate = story_package_with_document(&duplicate_document)?;
    let ambiguous = patch_story_paragraph(&duplicate, "word/document.xml", "DUP", "Edited")
        .expect_err("a reused paraId must be refused as ambiguous");
    assert!(
        matches!(
            ambiguous,
            StoryPatchError::Story(StoryMapError::AmbiguousParagraphId(_))
        ),
        "unexpected ambiguous result: {ambiguous:?}"
    );

    let original = story_package()?;
    let protected = patch_story_paragraph(
        &original,
        "word/header1.xml",
        "HDR_FIELD",
        "Edited field",
    )
    .map_err(|error| error.to_string())?;
    assert!(protected.bytes.is_none(), "protected field paragraph must be refused");
    assert_eq!(
        protected.report.warning_codes(),
        "docx_preservation_conflict",
        "protected story paragraph names its typed refusal"
    );

    let missing_part = patch_story_paragraph(&original, "word/missing.xml", "ANY", "Edited")
        .expect_err("an unknown story part must not resolve");
    assert!(
        matches!(
            missing_part,
            StoryPatchError::Story(StoryMapError::UnresolvableStory(_))
        ),
        "unexpected missing-part result: {missing_part:?}"
    );
    let missing_id = patch_story_paragraph(&original, "word/footer1.xml", "NOPE", "Edited")
        .expect_err("an unknown paragraph id must not resolve");
    assert!(
        matches!(
            missing_id,
            StoryPatchError::Story(StoryMapError::UnresolvableStory(_))
        ),
        "unexpected missing-id result: {missing_id:?}"
    );
    let multi_line = patch_story_paragraph(
        &original,
        "word/footer1.xml",
        "FOOT_ONCE",
        "two\nlines",
    )
    .expect_err("multi-line plain text must be rejected");
    assert!(
        matches!(multi_line, StoryPatchError::UnsupportedTarget(_)),
        "unexpected multi-line result: {multi_line:?}"
    );
    let huge = "x".repeat(botooxml::bridge::MAX_DOCUMENT_BYTES + 1);
    let oversized = patch_story_paragraph(&original, "word/footer1.xml", "FOOT_ONCE", &huge)
        .expect("oversized replacement becomes a typed refusal");
    assert!(oversized.bytes.is_none());
    assert!(
        matches!(
            oversized.report.warnings.first(),
            Some(DocxPatchWarning::PreservationConflict { .. })
        ),
        "unexpected oversized result: {:?}",
        oversized.report
    );
    Ok(())
}
