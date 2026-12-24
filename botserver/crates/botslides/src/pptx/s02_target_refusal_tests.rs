//! S02 #4694 — targeted refusals for non-editable targets and master-inherited
//! title safety. These fixtures keep the preserve path from silently dropping,
//! replacing or globally rewriting content the run patch cannot address.

use super::model::model_slides;
use super::preserve::{preserve_pptx, PreservedPptx};
use super::test_support::{
    add_part, full_deck, model, part, raw_entry, rewrite_part, shape, source_of, text_box,
};
use super::load_pptx;
use crate::types::{ImageCrop, PptxPatchWarning, TextRunSelection};

const SLIDE1: &str = "ppt/slides/slide1.xml";
const SLIDE_RELS: &str = "ppt/slides/_rels/slide1.xml.rels";
const MASTER: &str = "ppt/slideMasters/slideMaster1.xml";
const LAYOUT: &str = "ppt/slideLayouts/slideLayout1.xml";
const LAYOUT_RELS: &str = "ppt/slideLayouts/_rels/slideLayout1.xml.rels";

fn picture_deck() -> Vec<u8> {
    let picture = concat!(
        "<p:pic><p:nvPicPr><p:cNvPr id=\"8\" name=\"Picture\"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr>",
        "<p:blipFill><a:blip r:embed=\"rIdImg\"/></p:blipFill>",
        "<p:spPr><a:xfrm><a:off x=\"127000\" y=\"254000\"/>",
        "<a:ext cx=\"381000\" cy=\"254000\"/></a:xfrm></p:spPr></p:pic>"
    );
    let body = format!("{}{}", text_box(10, 20, 400, 100, &["Title"], true), picture);
    let base = full_deck(&[&body], &[None]);
    let rels = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rIdImg\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/image1.png\"/>\
        </Relationships>";
    let with_rels = add_part(&base, SLIDE_RELS, rels);
    add_part(&with_rels, "ppt/media/image1.png", "not-a-real-png")
}

fn assert_refused(original: &[u8], model: &[super::ModelSlide], expected: &str) {
    match preserve_pptx(original, &source_of(original), model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), expected);
            assert_eq!(report.slides_patched, 0);
        }
        other => panic!("expected refusal {expected}, got {other:?}"),
    }
}

#[test]
fn image_content_edits_are_refused_instead_of_kept_stale() {
    let original = picture_deck();
    let original_bytes = original.clone();
    let imported = load_pptx(&original).expect("import picture deck");
    let untouched = model_slides(&imported);
    match preserve_pptx(&original, &source_of(&original), &untouched).expect("untouched") {
        PreservedPptx::Unchanged(bytes, report) => {
            assert_eq!(bytes, original);
            assert!(report.warnings.is_empty(), "{report:?}");
        }
        other => panic!("an untouched picture deck must stay unchanged: {other:?}"),
    }

    let mut cropped = imported.clone();
    let image = cropped.slides[0]
        .elements
        .iter_mut()
        .find(|element| element.element_type == "image")
        .expect("image element");
    image.content.crop = Some(ImageCrop {
        left: 0.1,
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
    });
    assert_refused(
        &original,
        &model_slides(&cropped),
        "picture_transform_unsupported",
    );

    let mut replaced = imported.clone();
    let image = replaced.slides[0]
        .elements
        .iter_mut()
        .find(|element| element.element_type == "image")
        .expect("image element");
    image.content.src = Some("data:image/png;base64,AAAA".to_string());
    assert_refused(
        &original,
        &model_slides(&replaced),
        "picture_transform_unsupported",
    );

    let mut moved = imported.clone();
    let image = moved.slides[0]
        .elements
        .iter_mut()
        .find(|element| element.element_type == "image")
        .expect("image element");
    image.x += 25.0;
    assert_refused(
        &original,
        &model_slides(&moved),
        "picture_transform_unsupported",
    );
    assert_eq!(original, original_bytes, "input package must not be mutated");
}

fn smartart_deck() -> Vec<u8> {
    let diagram = concat!(
        "<p:graphicFrame><p:xfrm><a:off x=\"1270000\" y=\"508000\"/>",
        "<a:ext cx=\"3810000\" cy=\"1905000\"/></p:xfrm>",
        "<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\">",
        "<dgm:relIds/></a:graphicData></a:graphic></p:graphicFrame>"
    );
    let body = format!("{}{}", text_box(10, 20, 400, 100, &["Title"], true), diagram);
    full_deck(&[&body], &[None])
}

