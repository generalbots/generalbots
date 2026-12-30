//! #4851 — named sections stay aligned across Outline, Delivery and a PPTX
//! reopen. The manifest reader resolves `p14:sectionLst` against presentation
//! order (stable slide keys), rejects incomplete/ambiguous lists, and the
//! generated manifest writes the same names and slide ranges back.

use super::*;
use super::super::static_parts::SECTION_LIST_EXT_URI;
use crate::layouts::WIDE_PAGE;
use crate::ooxml::xml::{OFFICE_REL_NS, PACKAGE_REL_NS, PRESENTATION_NS};
use crate::types::{Presentation, PresentationSection};
use std::io::{Cursor, Write};

const SECTION_GUID_A: &str = "{11111111-1111-1111-1111-111111111111}";
const SECTION_GUID_B: &str = "{22222222-2222-2222-2222-222222222222}";

fn package(entries: &[(&str, &str)]) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, content) in entries {
            zip.start_file(*name, options).expect("entry");
            zip.write_all(content.as_bytes()).expect("write");
        }
        zip.finish().expect("finish");
    }
    buf.into_inner()
}

fn manifest(sections_xml: &str) -> String {
    format!(
        "<p:presentation xmlns:p=\"{PRESENTATION_NS}\" xmlns:r=\"{OFFICE_REL_NS}\" \
         xmlns:p14=\"{SECTION_LIST_NS}\">\
         <p:sldIdLst>\
         <p:sldId id=\"257\" r:id=\"rId2\"/>\
         <p:sldId id=\"256\" r:id=\"rId1\"/>\
         <p:sldId id=\"258\" r:id=\"rId3\"/>\
         </p:sldIdLst>{sections_xml}</p:presentation>"
    )
}

fn deck_with_manifest(presentation: &str) -> Vec<u8> {
    let rels = format!(
        "<Relationships xmlns=\"{PACKAGE_REL_NS}\">\
         <Relationship Id=\"rId1\" Type=\"{OFFICE_REL_NS}/slide\" Target=\"slides/slide1.xml\"/>\
         <Relationship Id=\"rId2\" Type=\"{OFFICE_REL_NS}/slide\" Target=\"slides/slide2.xml\"/>\
         <Relationship Id=\"rId3\" Type=\"{OFFICE_REL_NS}/slide\" Target=\"slides/slide3.xml\"/>\
         </Relationships>"
    );
    let slide = format!("<p:sld xmlns:p=\"{PRESENTATION_NS}\"/>");
    package(&[
        ("ppt/presentation.xml", presentation),
        ("ppt/_rels/presentation.xml.rels", &rels),
        ("ppt/slides/slide1.xml", &slide),
        ("ppt/slides/slide2.xml", &slide),
        ("ppt/slides/slide3.xml", &slide),
    ])
}

fn section_list(body: &str) -> String {
    format!(
        "<p:extLst><p:ext uri=\"{{521415D9-36F7-43E2-AB2F-B90AF26B5E84}}\">\
         <p14:sectionLst>{body}</p14:sectionLst></p:ext></p:extLst>"
    )
}

#[test]
fn sections_follow_presentation_order_and_carry_stable_keys() {
    let bytes = deck_with_manifest(&manifest(&section_list(
        "<p14:section name=\"Intro &amp; Goals\" id=\"{11111111-1111-1111-1111-111111111111}\">\
         <p14:sldIdLst><p14:sldId id=\"257\"/><p14:sldId id=\"256\"/></p14:sldIdLst></p14:section>\
         <p14:section name=\"Demo\" id=\"{22222222-2222-2222-2222-222222222222}\">\
         <p14:sldIdLst><p14:sldId id=\"258\"/></p14:sldIdLst></p14:section>",
    )));
    let sections = slide_sections(&bytes).expect("sections parse");
    assert_eq!(
        sections,
        vec![
            PresentationSection {
                id: SECTION_GUID_A.to_string(),
                name: "Intro & Goals".to_string(),
                start: 0,
                start_key: Some("pptx:257:ppt/slides/slide2.xml".to_string()),
                slide_ids: vec![
                    "pptx:257:ppt/slides/slide2.xml".to_string(),
                    "pptx:256:ppt/slides/slide1.xml".to_string(),
                ],
            },
            PresentationSection {
                id: SECTION_GUID_B.to_string(),
                name: "Demo".to_string(),
                start: 2,
                start_key: Some("pptx:258:ppt/slides/slide3.xml".to_string()),
                slide_ids: vec!["pptx:258:ppt/slides/slide3.xml".to_string()],
            },
        ]
    );
    assert_eq!(
        Presentation::sections_from_pptx(&bytes).expect("public reader"),
        sections
    );
}

