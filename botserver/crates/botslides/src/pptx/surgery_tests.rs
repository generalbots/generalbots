//! Slide add/delete/order surgery: only the control parts and the slide part
//! itself may change; every other entry keeps its raw compressed bytes (#3268).

use std::io::{Cursor, Read, Write};

use crate::pptx::test_support::rewrite_part;
use super::{apply_slide_changes, NewSlide, SlideChanges};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive};

const SLIDE1: &str = "ppt/slides/slide1.xml";
const SLIDE2: &str = "ppt/slides/slide2.xml";

#[test]
fn adding_the_first_slide_expands_the_empty_list_and_keeps_its_attributes() {
    let empty = presentation("").replace("<p:sldIdLst></p:sldIdLst>", r#"<p:sldIdLst custom="yes"/>"#);
    let tag = r#"<p:sldId id="256" r:id="rId2"/>"#;
    let updated = super::replace_slide_ids(&empty, &[tag.to_string()]);
    let expected = presentation(tag).replace("<p:sldIdLst>", r#"<p:sldIdLst custom="yes">"#);
    assert_eq!(updated, Ok(expected));
}

fn presentation(slide_ids: &str) -> String {
    format!(
        "<p:presentation xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
         xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\
         <p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst>\
         <p:sldIdLst>{slide_ids}</p:sldIdLst>\
         <p:sldSz cx=\"12192000\" cy=\"6858000\"/><p:notesSz cx=\"6858000\" cy=\"12192000\"/></p:presentation>"
    )
}

fn rels(relationships: &str) -> String {
    format!(
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{relationships}</Relationships>"
    )
}

fn content_types(overrides: &str) -> String {
    format!(
        "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>{overrides}</Types>"
    )
}

fn slide(text: &str) -> String {
    format!(
        "<p:sld><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"
    )
}

fn package(entries: &[(String, String)]) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, content) in entries {
            zip.start_file(name.as_str(), options).expect("entry");
            zip.write_all(content.as_bytes()).expect("write");
        }
        zip.finish().expect("finish");
    }
    buf.into_inner()
}

/// A two-slide deck whose second slide has a notes page and a layout.
fn deck() -> Vec<u8> {
    let presentation = presentation(
        "<p:sldId id=\"256\" r:id=\"rId2\"/><p:sldId id=\"257\" r:id=\"rId3\"/>",
    );
    let relationships = rels(
        "<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"slideMasters/slideMaster1.xml\"/>\
         <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide1.xml\"/>\
         <Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide2.xml\"/>",
    );
    let overrides = "<Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/>\
         <Override PartName=\"/ppt/slides/slide1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>\
         <Override PartName=\"/ppt/slides/slide2.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>\
         <Override PartName=\"/ppt/notesSlides/notesSlide1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml\"/>";
    let slide2_rels = rels(
        "<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout\" Target=\"../slideLayouts/slideLayout2.xml\"/>\
         <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide\" Target=\"../notesSlides/notesSlide1.xml\"/>",
    );
    let entries = vec![
        ("[Content_Types].xml".to_string(), content_types(overrides)),
        ("ppt/presentation.xml".to_string(), presentation),
        ("ppt/_rels/presentation.xml.rels".to_string(), relationships),
        (
            "ppt/slideMasters/slideMaster1.xml".to_string(),
            "<p:sldMaster/>".to_string(),
        ),
        (
            "ppt/slideLayouts/slideLayout2.xml".to_string(),
            "<p:sldLayout/>".to_string(),
        ),
        (SLIDE1.to_string(), slide("First")),
        (SLIDE2.to_string(), slide("Second")),
        ("ppt/slides/_rels/slide2.xml.rels".to_string(), slide2_rels),
        (
            "ppt/notesSlides/notesSlide1.xml".to_string(),
            "<p:notes><p:cSld/></p:notes>".to_string(),
        ),
    ];
    package(&entries)
}

fn part(bytes: &[u8], name: &str) -> String {
    let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let mut content = String::new();
    archive
        .by_name(name)
        .expect("part")
        .read_to_string(&mut content)
        .expect("read");
    content
}

fn has_part(bytes: &[u8], name: &str) -> bool {
    let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let found = archive.by_name(name).is_ok();
    found
}

/// The entry's compressed bytes, exactly as the package stores them.
fn raw_entry(bytes: &[u8], name: &str) -> Vec<u8> {
    let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let file = archive.by_name(name).expect("part");
    let start = file.data_start().expect("data start") as usize;
    let size = file.compressed_size() as usize;
    bytes[start..start + size].to_vec()
}

