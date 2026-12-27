//! #4696 S04 — a notes body edit keeps generated date, slide-number and
//! footer placeholders, the notes master and both slide relationships intact.

use super::test_support::{
    add_part, full_deck_with_notes_master, model_with, part, raw_entry, rewrite_part, shape,
    source_of, text_box,
};
use super::{notes_master, preserve::preserve_pptx, PreservedPptx};
use crate::ooxml::notes::{notes_backlink, notes_part};

const NOTES_PART: &str = "ppt/notesSlides/notesSlide1.xml";
const NOTES_RELS: &str = "ppt/notesSlides/_rels/notesSlide1.xml.rels";
const NOTES_MASTER: &str = "ppt/notesMasters/notesMaster1.xml";
const SLIDE_PART: &str = "ppt/slides/slide1.xml";

fn placeholder_shape(id: u32, kind: &str, name: &str, body: &str) -> String {
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvSpPr/>\
         <p:nvPr><p:ph type=\"{kind}\"/></p:nvPr></p:nvSpPr>\
         <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"127000\" cy=\"127000\"/></a:xfrm></p:spPr>\
         <p:txBody><a:bodyPr/>{body}</p:txBody></p:sp>"
    )
}

fn notes_with_generated_placeholders() -> String {
    let date = placeholder_shape(
        2,
        "dt",
        "Date",
        "<a:p><a:fld id=\"{11111111-1111-1111-1111-111111111111}\" type=\"datetime1\">\
         <a:rPr lang=\"en-US\"/><a:t>2026-12-24</a:t></a:fld></a:p>",
    );
    let slide_number = placeholder_shape(
        3,
        "sldNum",
        "Slide Number",
        "<a:p><a:fld id=\"{22222222-2222-2222-2222-222222222222}\" type=\"slidenum\">\
         <a:rPr lang=\"en-US\"/><a:t>1</a:t></a:fld></a:p>",
    );
    let footer = placeholder_shape(
        4,
        "ftr",
        "Footer",
        "<a:p><a:r><a:rPr lang=\"en-US\"/><a:t>Confidential footer</a:t></a:r></a:p>",
    );
    let body = placeholder_shape(
        5,
        "body",
        "Notes",
        "<a:p><a:r><a:t>Talk about rice</a:t></a:r></a:p>",
    );
    format!(
        "<p:notes><p:cSld><p:spTree>{date}{slide_number}{footer}{body}</p:spTree></p:cSld></p:notes>"
    )
}

fn notes_relationships() -> String {
    "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
     <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster\" Target=\"../notesMasters/notesMaster1.xml\"/>\
     <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"../slides/slide1.xml\"/>\
     </Relationships>"
        .to_string()
}

fn fixture_deck() -> Vec<u8> {
    let base = full_deck_with_notes_master(
        &[&text_box(10, 20, 400, 100, &["Body"], true)],
        &[Some("Talk about rice")],
    );
    let with_placeholders = rewrite_part(&base, NOTES_PART, |_| notes_with_generated_placeholders());
    let with_relationships = rewrite_part(&with_placeholders, NOTES_RELS, |_| notes_relationships());
    let with_master_list = rewrite_part(&with_relationships, "ppt/presentation.xml", |xml| {
        xml.replace(
            "</p:sldMasterIdLst>",
            "</p:sldMasterIdLst>\
             <p:notesMasterIdLst><p:notesMasterId r:id=\"rId3\"/></p:notesMasterIdLst>",
        )
    });
    rewrite_part(&with_master_list, NOTES_MASTER, |_| {
        "<p:notesMaster><p:cSld><p:spTree><p:sp><p:nvSpPr>\
         <p:cNvPr id=\"2\" name=\"Master marker\"/><p:cNvSpPr/>\
         <p:nvPr><p:ph type=\"body\"/></p:nvPr></p:nvSpPr><p:spPr/>\
         <p:txBody><a:bodyPr/><a:p><a:r><a:t>Master marker</a:t></a:r></a:p></p:txBody>\
         </p:sp></p:spTree></p:cSld></p:notesMaster>"
            .to_string()
    })
}

