//! S06 #4699 — verifiable reorder semantics for sections, custom shows and
//! stable slide parts. Sections keep membership and rewrite their slide order;
//! missing/foreign parts and cross-section ambiguity fail closed.

use super::surgery::{apply_slide_changes, SlideChanges};
use super::test_support::{full_deck, part, raw_entry, rewrite_part, text_box};

const SLIDE1: &str = "ppt/slides/slide1.xml";
const SLIDE2: &str = "ppt/slides/slide2.xml";
const SLIDE3: &str = "ppt/slides/slide3.xml";

fn reorder(order: &[&'static str]) -> SlideChanges<'static> {
    SlideChanges {
        order: order.iter().map(|part| Some(*part)).collect(),
        new_slides: Vec::new(),
        removed: Vec::new(),
    }
}

fn deck_with_extra(extra: &str) -> Vec<u8> {
    let deck = full_deck(&["", "", ""], &[None, None, None]);
    rewrite_part(&deck, "ppt/presentation.xml", |xml| {
        xml.replace("</p:presentation>", &format!("{extra}</p:presentation>"))
    })
}

fn section_xml(body: &str) -> String {
    format!(
        "<p:extLst><p:ext uri=\"{{TEST}}\">\
         <p14:sectionLst xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\">\
         {body}</p14:sectionLst></p:ext></p:extLst>"
    )
}

#[test]
fn a_reorder_rewrites_verifiable_section_order_and_keeps_payload_bytes() {
    let original = deck_with_extra(&section_xml(
        "<p14:section name=\"Main\" id=\"{00000000-0000-0000-0000-000000000001}\">\
         <p14:sldIdLst><p14:sldId id=\"256\"/><p14:sldId id=\"257\"/><p14:sldId id=\"258\"/>\
         </p14:sldIdLst></p14:section>",
    ));
    let output = apply_slide_changes(&original, &reorder(&[SLIDE3, SLIDE1, SLIDE2]))
        .expect("verifiable section membership allows reorder");
    let presentation = part(&output, "ppt/presentation.xml");
    let section_start = presentation.find("sectionLst").expect("section list");
    let section = &presentation[section_start..];
    let id258 = section.find("id=\"258\"").expect("slide 3 in section");
    let id256 = section.find("id=\"256\"").expect("slide 1 in section");
    let id257 = section.find("id=\"257\"").expect("slide 2 in section");
    assert!(id258 < id256 && id256 < id257, "{section}");
    for name in [SLIDE1, SLIDE2, SLIDE3] {
        assert_eq!(raw_entry(&output, name), raw_entry(&original, name), "{name}");
    }
}

#[test]
fn a_reorder_keeps_custom_show_order_independent_of_main_slide_order() {
    let extra = "<p:custShowLst><p:custShow id=\"0\" name=\"Focus\"><p:sldLst>\
        <p:sld r:id=\"rId4\"/><p:sld r:id=\"rId2\"/></p:sldLst></p:custShow></p:custShowLst>";
    let original = deck_with_extra(extra);
    let output = apply_slide_changes(&original, &reorder(&[SLIDE2, SLIDE1, SLIDE3]))
        .expect("custom show references all resolve to kept slides");
    let presentation = part(&output, "ppt/presentation.xml");
    let show_start = presentation.find("custShow").expect("custom show");
    let show = &presentation[show_start..];
    let first = show.find("rId4").expect("custom show first slide");
    let second = show.find("rId2").expect("custom show second slide");
    assert!(first < second, "custom-show order stays authored: {show}");
}

#[test]
fn a_reorder_blocks_cross_section_interleaving() {
    let original = deck_with_extra(&section_xml(
        "<p14:section name=\"A\" id=\"{00000000-0000-0000-0000-000000000001}\">\
         <p14:sldIdLst><p14:sldId id=\"256\"/><p14:sldId id=\"257\"/></p14:sldIdLst></p14:section>\
         <p14:section name=\"B\" id=\"{00000000-0000-0000-0000-000000000002}\">\
         <p14:sldIdLst><p14:sldId id=\"258\"/></p14:sldIdLst></p14:section>",
    ));
    let error = apply_slide_changes(&original, &reorder(&[SLIDE1, SLIDE3, SLIDE2]))
        .expect_err("interleaving section slides must block");
    assert!(error.contains("not contiguous"), "{error}");
}

#[test]
fn a_reorder_blocks_changing_section_order() {
    let original = deck_with_extra(&section_xml(
        "<p14:section name=\"A\" id=\"{00000000-0000-0000-0000-000000000001}\">\
         <p14:sldIdLst><p14:sldId id=\"256\"/></p14:sldIdLst></p14:section>\
         <p14:section name=\"B\" id=\"{00000000-0000-0000-0000-000000000002}\">\
         <p14:sldIdLst><p14:sldId id=\"257\"/><p14:sldId id=\"258\"/></p14:sldIdLst></p14:section>",
    ));
    let error = apply_slide_changes(&original, &reorder(&[SLIDE2, SLIDE3, SLIDE1]))
        .expect_err("moving a whole section past another must block");
    assert!(error.contains("section order"), "{error}");
}

#[test]
fn a_reorder_blocks_missing_foreign_or_duplicate_persistent_ids() {
    let original = full_deck(&["", "", ""], &[None, None, None]);
    let error = apply_slide_changes(&original, &reorder(&[SLIDE1, SLIDE2]))
        .expect_err("omitting a slide part must block");
    assert!(error.contains("omits slide part ppt/slides/slide3.xml"), "{error}");

    let error = apply_slide_changes(&original, &reorder(&[SLIDE1, "ppt/slides/slide9.xml", SLIDE3]))
        .expect_err("foreign slide part must block");
    assert!(error.contains("unknown slide part ppt/slides/slide9.xml"), "{error}");

    let repeated = rewrite_part(&original, "ppt/presentation.xml", |xml| {
        xml.replace(
            "<p:sldId id=\"257\" r:id=\"rId3\"/>",
            "<p:sldId id=\"257\" r:id=\"rId3\"/><p:sldId id=\"257\" r:id=\"rId4\"/>",
        )
    });
    let error = apply_slide_changes(&repeated, &reorder(&[SLIDE1, SLIDE2, SLIDE3]))
        .expect_err("duplicate persistent slide id must block");
    assert!(error.contains("repeats persistent slide id 257"), "{error}");
}

#[test]
fn a_three_slide_reorder_moves_last_to_first_and_reopens_in_new_order() {
    let first = text_box(10, 20, 400, 100, &["First"], true);
    let second = text_box(10, 20, 400, 100, &["Second"], true);
    let third = text_box(10, 20, 400, 100, &["Third"], true);
    let original = full_deck(
        &[&first, &second, &third],
        &[Some("Note one"), Some("Note two"), Some("Note three")],
    );
    let output = apply_slide_changes(&original, &reorder(&[SLIDE3, SLIDE1, SLIDE2]))
        .expect("a pure reorder moving the last slide first must succeed");

    let manifest: Vec<(String, Option<String>, Option<String>)> =
        super::order::slide_order(&output)
            .expect("the reordered manifest resolves every relationship target")
            .into_iter()
            .map(|slide| (slide.part, slide.presentation_id, slide.relationship_id))
            .collect();
    assert_eq!(
        manifest,
        vec![
            (
                SLIDE3.to_string(),
                Some("258".to_string()),
                Some("rId4".to_string())
            ),
            (
                SLIDE1.to_string(),
                Some("256".to_string()),
                Some("rId2".to_string())
            ),
            (
                SLIDE2.to_string(),
                Some("257".to_string()),
                Some("rId3".to_string())
            ),
        ]
    );

    let presentation = part(&output, "ppt/presentation.xml");
    assert!(
        presentation.contains(concat!(
            "<p:sldIdLst>",
            "<p:sldId id=\"258\" r:id=\"rId4\"/>",
            "<p:sldId id=\"256\" r:id=\"rId2\"/>",
            "<p:sldId id=\"257\" r:id=\"rId3\"/>",
            "</p:sldIdLst>"
        )),
        "persistent slide ids and relationship ids keep their order: {presentation}"
    );
    let presentation_rels = part(&output, "ppt/_rels/presentation.xml.rels");
    for (rid, target) in [
        ("rId2", "slides/slide1.xml"),
        ("rId3", "slides/slide2.xml"),
        ("rId4", "slides/slide3.xml"),
    ] {
        let tag = format!(
            "<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"{target}\"/>"
        );
        assert!(presentation_rels.contains(&tag), "missing {tag}: {presentation_rels}");
    }

    for name in [
        SLIDE1,
        SLIDE2,
        SLIDE3,
        "ppt/notesSlides/notesSlide1.xml",
        "ppt/notesSlides/notesSlide2.xml",
        "ppt/notesSlides/notesSlide3.xml",
        "ppt/slides/_rels/slide1.xml.rels",
        "ppt/slides/_rels/slide2.xml.rels",
        "ppt/slides/_rels/slide3.xml.rels",
        "ppt/notesSlides/_rels/notesSlide1.xml.rels",
        "ppt/notesSlides/_rels/notesSlide2.xml.rels",
        "ppt/notesSlides/_rels/notesSlide3.xml.rels",
    ] {
        assert_eq!(
            raw_entry(&output, name),
            raw_entry(&original, name),
            "{name} must keep its payload bytes"
        );
    }
    assert_eq!(
        part(&output, "[Content_Types].xml"),
        part(&original, "[Content_Types].xml"),
        "the content-type list stays unchanged"
    );

    let reopened = crate::ooxml::load_pptx_preserving(&output).expect("cold reopen");
    assert_eq!(
        reopened
            .slides
            .iter()
            .map(|slide| slide.part_name.as_str())
            .collect::<Vec<_>>(),
        vec![SLIDE3, SLIDE1, SLIDE2]
    );
    assert_eq!(
        reopened
            .slides
            .iter()
            .map(|slide| slide.source_id.as_str())
            .collect::<Vec<_>>(),
        vec![
            "pptx:258:ppt/slides/slide3.xml",
            "pptx:256:ppt/slides/slide1.xml",
            "pptx:257:ppt/slides/slide2.xml",
        ]
    );
    assert_eq!(
        reopened
            .slides
            .iter()
            .map(|slide| slide.texts.clone())
            .collect::<Vec<_>>(),
        vec![
            vec!["Third".to_string()],
            vec!["First".to_string()],
            vec!["Second".to_string()],
        ]
    );
    let mut note_parts = Vec::new();
    let mut note_texts = Vec::new();
    for slide in &reopened.slides {
        let notes = slide.notes.as_ref().expect("notes survive the reorder");
        assert!(notes.invalid.is_none(), "{:?}", notes.invalid);
        note_parts.push(notes.part.clone());
        note_texts.push(notes.paragraphs.clone());
    }
    assert_eq!(
        note_parts,
        vec![
            "ppt/notesSlides/notesSlide3.xml".to_string(),
            "ppt/notesSlides/notesSlide1.xml".to_string(),
            "ppt/notesSlides/notesSlide2.xml".to_string(),
        ]
    );
    assert_eq!(
        note_texts,
        vec![
            vec!["Note three".to_string()],
            vec!["Note one".to_string()],
            vec!["Note two".to_string()],
        ]
    );

    let imported = super::load_pptx(&output).expect("cold reopen editor model");
    let imported_texts: Vec<String> = imported
        .slides
        .iter()
        .map(|slide| {
            slide
                .elements
                .iter()
                .filter_map(|element| element.content.text.as_deref())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect();
    assert_eq!(
        imported_texts,
        vec![
            "Third".to_string(),
            "First".to_string(),
            "Second".to_string(),
        ]
    );
}