#[test]
fn smartart_and_unsupported_target_edits_are_refused() {
    let original = smartart_deck();
    let imported = load_pptx(&original).expect("import smartart deck");
    assert!(
        imported.slides[0]
            .elements
            .iter()
            .any(|element| element.element_type == "unsupported"),
        "fixture must import the diagram as an unsupported target"
    );
    match preserve_pptx(&original, &source_of(&original), &model_slides(&imported))
        .expect("untouched preserve")
    {
        PreservedPptx::Unchanged(bytes, report) => {
            assert_eq!(bytes, original);
            assert!(report.warnings.is_empty(), "{report:?}");
        }
        other => panic!("an untouched smartart deck must stay unchanged: {other:?}"),
    }

    let mut text_edit = imported.clone();
    let target = text_edit.slides[0]
        .elements
        .iter_mut()
        .find(|element| element.element_type == "unsupported")
        .expect("unsupported target");
    target.content.text = Some("SmartArt edited".to_string());
    match preserve_pptx(
        &original,
        &source_of(&original),
        &model_slides(&text_edit),
    )
    .expect("preserve")
    {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "unsupported_target_edited");
            assert!(
                matches!(
                    report.warnings.as_slice(),
                    [PptxPatchWarning::UnsupportedTargetEdited { slide: 0, kind }]
                        if kind.as_str() == "unsupported"
                ),
                "{report:?}"
            );
        }
        other => panic!("smartart text edit must refuse: {other:?}"),
    }

    let mut moved = imported.clone();
    let target = moved.slides[0]
        .elements
        .iter_mut()
        .find(|element| element.element_type == "unsupported")
        .expect("unsupported target");
    target.x += 40.0;
    assert_refused(
        &original,
        &model_slides(&moved),
        "unsupported_target_edited",
    );

    let mut deleted = imported.clone();
    deleted.slides[0]
        .elements
        .retain(|element| element.element_type != "unsupported");
    assert_refused(&original, &model_slides(&deleted), "element_removed");

    let mut converted = imported.clone();
    let target = converted.slides[0]
        .elements
        .iter_mut()
        .find(|element| element.element_type == "unsupported")
        .expect("unsupported target");
    target.element_type = "text".to_string();
    target.content.text = Some("Fake editable text".to_string());
    assert_refused(
        &original,
        &model_slides(&converted),
        "element_removed",
    );
}

fn grouped_deck_with_duplicate_ids() -> Vec<u8> {
    let first = text_box(10, 20, 400, 100, &["Grouped one"], true).replace(
        "<p:sp><p:nvSpPr>",
        "<p:sp><p:nvSpPr><p:cNvPr id=\"7\" name=\"Grouped one\"/>",
    );
    let second = text_box(10, 140, 400, 100, &["Grouped two"], true).replace(
        "<p:sp><p:nvSpPr>",
        "<p:sp><p:nvSpPr><p:cNvPr id=\"7\" name=\"Grouped two\"/>",
    );
    let group = format!(
        "<p:grpSp><p:nvGrpSpPr><p:cNvPr id=\"10\" name=\"Group\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\
         <p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"127000\" cy=\"127000\"/>\
         <a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"127000\" cy=\"127000\"/></a:xfrm></p:grpSpPr>\
         {first}{second}</p:grpSp>"
    );
    full_deck(&[&group], &[None])
}

#[test]
fn ambiguous_grouped_targets_with_duplicate_ids_are_refused() {
    let original = grouped_deck_with_duplicate_ids();
    let imported = load_pptx(&original).expect("import grouped deck");
    let mut model = model_slides(&imported);
    assert_eq!(model[0].shapes.len(), 2);
    model[0].shapes[1].paragraphs = vec!["Grouped edited".to_string()];
    match preserve_pptx(&original, &source_of(&original), &model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "shape_identity_ambiguous");
            assert_eq!(report.slides_patched, 0);
        }
        other => panic!("duplicate ids inside a group must refuse: {other:?}"),
    }
    let xml = part(&original, SLIDE1);
    assert!(xml.contains("<p:grpSp>"), "{xml}");
    assert!(xml.contains("Grouped one") && xml.contains("Grouped two"), "{xml}");
}

#[test]
fn a_selected_run_cannot_bypass_the_field_refusal() {
    let body = text_box(10, 20, 400, 100, &["1"], true).replace(
        "<a:p><a:r><a:t>1</a:t></a:r></a:p>",
        "<a:p><a:fld id=\"{GUID}\" type=\"slidenum\"><a:rPr/><a:t>1</a:t></a:fld></a:p>",
    );
    let original = full_deck(&[&body], &[None]);
    let mut edited = model(vec![shape(&["2"], (10.0, 20.0, 400.0, 100.0))]);
    edited.shapes[0].run_selection = Some(TextRunSelection { paragraph: 0, run: 0 });
    assert_refused(
        &original,
        &[edited],
        "paragraph_field_unsupported",
    );
}