#[test]
fn namespace_aliases_whitespace_and_quotes_resolve_the_same_sections() {
    let presentation = format!(
        "<x:presentation xmlns:x=\"{PRESENTATION_NS}\" \
         xmlns:r2=\"{OFFICE_REL_NS}\" xmlns:s=\"{SECTION_LIST_NS}\">\
         <x:sldIdLst>\n<x:sldId id='257' r2:id='rId2'/>\n\
         <x:sldId id='256' r2:id='rId1'/>\n<x:sldId id='258' r2:id='rId3'/></x:sldIdLst>\
         <x:extLst><x:ext uri='{{521415D9-36F7-43E2-AB2F-B90AF26B5E84}}'>\
         <s:sectionLst>\n<s:section name='Intro &amp; Goals' id='{11111111-1111-1111-1111-111111111111}'>\
         <s:sldIdLst><s:sldId id='257'/><s:sldId id='256'/></s:sldIdLst></s:section>\
         <s:section name='Demo' id='{22222222-2222-2222-2222-222222222222}'>\
         <s:sldIdLst><s:sldId id='258'/></s:sldIdLst></s:section></s:sectionLst>\
         </x:ext></x:extLst></x:presentation>"
    );
    let bytes = deck_with_manifest(&presentation);
    assert_eq!(
        slide_sections(&bytes).expect("alias sections"),
        slide_sections(&deck_with_manifest(&manifest(&section_list(
            "<p14:section name=\"Intro &amp; Goals\" id=\"{11111111-1111-1111-1111-111111111111}\">\
             <p14:sldIdLst><p14:sldId id=\"257\"/><p14:sldId id=\"256\"/></p14:sldIdLst></p14:section>\
             <p14:section name=\"Demo\" id=\"{22222222-2222-2222-2222-222222222222}\">\
             <p14:sldIdLst><p14:sldId id=\"258\"/></p14:sldIdLst></p14:section>",
        ))))
        .expect("canonical sections")
    );
}