#[test]
fn adding_a_slide_writes_a_fresh_part_and_wires_it() {
    let original = deck();
    let new_xml = slide("Third");
    let changes = SlideChanges {
        order: vec![Some(SLIDE1), Some(SLIDE2), None],
        new_slides: vec![NewSlide {
            model_index: 2,
            xml: &new_xml,
            layout_target: Some("../slideLayouts/slideLayout2.xml".to_string()),
        }],
        removed: Vec::new(),
    };
    let output = apply_slide_changes(&original, &changes).expect("surgery");

    assert_eq!(part(&output, "ppt/slides/slide3.xml"), new_xml);
    assert!(
        part(&output, "ppt/slides/_rels/slide3.xml.rels").contains("slideLayout2.xml"),
        "the new slide follows its neighbour's layout"
    );

    let presentation = part(&output, "ppt/presentation.xml");
    assert!(presentation.contains("<p:sldId id=\"256\" r:id=\"rId2\"/>"), "{presentation}");
    assert!(presentation.contains("<p:sldId id=\"257\" r:id=\"rId3\"/>"), "{presentation}");
    assert!(presentation.contains("<p:sldId id=\"258\" r:id=\"rId4\"/>"), "{presentation}");

    let rels = part(&output, "ppt/_rels/presentation.xml.rels");
    assert!(rels.contains("Id=\"rId4\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide3.xml\"/>"), "{rels}");
    assert!(rels.contains("slideMaster1.xml"), "the master relationship stays");

    let types = part(&output, "[Content_Types].xml");
    assert!(types.contains("PartName=\"/ppt/slides/slide3.xml\""), "{types}");

    for unchanged in ["ppt/slides/slide1.xml", "ppt/slides/slide2.xml", "ppt/slideMasters/slideMaster1.xml"] {
        assert_eq!(
            raw_entry(&output, unchanged),
            raw_entry(&original, unchanged),
            "{unchanged} must be raw-copied"
        );
    }
}

#[test]
fn deleting_a_slide_removes_exactly_its_parts_and_wiring() {
    let original = deck();
    let changes = SlideChanges {
        order: vec![Some(SLIDE1)],
        new_slides: Vec::new(),
        removed: vec![SLIDE2],
    };
    let output = apply_slide_changes(&original, &changes).expect("surgery");

    assert!(has_part(&output, SLIDE1));
    assert!(!has_part(&output, SLIDE2), "the slide part is gone");
    assert!(!has_part(&output, "ppt/slides/_rels/slide2.xml.rels"), "its rels are gone");
    assert!(
        !has_part(&output, "ppt/notesSlides/notesSlide1.xml"),
        "its notes page is gone"
    );

    let presentation = part(&output, "ppt/presentation.xml");
    assert!(presentation.contains("<p:sldId id=\"256\" r:id=\"rId2\"/>"), "{presentation}");
    assert!(!presentation.contains("id=\"257\""), "{presentation}");

    let rels = part(&output, "ppt/_rels/presentation.xml.rels");
    assert!(!rels.contains("slides/slide2.xml"), "{rels}");
    assert!(rels.contains("slides/slide1.xml"), "{rels}");

    let types = part(&output, "[Content_Types].xml");
    assert!(!types.contains("/ppt/slides/slide2.xml"), "{types}");
    assert!(!types.contains("/ppt/notesSlides/notesSlide1.xml"), "{types}");
    assert!(types.contains("/ppt/slides/slide1.xml"), "{types}");

    assert_eq!(raw_entry(&output, SLIDE1), raw_entry(&original, SLIDE1));
}

#[test]
fn reordering_rewrites_only_the_slide_list() {
    let original = deck();
    let changes = SlideChanges {
        order: vec![Some(SLIDE2), Some(SLIDE1)],
        new_slides: Vec::new(),
        removed: Vec::new(),
    };
    let output = apply_slide_changes(&original, &changes).expect("surgery");

    let presentation = part(&output, "ppt/presentation.xml");
    let first = presentation.find("id=\"257\"").expect("second slide first");
    let second = presentation.find("id=\"256\"").expect("first slide second");
    assert!(first < second, "{presentation}");

    for name in [SLIDE1, SLIDE2] {
        assert_eq!(raw_entry(&output, name), raw_entry(&original, name), "{name}");
    }
    assert_eq!(
        part(&output, "[Content_Types].xml"),
        part(&original, "[Content_Types].xml"),
        "the content-type list is unchanged"
    );
}

#[test]
fn an_empty_change_keeps_the_whole_package() {
    let original = deck();
    let changes = SlideChanges {
        order: Vec::new(),
        new_slides: Vec::new(),
        removed: Vec::new(),
    };
    assert_eq!(apply_slide_changes(&original, &changes).expect("surgery"), original);
}

#[test]
fn a_duplicate_slide_in_the_reorder_is_refused() {
    let original = deck();
    let changes = SlideChanges {
        order: vec![Some(SLIDE1), Some(SLIDE1)],
        new_slides: Vec::new(),
        removed: Vec::new(),
    };
    let error = apply_slide_changes(&original, &changes).expect_err("duplicate slide must fail");
    assert!(error.contains("repeats part"), "{error}");
}