fn inherited_title_deck(with_slide_run: bool) -> Vec<u8> {
    let base = full_deck(&[&text_box(10, 20, 400, 100, &["seed"], true)], &[None]);
    let master = r##"<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
<p:cSld name="Master"><p:spTree>
<p:sp><p:nvSpPr><p:cNvPr id="5" name="Master Title"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>
<p:spPr><a:xfrm><a:off x="1016000" y="635000"/><a:ext cx="10160000" cy="1270000"/></a:xfrm></p:spPr>
<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Master title text</a:t></a:r></a:p></p:txBody></p:sp>
</p:spTree></p:cSld>
<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
<p:txStyles><p:titleStyle><a:lvl1pPr algn="ctr"><a:defRPr sz="3600" b="1"><a:solidFill><a:srgbClr val="112233"/></a:solidFill><a:latin typeface="Aptos Display"/></a:defRPr></a:lvl1pPr></p:titleStyle></p:txStyles>
</p:sldMaster>"##;
    let layout = r##"<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" type="title">
<p:cSld name="Title"><p:spTree>
<p:sp><p:nvSpPr><p:cNvPr id="2" name="Layout Title"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>
<p:spPr><a:xfrm><a:off x="1016000" y="635000"/><a:ext cx="10160000" cy="1270000"/></a:xfrm></p:spPr>
<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Layout title text</a:t></a:r></a:p></p:txBody></p:sp>
</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"##;
    let run = if with_slide_run {
        "<a:p><a:r><a:t>Inherited title</a:t></a:r></a:p>"
    } else {
        "<a:p/>"
    };
    let slide = format!(
        r##"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
<p:cSld><p:spTree>
<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr>
<p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/>{run}</p:txBody></p:sp>
</p:spTree></p:cSld></p:sld>"##
    );
    let layout_rels = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"../slideMasters/slideMaster1.xml\"/>\
        </Relationships>";
    let slide_rels = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/>\
        </Relationships>";
    let bytes = rewrite_part(&base, MASTER, |_| master.to_string());
    let bytes = add_part(&bytes, LAYOUT, layout);
    let bytes = add_part(&bytes, LAYOUT_RELS, layout_rels);
    let bytes = add_part(&bytes, SLIDE_RELS, slide_rels);
    rewrite_part(&bytes, SLIDE1, |_| slide)
}

#[test]
fn editing_an_inherited_title_patches_only_the_slide_target() {
    let original = inherited_title_deck(true);
    let imported = load_pptx(&original).expect("import inherited title deck");
    let title = imported.slides[0]
        .elements
        .iter()
        .find(|element| element.content.text.as_deref() == Some("Inherited title"))
        .expect("title element");
    assert!(
        title.style.font_weight.as_deref() == Some("bold"),
        "fixture title must resolve master style, got {:?}",
        title.style
    );

    let mut edited = imported;
    let title = edited.slides[0]
        .elements
        .iter_mut()
        .find(|element| element.content.text.as_deref() == Some("Inherited title"))
        .expect("title element");
    title.content.text = Some("Edited inherited title".to_string());
    let model = model_slides(&edited);
    let protected = [
        MASTER,
        LAYOUT,
        LAYOUT_RELS,
        SLIDE_RELS,
        "ppt/presentation.xml",
        "ppt/_rels/presentation.xml.rels",
        "[Content_Types].xml",
    ];
    let before: Vec<Vec<u8>> = protected
        .iter()
        .map(|name| raw_entry(&original, *name))
        .collect();

    let patched = match preserve_pptx(&original, &source_of(&original), &model).expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{report:?}");
            assert_eq!(report.slides_patched, 1);
            bytes
        }
        other => panic!("editing an inherited title must patch the slide: {other:?}"),
    };
    let slide = part(&patched, SLIDE1);
    assert!(slide.contains("<a:t>Edited inherited title</a:t>"), "{slide}");
    for (name, original_bytes) in protected.iter().zip(before) {
        assert_eq!(
            raw_entry(&patched, *name),
            original_bytes,
            "{name} must stay byte-identical; a slide title edit must never become a master edit"
        );
    }
    let reopened = load_pptx(&patched).expect("cold reopen");
    assert!(reopened.slides[0]
        .elements
        .iter()
        .any(|element| element.content.text.as_deref() == Some("Edited inherited title")));
}

#[test]
fn an_empty_title_placeholder_cannot_be_overwritten_through_the_master() {
    let original = inherited_title_deck(false);
    let imported = load_pptx(&original).expect("import empty inherited title deck");
    let mut model = model_slides(&imported);
    assert_eq!(model[0].shapes.len(), 1);
    assert!(model[0].shapes[0].paragraphs.is_empty());
    model[0].shapes[0].paragraphs = vec!["Attempted local title".to_string()];
    let master_before = raw_entry(&original, MASTER);
    let layout_before = raw_entry(&original, LAYOUT);

    match preserve_pptx(&original, &source_of(&original), &model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "paragraph_insert_unanchored");
            assert_eq!(report.slides_patched, 0);
        }
        other => panic!("an empty inherited title target must refuse: {other:?}"),
    }
    assert_eq!(raw_entry(&original, MASTER), master_before);
    assert_eq!(raw_entry(&original, LAYOUT), layout_before);
    assert!(part(&original, MASTER).contains("Master title text"));
    assert!(part(&original, LAYOUT).contains("Layout title text"));
}