#[test]
fn unresolved_or_incomplete_section_lists_fail_closed() {
    let unknown = deck_with_manifest(&manifest(&section_list(
        "<p14:section name=\"Bad\" id=\"{11111111-1111-1111-1111-111111111111}\">\
         <p14:sldIdLst><p14:sldId id=\"999\"/></p14:sldIdLst></p14:section>",
    )));
    let error = slide_sections(&unknown).expect_err("unknown slide id must fail");
    assert!(error.contains("unknown slide id 999"), "{error}");

    let repeated = deck_with_manifest(&manifest(&section_list(
        "<p14:section name=\"A\" id=\"{11111111-1111-1111-1111-111111111111}\">\
         <p14:sldIdLst><p14:sldId id=\"257\"/><p14:sldId id=\"256\"/></p14:sldIdLst></p14:section>\
         <p14:section name=\"B\" id=\"{22222222-2222-2222-2222-222222222222}\">\
         <p14:sldIdLst><p14:sldId id=\"257\"/></p14:sldIdLst></p14:section>",
    )));
    let error = slide_sections(&repeated).expect_err("repeated slide must fail");
    assert!(error.contains("repeats slide id 257"), "{error}");

    let full_non_contiguous = deck_with_manifest(&manifest(&section_list(
        "<p14:section name=\"Board\" id=\"{11111111-1111-1111-1111-111111111111}\">\
         <p14:sldIdLst><p14:sldId id=\"257\"/><p14:sldId id=\"258\"/></p14:sldIdLst></p14:section>\
         <p14:section name=\"Appendix\" id=\"{22222222-2222-2222-2222-222222222222}\">\
         <p14:sldIdLst><p14:sldId id=\"256\"/></p14:sldIdLst></p14:section>",
    )));
    let sections = slide_sections(&full_non_contiguous)
        .expect("non-contiguous sections that cover every slide are accepted");
    assert_eq!(sections.len(), 2);
    assert_eq!(sections[0].name, "Board");
    assert_eq!(sections[0].start, 0);
    assert_eq!(
        sections[0].slide_ids,
        vec![
            "pptx:257:ppt/slides/slide2.xml".to_string(),
            "pptx:258:ppt/slides/slide3.xml".to_string(),
        ]
    );
    assert_eq!(sections[1].name, "Appendix");
    assert_eq!(sections[1].start, 1);
    assert_eq!(
        sections[1].slide_ids,
        vec!["pptx:256:ppt/slides/slide1.xml".to_string()]
    );

    let partial = deck_with_manifest(&manifest(&section_list(
        "<p14:section name=\"A\" id=\"{11111111-1111-1111-1111-111111111111}\">\
         <p14:sldIdLst><p14:sldId id=\"257\"/></p14:sldIdLst></p14:section>",
    )));
    let error = slide_sections(&partial).expect_err("uncovered slides must fail");
    assert!(error.contains("cover every slide"), "{error}");

    let duplicate_ids = deck_with_manifest(&manifest(&section_list(
        "<p14:section name=\"A\" id=\"{11111111-1111-1111-1111-111111111111}\">\
         <p14:sldIdLst><p14:sldId id=\"257\"/><p14:sldId id=\"256\"/></p14:sldIdLst></p14:section>\
         <p14:section name=\"B\" id=\"{11111111-1111-1111-1111-111111111111}\">\
         <p14:sldIdLst><p14:sldId id=\"258\"/></p14:sldIdLst></p14:section>",
    )));
    let error = slide_sections(&duplicate_ids).expect_err("duplicate section id must fail");
    assert!(error.contains("duplicate presentation section id"), "{error}");
}

