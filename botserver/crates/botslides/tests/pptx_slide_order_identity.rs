//! #4250 — persistent identities across reorder/hide/notes/hyperlinks and the
//! runtime negative copies that must block an authoritative write-back.

use std::path::PathBuf;

use botslides::ooxml::load_pptx_preserving;
use botslides::pptx::{
    export_pptx_with_original, load_pptx, model_slides, preserve_pptx, PreservedPptx,
    SourceTexts,
};

#[path = "pptx_slide_order_support/package.rs"]
mod support;

use support::{
    changed_parts, part_bytes, part_text, remove_part, replace_part, write_parts,
};

fn fixture() -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../bottest/tests/fixtures/office-fidelity/Rice_and_Beans_Nutrition.pptx");
    std::fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn rich_slide(text: &str, hidden: bool, with_link: bool) -> String {
    let show = if hidden { " show=\"0\"" } else { "" };
    let link = if with_link {
        "<p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Link 1\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr>\
         <p:spPr><a:xfrm><a:off x=\"0\" y=\"1270000\"/><a:ext cx=\"5080000\" cy=\"635000\"/></a:xfrm>\
         <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr>\
         <p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang=\"en-US\">\
         <a:hlinkClick r:id=\"rIdLink\"/></a:rPr><a:t>Reference link</a:t></a:r></a:p></p:txBody></p:sp>"
    } else {
        ""
    };
    format!(
        "<p:sld xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
         xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"{show}>\
         <p:cSld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Title 1\"/>\
         <p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr>\
         <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"5080000\" cy=\"1270000\"/></a:xfrm>\
         <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr>\
         <p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody>\
         </p:sp>{link}</p:spTree></p:cSld></p:sld>"
    )
}

fn notes_xml(text: &str) -> String {
    format!(
        "<p:notes xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
         xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\
         <p:cSld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Notes\"/>\
         <p:nvPr><p:ph type=\"body\"/></p:nvPr></p:nvSpPr>\
         <p:spPr><a:xfrm><a:off x=\"685800\" y=\"685800\"/>\
         <a:ext cx=\"10820400\" cy=\"5486400\"/></a:xfrm></p:spPr>\
         <p:txBody><a:bodyPr/><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody>\
         </p:sp></p:spTree></p:cSld></p:notes>"
    )
}

fn rich_deck() -> Vec<u8> {
    let presentation = concat!(
        "<p:presentation xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" ",
        "xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" ",
        "xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">",
        "<p:sldIdLst>",
        "<p:sldId id=\"256\" r:id=\"rId3\"/>",
        "<p:sldId id=\"257\" r:id=\"rId1\"/>",
        "<p:sldId id=\"258\" r:id=\"rId2\"/>",
        "</p:sldIdLst>",
        "<p:sldSz cx=\"12192000\" cy=\"6858000\"/>",
        "<p:notesSz cx=\"6858000\" cy=\"12192000\"/>",
        "<p:custShowLst><p:custShow name=\"Focus\" id=\"0\"><p:sldLst>",
        "<p:sld r:id=\"rId3\"/><p:sld r:id=\"rId1\"/>",
        "</p:sldLst></p:custShow></p:custShowLst>",
        "<p:extLst><p:ext uri=\"{521415D9-36F7-43E2-AB2F-B90AF26B5E84}\">",
        "<p14:sectionLst xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\">",
        "<p14:section name=\"Main\" id=\"{00000000-0000-0000-0000-000000000001}\">",
        "<p14:sldIdLst><p14:sldId id=\"256\"/><p14:sldId id=\"257\"/>",
        "<p14:sldId id=\"258\"/></p14:sldIdLst>",
        "</p14:section></p14:sectionLst></p:ext></p:extLst>",
        "</p:presentation>"
    );
    let rels = concat!(
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
        "<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide1.xml\"/>",
        "<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide2.xml\"/>",
        "<Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide3.xml\"/>",
        "</Relationships>"
    );
    let slide3_rels = concat!(
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
        "<Relationship Id=\"rIdNotes\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide\" Target=\"../notesSlides/notesSlide1.xml\"/>",
        "<Relationship Id=\"rIdLink\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"https://example.invalid/ref\" TargetMode=\"External\"/>",
        "</Relationships>"
    );
    let types = concat!(
        "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">",
        "<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>",
        "<Default Extension=\"xml\" ContentType=\"application/xml\"/>",
        "<Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/>",
        "<Override PartName=\"/ppt/slides/slide1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>",
        "<Override PartName=\"/ppt/slides/slide2.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>",
        "<Override PartName=\"/ppt/slides/slide3.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>",
        "<Override PartName=\"/ppt/notesSlides/notesSlide1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml\"/>",
        "</Types>"
    );
    let entries = vec![
        ("[Content_Types].xml".to_string(), types.as_bytes().to_vec()),
        (
            "ppt/presentation.xml".to_string(),
            presentation.as_bytes().to_vec(),
        ),
        (
            "ppt/_rels/presentation.xml.rels".to_string(),
            rels.as_bytes().to_vec(),
        ),
        (
            "ppt/slides/slide1.xml".to_string(),
            rich_slide("Second visible token", false, false).into_bytes(),
        ),
        (
            "ppt/slides/slide2.xml".to_string(),
            rich_slide("Hidden slide token", true, false).into_bytes(),
        ),
        (
            "ppt/slides/slide3.xml".to_string(),
            rich_slide("First visible token", false, true).into_bytes(),
        ),
        (
            "ppt/slides/_rels/slide3.xml.rels".to_string(),
            slide3_rels.as_bytes().to_vec(),
        ),
        (
            "ppt/notesSlides/notesSlide1.xml".to_string(),
            notes_xml("Notes for first visible").into_bytes(),
        ),
    ];
    write_parts(&entries)
}

