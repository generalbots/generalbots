//! Notes page contract: which shapes carry speaker text, which part a slide's
//! relationship names, and how model lines map onto the body (#3268).

use super::{notes_part, notes_text, parse_notes, plan_notes};
use crate::ooxml::plan::ParagraphOp;

fn notes_xml(body: &str) -> String {
    format!("<p:notes><p:cSld><p:spTree>{body}</p:spTree></p:cSld></p:notes>")
}

fn shape(placeholder: &str, text: &str) -> String {
    let ph = if placeholder.is_empty() {
        String::new()
    } else {
        format!("<p:ph type=\"{placeholder}\"/>")
    };
    format!(
        "<p:sp><p:nvSpPr><p:nvPr>{ph}</p:nvPr></p:nvSpPr>\
         <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"12700\" cy=\"12700\"/></a:xfrm></p:spPr>\
         <p:txBody><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp>"
    )
}

#[test]
fn only_the_body_placeholder_carries_speaker_text() {
    let xml = notes_xml(&format!(
        "{}{}{}",
        shape("sldImg", "Slide image"),
        shape("body", "Talk about rice"),
        shape("sldNum", "3")
    ));
    let notes = parse_notes("ppt/notesSlides/notesSlide1.xml", &xml);
    assert_eq!(notes.paragraphs, vec!["Talk about rice".to_string()]);
    assert_eq!(notes.body.len(), 1);
    assert_eq!(notes.body[0].0, 1, "the body is the second p:sp");
    assert_eq!(notes_text(&xml), "Talk about rice");
}

#[test]
fn a_plain_text_box_counts_as_notes_text() {
    let xml = notes_xml(&shape("", "Loose note"));
    let notes = parse_notes("ppt/notesSlides/notesSlide1.xml", &xml);
    assert_eq!(notes.paragraphs, vec!["Loose note".to_string()]);
    assert_eq!(notes.body.len(), 1);
}

#[test]
fn the_notes_relationship_resolves_against_the_slide_directory() {
    let rels = "<Relationships>\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout\" Target=\"../slideLayouts/slideLayout2.xml\"/>\
        <Relationship Id=\"rId9\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide\" Target=\"../notesSlides/notesSlide3.xml\"/>\
        </Relationships>";
    assert_eq!(
        notes_part(rels, "ppt/slides/slide7.xml"),
        Some("ppt/notesSlides/notesSlide3.xml".to_string())
    );
    assert_eq!(notes_part("<Relationships/>", "ppt/slides/slide7.xml"), None);
}

#[test]
fn a_retyped_note_plans_one_rewrite() {
    let xml = notes_xml(&shape("body", "Talk about rice"));
    let notes = parse_notes("ppt/notesSlides/notesSlide1.xml", &xml);
    let plan = plan_notes(&notes.body, &["Talk about beans".to_string()]);
    assert_eq!(
        plan.shapes[0].paragraphs,
        vec![ParagraphOp::Rewrite {
            index: 0,
            text: "Talk about beans".to_string()
        }]
    );
    assert_eq!(plan.preserved, 0);
    assert_eq!(plan.re_emitted, 1);
    assert!(!plan.structure_mismatch);
}

#[test]
fn an_added_note_paragraph_is_an_insert() {
    let xml = notes_xml(&shape("body", "One"));
    let notes = parse_notes("ppt/notesSlides/notesSlide1.xml", &xml);
    let plan = plan_notes(&notes.body, &["One".to_string(), "Two".to_string()]);
    assert_eq!(plan.preserved, 1);
    assert_eq!(plan.re_emitted, 1);
    assert!(plan.unanchored.is_none());
}

#[test]
fn two_body_shapes_split_the_model_lines_at_their_counts() {
    let xml = notes_xml(&format!(
        "{}{}",
        shape("body", "First shape"),
        shape("body", "Second shape")
    ));
    let notes = parse_notes("ppt/notesSlides/notesSlide1.xml", &xml);
    assert_eq!(notes.body.len(), 2);

    let plan = plan_notes(
        &notes.body,
        &["First edited".to_string(), "Second shape".to_string()],
    );
    assert_eq!(plan.shapes.len(), 1, "only the changed shape is planned");
    assert_eq!(plan.shapes[0].shape, 0);
    assert_eq!(plan.preserved, 1);
    assert_eq!(plan.re_emitted, 1);

    let mismatched = plan_notes(&notes.body, &["Only one line".to_string()]);
    assert!(mismatched.structure_mismatch);
}

#[test]
fn a_notes_page_without_a_body_cannot_anchor_new_text() {
    let plan = plan_notes(&[], &["New note".to_string()]);
    assert!(plan.insert_unanchored);
    let empty = plan_notes(&[], &[]);
    assert!(!empty.insert_unanchored);
}
