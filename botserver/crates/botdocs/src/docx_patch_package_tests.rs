//! #4248 — package-level DOCX fidelity tests on the pinned FIN-204 and
//! resume fixtures plus a synthetic package: no-op bytes, formatting-only
//! edits, significant spaces, untouched package parts and mixed-run neighbors.

use super::*;
use crate::docx_fidelity::parse_source_paragraph;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const NAMESPACES: &str = concat!(
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
    r#"xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" "#,
    r#"xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" "#,
    r#"xmlns:v="urn:schemas-microsoft-com:vml""#
);

fn paragraph_fragments(xml: &str) -> Vec<String> {
    scan_paragraphs(xml)
        .iter()
        .map(|span| xml[span.start..span.end].to_string())
        .collect()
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

fn assert_only_document_changed(original: &[u8], patched: &[u8]) -> Result<(), String> {
    assert_ne!(patched, original, "the edit must produce new package bytes");
    let before = zip_parts(original)?;
    let after = zip_parts(patched)?;
    let before_names: Vec<&String> = before.keys().collect();
    let after_names: Vec<&String> = after.keys().collect();
    assert_eq!(before_names, after_names, "the package part list must not change");
    for (name, content) in &before {
        if name == DOCUMENT_PART {
            assert_ne!(
                before.get(name),
                after.get(name),
                "word/document.xml must carry the edit"
            );
            continue;
        }
        assert_eq!(
            after.get(name),
            Some(content),
            "non-document part {name} must stay byte-identical"
        );
    }
    Ok(())
}

fn fixture_bytes(name: &str) -> Result<Vec<u8>, String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../bottest/tests/fixtures/office-fidelity")
        .join(name);
    std::fs::read(&path).map_err(|error| format!("read {}: {error}", path.display()))
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[test]
fn fin204_noop_and_edits_preserve_package_and_other_paragraphs() -> Result<(), String> {
    let original = fixture_bytes("FIN-204_Fee_review.docx")?;
    assert_eq!(
        sha256_hex(&original),
        "9c3fe74a88f3e699e087ff08958c0099f7eee7b232e41a972d9f9052694190fa",
        "FIN-204 fixture must match the pinned sample"
    );
    let imported =
        crate::ooxml::load_docx_preserving(&original).map_err(|error| format!("open FIN-204: {error}"))?;
    let html = imported.html;
    assert!(
        html.contains("<h1><strong>Fee review</strong></h1>"),
        "FIN-204 title import changed: {html}"
    );
    let model = crate::storage_core::html_to_paragraphs(&html);

    let no_op = patch_docx_with_content(&original, &model, &html)
        .map_err(|error| error.code().to_string())?;
    assert_eq!(
        no_op.bytes.as_deref(),
        Some(original.as_slice()),
        "a no-op save must return the original package bytes"
    );
    assert_eq!(no_op.report.warnings, Vec::new());
    assert_eq!(no_op.report.re_emitted, 0);
    assert_eq!(no_op.report.preserved, model.len());

    let before_xml = crate::ooxml::main_document_xml(&original)
        .map_err(|error| format!("original document part: {error}"))?;
    let before_fragments = paragraph_fragments(&before_xml);

    let title = "<h1><strong>Fee review</strong></h1>";
    for (label, replacement, expected_xml, expected_text, underline) in [
        (
            "underline",
            "<h1><strong><u>Fee review</u></strong></h1>",
            concat!(
                r#"<w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Calibri"/><w:b/><w:color w:val="000000"/><w:sz w:val="48"/><w:u w:val="single"/><w:lang w:val="en"/></w:rPr>"#,
                r#"<w:t>Fee review</w:t>"#
            ),
            "Fee review",
            true,
        ),
        (
            "double space",
            "<h1><strong>Fee  review</strong></h1>",
            concat!(
                r#"<w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Calibri"/><w:b/><w:color w:val="000000"/><w:sz w:val="48"/><w:lang w:val="en"/></w:rPr>"#,
                r#"<w:t xml:space="preserve">Fee  review</w:t>"#
            ),
            "Fee  review",
            false,
        ),
    ] {
        let edited_html = html.replacen(title, replacement, 1);
        assert_ne!(edited_html, html, "title edit {label} must apply");
        let edited_model = crate::storage_core::html_to_paragraphs(&edited_html);
        assert_eq!(edited_model.len(), model.len(), "plain model stays aligned for {label}");
        assert_eq!(edited_model[0], expected_text, "plain model text for {label}");
        assert_eq!(
            &edited_model[1..],
            &model[1..],
            "plain model keeps other paragraphs aligned for {label}"
        );
        let outcome = patch_docx_with_content(&original, &edited_model, &edited_html)
            .map_err(|error| format!("{label}: {}", error.code()))?;
        let patched = outcome.bytes.ok_or_else(|| {
            format!("{label} refused: {}", outcome.report.warning_codes())
        })?;
        assert_eq!(outcome.report.warnings, Vec::new(), "{label} warnings");
        assert_eq!(outcome.report.re_emitted, 1, "{label} edit count");
        assert_eq!(outcome.report.preserved, model.len() - 1, "{label} preserved count");
        assert_only_document_changed(&original, &patched)?;
        crate::docx_fidelity::validate_package_fidelity(&original, &patched)
            .map_err(|errors| format!("{label} package fidelity: {}", errors.join("; ")))?;

        let after_xml = crate::ooxml::main_document_xml(&patched)
            .map_err(|error| format!("{label} document part: {error}"))?;
        assert!(after_xml.contains(expected_xml), "{label} XML mismatch: {after_xml}");
        assert!(
            after_xml.contains(r#"<w:pPr><w:pStyle w:val="Title"/><w:spacing w:before="160" w:after="260" w:line="274" w:lineRule="auto"/></w:pPr>"#),
            "{label} paragraph style/spacing lost"
        );
        let after_fragments = paragraph_fragments(&after_xml);
        assert_eq!(after_fragments.len(), before_fragments.len(), "{label} paragraph count");
        assert_ne!(after_fragments[0], before_fragments[0], "{label} title must change");
        for index in 1..before_fragments.len() {
            assert_eq!(
                after_fragments[index], before_fragments[index],
                "{label} touched paragraph {index}"
            );
        }
        let spans = scan_paragraphs(&after_xml);
        let first = spans.first().ok_or("title span")?;
        let source = parse_source_paragraph(&after_xml, first.start, first.end);
        assert_eq!(source.display_text, expected_text, "{label} exact text");
        assert!(
            source
                .styles
                .iter()
                .all(|style| style.bold && style.underline == underline && !style.italic),
            "{label} effective title styles: {:?}",
            source.styles
        );
    }
    Ok(())
}

#[test]
fn package_edit_leaves_media_relationships_header_footer_and_numbering_unchanged() -> Result<(), String> {
    let body = concat!(
        r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr>"#,
        r#"<w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:b/><w:sz w:val="32"/><w:lang w:val="en-US"/></w:rPr>"#,
        r#"<w:t>Fee review</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t xml:space="preserve">Adjacent run </w:t></w:r>"#,
        r#"<w:r><w:rPr><w:i/></w:rPr><w:t>stays</w:t></w:r></w:p>"#,
        r#"<w:sectPr><w:headerReference w:type="default" r:id="rId9"/>"#,
        r#"<w:footerReference w:type="default" r:id="rId10"/>"#,
        r#"<w:pgSz w:w="11906" w:h="16838"/></w:sectPr>"#
    );
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {NAMESPACES}><w:body>{body}</w:body></w:document>"#
    );
    let rels = concat!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/>"#,
        r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/>"#,
        r#"<Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.png"/>"#,
        r#"<Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>"#,
        r#"<Relationship Id="rId10" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>"#,
        r#"</Relationships>"#
    );
    let header = r#"<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:r><w:t>FIN-204 Fee review</w:t></w:r></w:p></w:hdr>"#;
    let footer = r#"<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:r><w:t>Footer 1</w:t></w:r></w:p></w:ftr>"#;
    let styles = r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#;
    let numbering = concat!(
        r#"<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/></w:lvl></w:abstractNum>"#,
        r#"<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#
    );
    let settings = r#"<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:evenAndOddHeaders/></w:settings>"#;
    let media: &[u8] = b"\x89PNG\r\n\x1a\nsynthetic-media-bytes";
    let content_types: &[u8] =
        br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>"#;
    let root_rels: &[u8] = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let original = build_package(&[
        ("[Content_Types].xml", content_types),
        ("_rels/.rels", root_rels),
        (DOCUMENT_PART, xml.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
        ("word/styles.xml", styles.as_bytes()),
        ("word/numbering.xml", numbering.as_bytes()),
        ("word/settings.xml", settings.as_bytes()),
        ("word/header1.xml", header.as_bytes()),
        ("word/footer1.xml", footer.as_bytes()),
        ("word/media/image1.png", media),
    ])?;

    let html = "<p><strong><u>Fee</u> review</strong></p><p>Adjacent run <em>stays</em></p>";
    let model = crate::storage_core::html_to_paragraphs(html);
    let outcome = patch_docx_with_content(&original, &model, html)
        .map_err(|error| error.code().to_string())?;
    let patched = outcome
        .bytes
        .ok_or_else(|| format!("synthetic package edit refused: {}", outcome.report.warning_codes()))?;
    assert_eq!(outcome.report.warnings, Vec::new());
    assert_eq!(outcome.report.re_emitted, 1);
    assert_eq!(outcome.report.preserved, 1);
    assert_only_document_changed(&original, &patched)?;
    let parts = zip_parts(&patched)?;
    assert_eq!(
        parts.get("word/media/image1.png").map(|bytes| bytes.as_slice()),
        Some(media)
    );

    let xml_after = crate::ooxml::main_document_xml(&patched)
        .map_err(|error| format!("document part: {error}"))?;
    let before = paragraph_fragments(&xml);
    let after = paragraph_fragments(&xml_after);
    assert_eq!(after.len(), before.len());
    assert_eq!(after[1], before[1], "adjacent paragraph and its italic run must stay byte-identical");
    assert_eq!(after[0].matches("<w:u ").count(), 1, "only Fee is underlined: {}", after[0]);
    assert!(
        after[0].contains(r#"<w:t xml:space="preserve"> review</w:t>"#),
        "space before review must be preserved: {}",
        after[0]
    );
    Ok(())
}

#[test]
fn mixed_run_resume_noop_keeps_bytes_and_partial_underline_keeps_neighbor_runs() -> Result<(), String> {
    let original = fixture_bytes("Alex_Rivera_Resume_Futuristic.docx")?;
    assert_eq!(
        sha256_hex(&original),
        "6c4bd777d19cad248c570ecbcca3e18159ba7665aff13379ea3297657c43310d",
        "resume fixture must match the pinned sample"
    );
    let imported = crate::ooxml::load_docx_preserving(&original)
        .map_err(|error| format!("open resume: {error}"))?;
    let html = imported.html;
    let model = crate::storage_core::html_to_paragraphs(&html);

    let no_op = patch_docx_with_content(&original, &model, &html)
        .map_err(|error| error.code().to_string())?;
    assert_eq!(no_op.bytes.as_deref(), Some(original.as_slice()), "resume no-op must keep bytes");
    assert_eq!(no_op.report.warnings, Vec::new());
    assert_eq!(no_op.report.re_emitted, 0);

    let needle = "HUMAN-MACHINE INTERFACES";
    assert_eq!(html.matches(needle).count(), 1, "mixed-run title expected once in body");
    let edited_html = html.replacen(
        needle,
        "<u>HUMAN-MACHINE</u> INTERFACES",
        1,
    );
    let edited_model = crate::storage_core::html_to_paragraphs(&edited_html);
    assert_eq!(edited_model, model);
    let outcome = patch_docx_with_content(&original, &edited_model, &edited_html)
        .map_err(|error| error.code().to_string())?;
    let patched = outcome
        .bytes
        .ok_or_else(|| format!("mixed-run underline refused: {}", outcome.report.warning_codes()))?;
    assert_eq!(outcome.report.warnings, Vec::new());
    assert_eq!(outcome.report.re_emitted, 1);
    assert_eq!(outcome.report.preserved, model.len() - 1);
    assert_only_document_changed(&original, &patched)?;

    let before_xml = crate::ooxml::main_document_xml(&original)
        .map_err(|error| format!("original resume part: {error}"))?;
    let after_xml = crate::ooxml::main_document_xml(&patched)
        .map_err(|error| format!("patched resume part: {error}"))?;
    let before = paragraph_fragments(&before_xml);
    let after = paragraph_fragments(&after_xml);
    let target = before
        .iter()
        .position(|fragment| fragment.contains(needle))
        .ok_or("mixed-run paragraph missing")?;
    for (index, (old, new)) in before.iter().zip(after.iter()).enumerate() {
        if index == target {
            assert_ne!(old, new, "target paragraph must change");
            continue;
        }
        assert_eq!(old, new, "paragraph {index} must stay byte-identical");
    }
    let changed = after.get(target).ok_or("changed paragraph")?;
    assert!(
        changed.contains(r#"<w:t xml:space="preserve">   /   </w:t>"#),
        "the spaced separator run must stay untouched: {changed}"
    );
    assert!(changed.contains("<w:t>AI SYSTEMS ARCHITECT</w:t>"), "neighbor run lost");
    assert!(
        changed.contains(r#"<w:t xml:space="preserve"> INTERFACES</w:t>"#),
        "the unselected part of the split run must keep its leading space: {changed}"
    );
    assert_eq!(changed.matches("<w:u ").count(), 1, "only HUMAN-MACHINE underlined: {changed}");
    Ok(())
}

#[test]
fn anchored_body_edit_round_trip() -> Result<(), String> {
    let original = fixture_bytes("FIN-204_Fee_review.docx")?;
    let mut parts = zip_parts(&original)?;
    let first = r#"<w:p w14:paraId="00000014"><w:r><w:rPr><w:b/></w:rPr><w:t>Total</w:t></w:r></w:p>"#;
    let second = r#"<w:p w14:paraId="0000001E"><w:r><w:rPr><w:i/></w:rPr><w:t>Total</w:t></w:r></w:p>"#;
    let xml = format!(r#"<w:document {NAMESPACES} xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml"><w:body><w:p w14:paraId="0000000A"><w:r><w:t>Intro</w:t></w:r></w:p>{first}{second}<w:p w14:paraId="00000028"><w:r><w:t>End</w:t></w:r></w:p><w:sectPr/></w:body></w:document>"#);
    parts.insert(DOCUMENT_PART.into(), xml.as_bytes().to_vec());
    let entries = parts.iter().map(|(k,v)| (k.as_str(),v.as_slice())).collect::<Vec<_>>();
    let source = build_package(&entries)?;
    let html = crate::ooxml::load_docx_preserving(&source)?.html;
    let rev = sha256_hex(xml.as_bytes());
    let mut blocks = html.split_inclusive("</p>").collect::<Vec<_>>();
    assert_eq!(blocks.len(), 4);
    let insert = format!(r#"<p data-gb-edit="insert:{rev}:0000001e">A &amp; B</p>"#);
    blocks.insert(3, &insert);
    let inserted = blocks.concat();
    blocks.remove(3);
    blocks.remove(1);
    let deleted = blocks.concat().replacen("<p ", &format!(r#"<p data-gb-edit="delete:{rev}:00000014" "#), 1);
    for (draft, expected) in [
        (&inserted, xml.replace(second, &format!(r#"{second}<w:p><w:r><w:t xml:space="preserve">A &amp; B</w:t></w:r></w:p>"#))),
        (&deleted, xml.replace(first, "")),
    ] {
        let model = crate::storage_core::html_to_paragraphs(draft);
        let result = patch_docx_with_content(&source, &model, draft).map_err(|e| e.code().to_string())?;
        let saved = result.bytes.ok_or_else(||format!("{:?}",result.report.warnings))?;
        assert_only_document_changed(&source, &saved)?;
        assert_eq!(crate::ooxml::main_document_xml(&saved)?, expected);
        let reopened = crate::ooxml::load_docx_preserving(&saved)?;
        assert_eq!(crate::storage_core::html_to_paragraphs(&reopened.html), model);
        assert!(patch_document_xml(&xml, &model).0.is_none());
        assert!(patch_document_xml_with_content(&xml, &model, Some(&draft.replace(&rev,"stale"))).0.is_none());
    }
    for bad in [
        xml.replace("00000014", "0000001E"),
        xml.replace(second, &format!("<w:tbl><w:tr><w:tc>{second}</w:tc></w:tr></w:tbl>")),
        xml.replace("<w:rPr><w:i/>", "<w:rPr><w:sectPr/><w:i/>"),
        xml.replace("<w:r><w:rPr><w:i/>", "<w:pPr><w:sectPr/></w:pPr><w:r><w:rPr><w:i/>"),
    ] {
        let draft=inserted.replace(&rev,&sha256_hex(bad.as_bytes()));
        let model=crate::storage_core::html_to_paragraphs(&draft);
        assert!(patch_document_xml_with_content(&bad,&model,Some(&draft)).0.is_none());
    }
    Ok(())
}