#[test]
fn editing_notes_body_keeps_dt_sld_num_ftr_master_and_backlink_untouched() {
    let original = fixture_deck();
    let original_before = original.clone();
    let original_notes = part(&original, NOTES_PART);
    for marker in [
        "<p:ph type=\"dt\"/>",
        "<p:ph type=\"sldNum\"/>",
        "<p:ph type=\"ftr\"/>",
        "2026-12-24",
        "<a:t>1</a:t>",
        "Confidential footer",
    ] {
        assert!(original_notes.contains(marker), "fixture lacks {marker}: {original_notes}");
    }

    let source = source_of(&original);
    assert!(
        source.slides[0]
            .notes
            .as_ref()
            .is_some_and(|notes| notes.invalid.is_none()),
        "fixture notes page must be valid: {:?}",
        source.slides[0].notes
    );

    let patched = match preserve_pptx(
        &original,
        &source,
        &[model_with(
            vec![shape(&["Body"], (10.0, 20.0, 400.0, 100.0))],
            &["Talk about beans"],
        )],
    )
    .expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert_eq!(report.preserved, 1, "the slide text is untouched");
            assert_eq!(report.re_emitted, 1);
            assert_eq!(report.slides_patched, 1);
            assert!(report.warnings.is_empty(), "{report:?}");
            bytes
        }
        other => panic!("a notes body edit must patch only the notes part: {other:?}"),
    };
    assert_eq!(original, original_before, "preserve must not mutate its input");

    let patched_notes = part(&patched, NOTES_PART);
    assert_eq!(
        patched_notes,
        original_notes.replace("Talk about rice", "Talk about beans"),
        "only the notes body run may change"
    );
    for marker in [
        "<p:ph type=\"dt\"/>",
        "<p:ph type=\"sldNum\"/>",
        "<p:ph type=\"ftr\"/>",
        "2026-12-24",
        "<a:t>1</a:t>",
        "Confidential footer",
    ] {
        assert!(patched_notes.contains(marker), "generated placeholder lost {marker}: {patched_notes}");
    }
    assert!(!patched_notes.contains("Talk about rice"), "{patched_notes}");

    for untouched in [
        NOTES_MASTER,
        NOTES_RELS,
        "ppt/slides/_rels/slide1.xml.rels",
        "ppt/_rels/presentation.xml.rels",
        "ppt/presentation.xml",
        "[Content_Types].xml",
    ] {
        assert_eq!(
            raw_entry(&patched, untouched),
            raw_entry(&original, untouched),
            "{untouched} must stay byte-identical"
        );
    }
    assert!(part(&patched, NOTES_MASTER).contains("Master marker"));

    let slide_rels = part(&patched, "ppt/slides/_rels/slide1.xml.rels");
    assert_eq!(
        notes_part(&slide_rels, SLIDE_PART),
        Some(NOTES_PART.to_string()),
        "slide still finds its notes page"
    );
    let notes_rels = part(&patched, NOTES_RELS);
    assert!(
        notes_backlink(&notes_rels, NOTES_PART, SLIDE_PART),
        "notes page still links back to its slide: {notes_rels}"
    );
    assert!(
        notes_rels.contains("relationships/notesMaster")
            && notes_rels.contains("notesMasters/notesMaster1.xml"),
        "notes page still links to its master: {notes_rels}"
    );
    let presentation_rels = part(&patched, "ppt/_rels/presentation.xml.rels");
    assert!(
        presentation_rels.contains("relationships/notesMaster")
            && presentation_rels.contains("notesMasters/notesMaster1.xml"),
        "presentation still links the notes master: {presentation_rels}"
    );
    assert!(
        part(&patched, "ppt/presentation.xml").contains("<p:notesMasterId r:id=\"rId3\"/>"),
        "presentation still lists the notes master"
    );
    assert_eq!(
        notes_master(&patched).expect("notes master lookup"),
        Some(NOTES_MASTER.to_string())
    );

    let reopened = crate::ooxml::load_pptx_preserving(&patched).expect("reopen preserving");
    let notes = reopened.slides[0].notes.as_ref().expect("reopened notes page");
    assert!(notes.invalid.is_none(), "{:?}", notes.invalid);
    assert_eq!(notes.paragraphs, vec!["Talk about beans".to_string()]);
    let editor = crate::pptx::load_pptx(&patched).expect("reopen editor model");
    assert_eq!(editor.slides[0].notes.as_deref(), Some("Talk about beans"));
}


#[test]
fn one_notes_edit_leaves_slide_text_other_notes_and_narration_media_identical() {
    let base = full_deck_with_notes_master(
        &[
            &text_box(10, 20, 400, 100, &["Body one"], true),
            &text_box(10, 20, 400, 100, &["Body two"], true),
        ],
        &[Some("Talk about rice"), Some("Keep other notes")],
    );
    let media_part = "ppt/media/narration.m4a";
    let with_media = add_part(&base, media_part, "narration audio bytes");
    let slide_one_rels = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide\" Target=\"../notesSlides/notesSlide1.xml\"/>\
        <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/audio\" Target=\"../media/narration.m4a\"/>\
        </Relationships>";
    let original = rewrite_part(
        &with_media,
        "ppt/slides/_rels/slide1.xml.rels",
        |_| slide_one_rels.to_string(),
    );
    let source = source_of(&original);
    let model = [
        model_with(
            vec![shape(&["Body one"], (10.0, 20.0, 400.0, 100.0))],
            &["Talk about beans"],
        ),
        model_with(
            vec![shape(&["Body two"], (10.0, 20.0, 400.0, 100.0))],
            &["Keep other notes"],
        ),
    ];
    let patched = match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{report:?}");
            assert_eq!(report.slides_patched, 1, "only the selected notes page changes");
            bytes
        }
        other => panic!("editing one notes body must patch: {other:?}"),
    };
    assert_eq!(
        part(&patched, NOTES_PART),
        part(&original, NOTES_PART).replace("Talk about rice", "Talk about beans")
    );
    for untouched in [
        SLIDE_PART,
        "ppt/slides/slide2.xml",
        "ppt/notesSlides/notesSlide2.xml",
        NOTES_RELS,
        "ppt/slides/_rels/slide2.xml.rels",
        "ppt/notesSlides/_rels/notesSlide2.xml.rels",
        "ppt/slides/_rels/slide1.xml.rels",
        NOTES_MASTER,
        media_part,
    ] {
        assert_eq!(
            raw_entry(&patched, untouched),
            raw_entry(&original, untouched),
            "{untouched} must stay byte-identical"
        );
    }
    assert_eq!(part(&patched, media_part), "narration audio bytes");
    let reopened = crate::ooxml::load_pptx_preserving(&patched).expect("cold reopen");
    assert_eq!(reopened.slides[0].texts, vec!["Body one".to_string()]);
    assert_eq!(reopened.slides[1].texts, vec!["Body two".to_string()]);
    assert_eq!(
        reopened.slides[0].notes.as_ref().map(|notes| notes.paragraphs.clone()),
        Some(vec!["Talk about beans".to_string()])
    );
    assert_eq!(
        reopened.slides[1].notes.as_ref().map(|notes| notes.paragraphs.clone()),
        Some(vec!["Keep other notes".to_string()])
    );
}