fn slice_between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let from = text.find(start).expect("slice start");
    let to = text.find(end).expect("slice end") + end.len();
    &text[from..to]
}

#[test]
fn hidden_notes_hyperlinks_sections_and_custom_shows_survive_persistent_edits() {
    let deck = rich_deck();
    let expected_ids = vec![
        "pptx:256:ppt/slides/slide3.xml",
        "pptx:257:ppt/slides/slide1.xml",
        "pptx:258:ppt/slides/slide2.xml",
    ];
    let expected_parts: Vec<String> = [
        "ppt/slides/slide3.xml",
        "ppt/slides/slide1.xml",
        "ppt/slides/slide2.xml",
    ]
    .into_iter()
    .map(|part| part.to_string())
    .collect();
    let baseline_presentation = part_text(&deck, "ppt/presentation.xml");
    let baseline_rels = part_bytes(&deck, "ppt/_rels/presentation.xml.rels");
    let baseline_notes = part_bytes(&deck, "ppt/notesSlides/notesSlide1.xml");
    let baseline_link_rels = part_bytes(&deck, "ppt/slides/_rels/slide3.xml.rels");
    let baseline_hidden = part_bytes(&deck, "ppt/slides/slide2.xml");
    let baseline_first = part_bytes(&deck, "ppt/slides/slide3.xml");
    let baseline_custom_show = slice_between(
        &baseline_presentation,
        "<p:custShowLst>",
        "</p:custShowLst>",
    )
    .to_string();
    let baseline_sections = slice_between(
        &baseline_presentation,
        "<p14:sectionLst",
        "</p14:sectionLst>",
    )
    .to_string();

    let source = SourceTexts::of(&load_pptx_preserving(&deck).expect("rich deck opens"));
    assert_eq!(
        source.slides.iter().map(|slide| slide.source_id.as_str()).collect::<Vec<_>>(),
        expected_ids
    );
    assert_eq!(source.parts, expected_parts);
    let imported = load_pptx(&deck).expect("rich deck imports");
    let model = model_slides(&imported);
    assert_eq!(model[0].notes, vec!["Notes for first visible".to_string()]);
    assert!(part_text(&deck, "ppt/slides/slide3.xml").contains("<a:hlinkClick r:id=\"rIdLink\"/>"));
    assert!(part_text(&deck, "ppt/slides/slide2.xml").contains("show=\"0\""));

    // Edit a token on the second visible slide (index 1 = persistent 257 /
    // slide1.xml), never the hidden slide or the file-number neighbour.
    let mut edited = model.clone();
    let paragraph = edited[1]
        .shapes
        .iter_mut()
        .flat_map(|shape| shape.paragraphs.iter_mut())
        .find(|text| text.as_str() == "Second visible token")
        .expect("second visible slide token");
    *paragraph = "Edited second visible 4250".to_string();
    let patched = match preserve_pptx(&deck, &source, &edited).expect("edit save") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            bytes
        }
        other => panic!("text edit must patch, got {other:?}"),
    };
    assert_eq!(changed_parts(&deck, &patched), vec![expected_parts[1].to_string()]);
    assert!(part_text(&patched, "ppt/slides/slide1.xml").contains("Edited second visible 4250"));
    assert_eq!(part_text(&patched, "ppt/presentation.xml"), baseline_presentation);
    assert_eq!(part_bytes(&patched, "ppt/_rels/presentation.xml.rels"), baseline_rels);
    assert_eq!(part_bytes(&patched, "ppt/notesSlides/notesSlide1.xml"), baseline_notes);
    assert_eq!(part_bytes(&patched, "ppt/slides/_rels/slide3.xml.rels"), baseline_link_rels);
    assert_eq!(part_bytes(&patched, "ppt/slides/slide2.xml"), baseline_hidden);
    assert_eq!(part_bytes(&patched, "ppt/slides/slide3.xml"), baseline_first);
    assert!(part_text(&patched, "ppt/slides/slide2.xml").contains("show=\"0\""));
    let after_edit_presentation = part_text(&patched, "ppt/presentation.xml");
    assert_eq!(
        slice_between(&after_edit_presentation, "<p:custShowLst>", "</p:custShowLst>"),
        baseline_custom_show
    );
    assert_eq!(
        slice_between(&after_edit_presentation, "<p14:sectionLst", "</p14:sectionLst>"),
        baseline_sections
    );

    // Cold reopen keeps persistent identities; reorder by identity, not index.
    let reopened_source = SourceTexts::of(&load_pptx_preserving(&patched).expect("reopen edit"));
    assert_eq!(
        reopened_source.slides.iter().map(|slide| slide.source_id.as_str()).collect::<Vec<_>>(),
        expected_ids
    );
    let reopened_import = load_pptx(&patched).expect("reopen import");
    let mut reordered = model_slides(&reopened_import);
    reordered.swap(0, 1);
    assert_eq!(
        reordered.iter().map(|slide| slide.source_id.as_deref().unwrap_or("")).collect::<Vec<_>>(),
        vec![expected_ids[1], expected_ids[0], expected_ids[2]]
    );
    let reordered_pkg = match preserve_pptx(&patched, &reopened_source, &reordered)
        .expect("reorder save")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            bytes
        }
        other => panic!("reorder must patch the manifest, got {other:?}"),
    };
    assert_eq!(
        changed_parts(&patched, &reordered_pkg),
        vec!["ppt/presentation.xml".to_string()]
    );
    let reordered_xml = part_text(&reordered_pkg, "ppt/presentation.xml");
    let id257 = reordered_xml.find("<p:sldId id=\"257\"").expect("id257 kept");
    let id256 = reordered_xml.find("<p:sldId id=\"256\"").expect("id256 kept");
    let id258 = reordered_xml.find("<p:sldId id=\"258\"").expect("id258 kept");
    assert!(id257 < id256 && id256 < id258, "{reordered_xml}");
    assert_eq!(
        slice_between(&reordered_xml, "<p:custShowLst>", "</p:custShowLst>"),
        baseline_custom_show
    );
    assert_eq!(
        slice_between(&reordered_xml, "<p14:sectionLst", "</p14:sectionLst>"),
        baseline_sections
    );
    assert_eq!(part_bytes(&reordered_pkg, "ppt/slides/slide2.xml"), baseline_hidden);
    assert_eq!(part_bytes(&reordered_pkg, "ppt/notesSlides/notesSlide1.xml"), baseline_notes);
    assert_eq!(part_bytes(&reordered_pkg, "ppt/slides/_rels/slide3.xml.rels"), baseline_link_rels);
    assert_eq!(part_bytes(&reordered_pkg, "ppt/slides/slide3.xml"), baseline_first);
    assert_eq!(part_bytes(&reordered_pkg, "ppt/_rels/presentation.xml.rels"), baseline_rels);

    let reordered_source =
        SourceTexts::of(&load_pptx_preserving(&reordered_pkg).expect("reopen reorder"));
    assert_eq!(
        reordered_source.slides.iter().map(|slide| slide.source_id.as_str()).collect::<Vec<_>>(),
        vec![expected_ids[1], expected_ids[0], expected_ids[2]]
    );
    let mut final_model = model_slides(&load_pptx(&reordered_pkg).expect("reopen reordered import"));
    assert_eq!(
        final_model[1].source_id.as_deref(),
        Some("pptx:256:ppt/slides/slide3.xml")
    );
    let moved = final_model[1]
        .shapes
        .iter_mut()
        .flat_map(|shape| shape.paragraphs.iter_mut())
        .find(|text| text.as_str() == "First visible token")
        .expect("moved slide token");
    *moved = "Edited moved slide 4250".to_string();
    let final_pkg = match preserve_pptx(&reordered_pkg, &reordered_source, &final_model)
        .expect("edit after reorder")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            bytes
        }
        other => panic!("edit after reorder must patch, got {other:?}"),
    };
    assert_eq!(
        changed_parts(&reordered_pkg, &final_pkg),
        vec!["ppt/slides/slide3.xml".to_string()]
    );
    let final_slide = part_text(&final_pkg, "ppt/slides/slide3.xml");
    assert!(final_slide.contains("Edited moved slide 4250"));
    assert!(final_slide.contains("<a:hlinkClick r:id=\"rIdLink\"/>"));
    assert_eq!(part_bytes(&final_pkg, "ppt/slides/slide2.xml"), baseline_hidden);
    assert_eq!(part_bytes(&final_pkg, "ppt/notesSlides/notesSlide1.xml"), baseline_notes);
    assert_eq!(part_bytes(&final_pkg, "ppt/slides/_rels/slide3.xml.rels"), baseline_link_rels);
    assert_eq!(
        part_text(&final_pkg, "ppt/presentation.xml"),
        reordered_xml
    );
    let final_source = SourceTexts::of(&load_pptx_preserving(&final_pkg).expect("reopen final"));
    assert_eq!(
        final_source.slides.iter().map(|slide| slide.source_id.as_str()).collect::<Vec<_>>(),
        vec![expected_ids[1], expected_ids[0], expected_ids[2]]
    );
    let final_import = load_pptx(&final_pkg).expect("final import");
    let final_model_after = model_slides(&final_import);
    assert_eq!(final_model_after[1].notes, vec!["Notes for first visible".to_string()]);
    assert!(final_model_after[1]
        .shapes
        .iter()
        .any(|shape| shape.paragraphs.iter().any(|text| text.as_str() == "Edited moved slide 4250")));
}

