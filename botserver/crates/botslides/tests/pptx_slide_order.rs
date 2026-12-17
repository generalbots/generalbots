//! #4250 — fixture-level parser and runtime open/edit/save regressions.
//!
//! The 11-slide nutrition deck and a deterministic 28-slide deck are opened,
//! edited, saved, reopened and saved again under legal XML whitespace, tabs,
//! single-quote, multiline Relationship and namespace-alias variants. The
//! manifest order, persistent IDs, target parts and slide hashes must be
//! identical, and only the intended slide part may change.

use std::path::PathBuf;

use botslides::ooxml::load_pptx_preserving;
use botslides::pptx::{load_pptx, model_slides, preserve_pptx, PreservedPptx, SourceTexts};

#[path = "pptx_slide_order_support/mod.rs"]
mod support;

use support::{
    exercise_open_edit_save, hash_bytes, manifest_variants, part_bytes, remove_part,
    replace_part, sha256_hex, write_parts,
};

const FIXTURE_SHA256: &str = "c93cbd2f6e7d9bb98350ba26c9af23a1674f33908316f33d0cff1c25ae4eeeb0";

fn fixture() -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../bottest/tests/fixtures/office-fidelity/Rice_and_Beans_Nutrition.pptx");
    std::fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

#[test]
fn every_manifest_variant_keeps_eleven_slides_and_only_the_edit_changes() {
    let original = fixture();
    assert_eq!(sha256_hex(&original), FIXTURE_SHA256, "fixture identity");
    let expected_parts: Vec<String> = (1..=11)
        .map(|number| format!("ppt/slides/slide{number}.xml"))
        .collect();
    let expected_ids: Vec<String> = (0..11)
        .map(|index| format!("pptx:{}:ppt/slides/slide{}.xml", 256 + index, index + 1))
        .collect();
    let baseline_hashes: Vec<u64> = expected_parts
        .iter()
        .map(|part| hash_bytes(&part_bytes(&original, part)))
        .collect();

    for (label, variant) in manifest_variants(&original) {
        exercise_open_edit_save(
            label,
            &variant,
            &expected_ids,
            &expected_parts,
            &baseline_hashes,
            1,
            "WHY THIS PLATE",
            "Renamed second visible slide 4250",
        );
    }
}

fn slide_xml(text: &str) -> String {
    format!(
        "<p:sld xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
         xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\
         <p:cSld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Title 1\"/>\
         <p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr>\
         <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"5080000\" cy=\"1270000\"/></a:xfrm>\
         <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr>\
         <p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody>\
         </p:sp></p:spTree></p:cSld></p:sld>"
    )
}

fn twenty_eight_slide_package() -> (Vec<u8>, Vec<String>, Vec<String>) {
    // Display order deliberately disagrees with slide file numbers.
    let display: Vec<(u32, usize)> = (0..28)
        .map(|index| (256 + index as u32, 28 - index))
        .collect();
    let slide_ids: String = display
        .iter()
        .enumerate()
        .map(|(index, (id, _))| format!("<p:sldId id=\"{id}\" r:id=\"rId{}\"/>", index + 1))
        .collect();
    let presentation = format!(
        "<p:presentation xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
         xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\
         <p:sldIdLst>{slide_ids}</p:sldIdLst>\
         <p:sldSz cx=\"12192000\" cy=\"6858000\"/><p:notesSz cx=\"6858000\" cy=\"12192000\"/>\
         </p:presentation>"
    );
    let relationships: String = display
        .iter()
        .enumerate()
        .map(|(index, (_, number))| {
            format!(
                "<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide{number}.xml\"/>",
                index + 1
            )
        })
        .collect();
    let rels = format!(
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{relationships}</Relationships>"
    );
    let overrides: String = (1..=28)
        .map(|number| {
            format!(
                "<Override PartName=\"/ppt/slides/slide{number}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>"
            )
        })
        .collect();
    let content_types = format!(
        "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/>{overrides}</Types>"
    );
    let mut entries = vec![
        ("[Content_Types].xml".to_string(), content_types.into_bytes()),
        (
            "_rels/.rels".to_string(),
            "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
             <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"ppt/presentation.xml\"/>\
             </Relationships>"
                .as_bytes()
                .to_vec(),
        ),
        (
            "ppt/presentation.xml".to_string(),
            presentation.into_bytes(),
        ),
        (
            "ppt/_rels/presentation.xml.rels".to_string(),
            rels.into_bytes(),
        ),
    ];
    for number in 1..=28 {
        entries.push((
            format!("ppt/slides/slide{number}.xml"),
            slide_xml(&format!("Slide {number} marker")).into_bytes(),
        ));
    }
    let mut expected_ids = Vec::new();
    let mut expected_parts = Vec::new();
    for (id, number) in &display {
        let part = format!("ppt/slides/slide{number}.xml");
        expected_ids.push(format!("pptx:{id}:{part}"));
        expected_parts.push(part);
    }
    (write_parts(&entries), expected_ids, expected_parts)
}