#[test]
fn real_board_fixture_imports_with_non_contiguous_sections_and_preserves_order() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../botsampledocs/cases");
    for relative in ["PPTX-BOARD-01.pptx", "controls/PPTX-BOARD-01.no-edit.pptx"] {
        let bytes = std::fs::read(root.join(relative)).expect("PPTX-BOARD-01 fixture must exist");
        let order = slide_order(&bytes).expect("board fixture manifest resolves");
        assert_eq!(
            order
                .iter()
                .map(|slide| slide.part.as_str())
                .collect::<Vec<_>>(),
            vec![
                "ppt/slides/slide10.xml",
                "ppt/slides/slide2.xml",
                "ppt/slides/slide1.xml",
                "ppt/slides/slide3.xml",
            ],
            "presentation order wins over slide file names"
        );
        let sections = slide_sections(&bytes).expect("non-contiguous board sections parse");
        assert_eq!(
            sections.iter().map(|section| section.name.as_str()).collect::<Vec<_>>(),
            vec!["Board", "Appendix"]
        );
        assert_eq!(sections[0].start, 0);
        assert_eq!(sections[0].slide_ids.len(), 3);
        assert_eq!(sections[1].start, 2);
        assert_eq!(
            sections[1].slide_ids,
            vec![order[2].key()],
            "Appendix keeps the slide in presentation position 3"
        );

        let imported = crate::pptx::load_pptx(&bytes).expect("board fixture imports");
        assert_eq!(imported.slides.len(), 4);
        assert_eq!(
            imported
                .slides
                .iter()
                .map(|slide| slide.id.as_str())
                .collect::<Vec<_>>(),
            order.iter().map(|slide| slide.key()).collect::<Vec<_>>()
        );
        let texts: Vec<String> = imported
            .slides
            .iter()
            .map(|slide| {
                slide
                    .elements
                    .iter()
                    .filter_map(|element| element.content.text.clone())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect();
        assert!(texts[0].contains("Board Agenda"));
        assert!(texts[1].contains("Q3 review"));
        assert!(texts[2].contains("Appendix hidden slide"));
        assert!(texts[3].contains("Section map"));
        assert_eq!(
            imported.slides[1].notes.as_deref(),
            Some("Speaker notes: Q3 summary and follow-up."),
            "notes stay attached to the same presentation slide"
        );
    }
}

#[test]
fn decks_without_sections_have_an_empty_list() {
    let plain = deck_with_manifest(&manifest(""));
    assert!(slide_sections(&plain).expect("plain deck").is_empty());
    let no_manifest = package(&[("ppt/slides/slide1.xml", "<p:sld/>")]);
    assert!(slide_sections(&no_manifest).expect("no manifest").is_empty());
}

#[test]
fn generated_sections_roundtrip_names_ranges_and_escape_xml() {
    let sections = vec![
        PresentationSection {
            id: SECTION_GUID_A.to_string(),
            name: "Intro & Goals".to_string(),
            start: 0,
            start_key: None,
            slide_ids: Vec::new(),
        },
        PresentationSection {
            id: "sec-demo".to_string(),
            name: "Demo <live>".to_string(),
            start: 2,
            start_key: None,
            slide_ids: Vec::new(),
        },
    ];
    let presentation =
        super::super::static_parts::presentation_xml_with_sections(3, WIDE_PAGE, &sections);
    assert!(presentation.contains("p14:sectionLst"), "{presentation}");
    assert!(presentation.contains("Intro &amp; Goals"), "{presentation}");
    assert!(presentation.contains("Demo &lt;live&gt;"), "{presentation}");
    assert!(
        presentation.contains("<p14:sldId id=\"1\"/><p14:sldId id=\"2\"/>"),
        "{presentation}"
    );
    assert!(
        presentation.contains("<p14:sldId id=\"3\"/></p14:sldIdLst></p14:section>"),
        "{presentation}"
    );
    assert!(
        presentation.contains(&format!("id=\"{SECTION_GUID_A}\"")),
        "{presentation}"
    );
    assert!(presentation.contains("id=\"{"), "{presentation}");

    let bytes = deck_with_manifest(&presentation);
    let parsed = slide_sections(&bytes).expect("generated sections reopen");
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].id, SECTION_GUID_A);
    assert_eq!(parsed[0].name, "Intro & Goals");
    assert_eq!(parsed[0].start, 0);
    assert_eq!(parsed[0].start_key.as_deref(), Some("pptx:1:ppt/slides/slide1.xml"));
    assert_eq!(parsed[1].name, "Demo <live>");
    assert_eq!(parsed[1].start, 2);
    assert_eq!(parsed[1].start_key.as_deref(), Some("pptx:3:ppt/slides/slide3.xml"));
    assert!(parsed[1].id.starts_with('{') && parsed[1].id.ends_with('}'));

    let again =
        super::super::static_parts::presentation_xml_with_sections(3, WIDE_PAGE, &sections);
    assert_eq!(presentation, again, "section ids are deterministic");
}

#[test]
fn resolved_start_prefers_the_stable_slide_key() {
    let keys = vec!["a".to_string(), "b".to_string(), "c".to_string()];
    let moved = PresentationSection {
        id: "sec".to_string(),
        name: "Moved".to_string(),
        start: 0,
        start_key: Some("c".to_string()),
        slide_ids: Vec::new(),
    };
    assert_eq!(moved.resolved_start(&keys), 2);
    let fallback = PresentationSection {
        start: 1,
        start_key: Some("missing".to_string()),
        ..PresentationSection::default()
    };
    assert_eq!(fallback.resolved_start(&keys), 1);
    let membership = PresentationSection {
        start: 0,
        slide_ids: vec!["b".to_string()],
        ..PresentationSection::default()
    };
    assert_eq!(membership.resolved_start(&keys), 1);
}