#[test]
fn negative_copies_name_the_bad_reference_and_refuse_authoritative_writeback() {
    let original = fixture();
    let presentation = load_pptx(&original).expect("fixture imports");
    let missing_part = remove_part(&original, "ppt/slides/slide4.xml");
    let duplicate = replace_part(
        &original,
        "ppt/_rels/presentation.xml.rels",
        |rels| rels.replacen("Id=\"rId8\"", "Id=\"rId7\"", 1),
    );
    let non_slide = replace_part(
        &original,
        "ppt/_rels/presentation.xml.rels",
        |rels| {
            rels.replacen(
                "Target=\"slides/slide1.xml\"",
                "Target=\"slideLayouts/slideLayout1.xml\"",
                1,
            )
        },
    );
    let cases: [(&str, Vec<u8>, [&str; 3]); 3] = [
        (
            "missing_part",
            missing_part,
            ["rId10", "ppt/slides/slide4.xml", "targets missing part"],
        ),
        (
            "duplicate_relationship_id",
            duplicate,
            [
                "duplicate presentation relationship Id rId7",
                "rId7",
                "duplicate",
            ],
        ),
        (
            "non_slide_target",
            non_slide,
            [
                "rId7",
                "ppt/slideLayouts/slideLayout1.xml",
                "not a slide part",
            ],
        ),
    ];
    for (label, corrupt, needles) in cases {
        let preserving_error = match load_pptx_preserving(&corrupt) {
            Err(error) => error,
            Ok(_) => panic!("{label}: corrupt package must fail preserving parse"),
        };
        let import_error = load_pptx(&corrupt).expect_err("corrupt package must fail import");
        for error in [preserving_error, import_error] {
            for needle in needles {
                assert!(
                    error.contains(needle),
                    "{label}: expected `{needle}` in error: {error}"
                );
            }
        }
        let exported = export_pptx_with_original(&presentation, Some(&corrupt))
            .unwrap_or_else(|error| panic!("{label}: recovery preview export: {error}"));
        assert!(exported.refused, "{label}: refused flag must block authoritative write-back");
        assert_eq!(
            exported.reason,
            Some("source_unreadable"),
            "{label}: unreadable source reason"
        );
        assert!(
            !exported.in_place,
            "{label}: recovery preview must never be written over the source package"
        );
        assert!(
            exported.fidelity.starts_with("regenerated"),
            "{label}: fidelity must be regenerated, got {}",
            exported.fidelity
        );
        assert_ne!(exported.bytes, corrupt, "{label}: preview is a fresh recovery package");
        let preview = load_pptx(&exported.bytes).expect("recovery preview must be readable");
        assert!(!preview.slides.is_empty());
    }
}