#[test]
fn twenty_eight_slides_survive_every_variant_and_edit() {
    let (original, expected_ids, expected_parts) = twenty_eight_slide_package();
    assert_eq!(expected_ids.len(), 28);
    let baseline_hashes: Vec<u64> = expected_parts
        .iter()
        .map(|part| hash_bytes(&part_bytes(&original, part)))
        .collect();
    for (label, variant) in manifest_variants(&original) {
        exercise_open_edit_save(
            label,
            &variant,
            &expected_ids,
            &expected_parts,
            &baseline_hashes,
            1,
            "Slide 27 marker",
            "Edited second visible slide 4250",
        );
    }
}

#[test]
fn partial_resolution_fails_while_a_missing_manifest_falls_back_to_file_names() {
    let original = fixture();
    let removed_relationship = "<Relationship Id=\"rId10\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide4.xml\"/>";
    assert!(String::from_utf8_lossy(&part_bytes(&original, "ppt/_rels/presentation.xml.rels"))
        .contains(removed_relationship));
    let partial = replace_part(
        &original,
        "ppt/_rels/presentation.xml.rels",
        |rels| rels.replace(removed_relationship, ""),
    );
    match load_pptx_preserving(&partial) {
        Err(error) => {
            assert!(error.contains("rId10"), "bad relationship is named: {error}");
            assert!(
                error.contains("missing presentation relationship"),
                "partial resolution is not a shorter deck: {error}"
            );
        }
        Ok(_) => panic!("partial manifest must fail preserving parse"),
    }
    let import_error = load_pptx(&partial).expect_err("partial import must fail");
    assert!(import_error.contains("rId10"), "bad relationship is named: {import_error}");
    assert!(
        import_error.contains("missing presentation relationship"),
        "partial resolution is not a shorter deck: {import_error}"
    );

    let missing_list = replace_part(&original, "ppt/presentation.xml", |xml| {
        let start = xml.find("<p:sldIdLst>").expect("slide list start");
        let end = xml.find("</p:sldIdLst>").expect("slide list end") + "</p:sldIdLst>".len();
        format!("{}{}", &xml[..start], &xml[end..])
    });
    let fallback_parts: Vec<String> = (1..=11)
        .map(|number| format!("ppt/slides/slide{number}.xml"))
        .collect();
    let fallback_ids: Vec<String> = fallback_parts
        .iter()
        .map(|part| format!("pptx:part:{part}"))
        .collect();
    let source = SourceTexts::of(
        &load_pptx_preserving(&missing_list).expect("missing slide list falls back to file names"),
    );
    assert_eq!(source.parts, fallback_parts);
    assert_eq!(
        source.slides.iter().map(|slide| slide.source_id.clone()).collect::<Vec<_>>(),
        fallback_ids
    );
    let imported = load_pptx(&missing_list).expect("fallback deck imports");
    assert_eq!(
        imported.slides.iter().map(|slide| slide.id.clone()).collect::<Vec<_>>(),
        fallback_ids
    );
    match preserve_pptx(&missing_list, &source, &model_slides(&imported))
        .expect("fallback no-edit save")
    {
        PreservedPptx::Unchanged(bytes, report) => {
            assert_eq!(bytes, missing_list);
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        }
        other => panic!("fallback no-edit save must be unchanged, got {other:?}"),
    }

    let no_presentation = remove_part(&original, "ppt/presentation.xml");
    let fallback_source = SourceTexts::of(
        &load_pptx_preserving(&no_presentation).expect("missing presentation.xml falls back"),
    );
    assert_eq!(fallback_source.parts, fallback_parts);
    assert_eq!(fallback_source.slides.len(), 11);
    assert!(fallback_source
        .slides
        .iter()
        .all(|slide| slide.source_id.starts_with("pptx:part:")));
}