fn reorder() -> SlideChanges<'static> {
    SlideChanges {
        order: vec![Some(SLIDE2), Some(SLIDE1)],
        new_slides: Vec::new(),
        removed: Vec::new(),
    }
}

fn with_presentation_extra(extra: &str) -> Vec<u8> {
    let original = deck();
    rewrite_part(&original, "ppt/presentation.xml", |xml| {
        xml.replace("</p:presentation>", &format!("{extra}</p:presentation>"))
    })
}

#[test]
fn a_reorder_blocks_a_custom_show_with_a_missing_target() {
    let original = with_presentation_extra(
        "<p:custShowLst><p:custShow id=\"0\" name=\"Broken\"><p:sldLst>\
         <p:sld r:id=\"rId99\"/></p:sldLst></p:custShow></p:custShowLst>",
    );
    let error = apply_slide_changes(&original, &reorder())
        .expect_err("dangling custom show must block");
    assert!(error.contains("custom show references unknown"), "{error}");
}

#[test]
fn a_reorder_blocks_a_section_with_a_foreign_slide_id() {
    let original = with_presentation_extra(
        "<p:extLst><p:ext uri=\"{TEST}\">\
         <p14:sectionLst xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\">\
         <p14:section name=\"Bad\" id=\"{00000000-0000-0000-0000-000000000001}\">\
         <p14:sldIdLst><p14:sldId id=\"999\"/></p14:sldIdLst>\
         </p14:section></p14:sectionLst></p:ext></p:extLst>",
    );
    let error = apply_slide_changes(&original, &reorder())
        .expect_err("foreign section id must block");
    assert!(error.contains("section references slide id 999"), "{error}");
}

#[test]
fn a_reorder_blocks_an_internal_link_to_an_unkept_slide() {
    let original = deck();
    let linked = rewrite_part(&original, SLIDE2, |xml| {
        xml.replace(
            "<p:txBody>",
            "<p:txBody><a:hlinkClick r:id=\"rIdLink\" action=\"ppaction://hlinksldjump\"/>",
        )
    });
    let linked = rewrite_part(&linked, "ppt/slides/_rels/slide2.xml.rels", |rels| {
        rels.replace(
            "</Relationships>",
            "<Relationship Id=\"rIdLink\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slide99.xml\"/></Relationships>",
        )
    });
    let error = apply_slide_changes(&linked, &reorder())
        .expect_err("dangling internal link must block");
    assert!(error.contains("internal slide link"), "{error}");
}

#[test]
fn a_reorder_blocks_a_dangling_slide_relationship() {
    let original = deck();
    let linked = rewrite_part(&original, "ppt/slides/_rels/slide2.xml.rels", |rels| {
        rels.replace(
            "</Relationships>",
            "<Relationship Id=\"rIdSlide\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slide99.xml\"/></Relationships>",
        )
    });
    let error = apply_slide_changes(&linked, &reorder())
        .expect_err("dangling slide relationship must block");
    assert!(error.contains("internal slide link"), "{error}");
    assert!(error.contains("slide relationship rIdSlide"), "{error}");
}

#[test]
fn a_reorder_allows_verifiable_sections_custom_shows_and_internal_links() {
    let original = deck();
    let with_show = rewrite_part(&original, "ppt/presentation.xml", |xml| {
        xml.replace(
            "</p:presentation>",
            "<p:custShowLst><p:custShow id=\"0\" name=\"Focus\"><p:sldLst>\
             <p:sld r:id=\"rId3\"/><p:sld r:id=\"rId2\"/></p:sldLst></p:custShow></p:custShowLst>\
             <p:extLst><p:ext uri=\"{TEST}\">\
             <p14:sectionLst xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\">\
             <p14:section name=\"Main\" id=\"{00000000-0000-0000-0000-000000000001}\">\
             <p14:sldIdLst><p14:sldId id=\"256\"/><p14:sldId id=\"257\"/>\
             </p14:sldIdLst></p14:section></p14:sectionLst></p:ext></p:extLst></p:presentation>",
        )
    });
    let linked = rewrite_part(&with_show, SLIDE2, |xml| {
        xml.replace(
            "<p:txBody>",
            "<p:txBody><a:hlinkClick r:id=\"rIdLink\" action=\"ppaction://hlinksldjump\"/>",
        )
    });
    let linked = rewrite_part(&linked, "ppt/slides/_rels/slide2.xml.rels", |rels| {
        rels.replace(
            "</Relationships>",
            "<Relationship Id=\"rIdLink\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slide1.xml\"/></Relationships>",
        )
    });
    let output =
        apply_slide_changes(&linked, &reorder()).expect("verifiable references allow reorder");
    let presentation = part(&output, "ppt/presentation.xml");
    assert!(presentation.contains("custShow") && presentation.contains("sectionLst"));
    let second = presentation.find("id=\"257\"").expect("id257");
    let first = presentation.find("id=\"256\"").expect("id256");
    assert!(second < first, "{presentation}");
}
