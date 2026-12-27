//! S02 #4694 — explicit model/API run selection through the preserve path.

use super::model::model_slides;
use super::preserve::{preserve_pptx, PreservedPptx};
use super::test_support::{full_deck, part, raw_entry, source_of, text_box};
use super::load_pptx;
use crate::types::TextRunSelection;

fn two_run_body(prefix: &str, suffix: &str) -> String {
    let source = format!("{prefix}{suffix}");
    let paragraphs = [source.as_str()];
    text_box(10, 20, 400, 100, &paragraphs, true).replace(
        &format!("<a:p><a:r><a:t>{source}</a:t></a:r></a:p>"),
        &format!(
            "<a:p><a:r><a:rPr b=\"1\" lang=\"en-US\"/><a:t>{prefix}</a:t></a:r>\
             <a:r><a:rPr i=\"1\"/><a:t>{suffix}</a:t></a:r></a:p>"
        ),
    )
}

#[test]
fn explicit_run_selection_patches_only_the_selected_slide_and_run() {
    let original = full_deck(
        &[&two_run_body("Bold ", "Q1"), &two_run_body("Bold ", "Q1")],
        &[None, None],
    );
    let source = source_of(&original);

    let imported = load_pptx(&original).expect("import");
    let unaddressed = model_slides(&imported);
    match preserve_pptx(&original, &source, &unaddressed).expect("preserve") {
        PreservedPptx::Unchanged(_, _) => {}
        other => panic!("an unedited model must stay unchanged: {other:?}"),
    }

    let mut edited = imported;
    let target = edited.slides[1]
        .elements
        .iter_mut()
        .find(|element| element.content.text.as_deref() == Some("Bold Q1"))
        .expect("second slide text element");
    target.content.text = Some("Bold Q2".to_string());
    target.content.text_run = Some(TextRunSelection::single(0, 1));
    let model = model_slides(&edited);

    let patched = match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert_eq!(report.preserved, 1, "the first slide paragraph stays preserved");
            assert_eq!(report.warnings.len(), 0, "{report:?}");
            bytes
        }
        other => panic!("explicit run selection must patch: {other:?}"),
    };
    let slide2 = part(&patched, "ppt/slides/slide2.xml");
    assert!(slide2.contains("<a:t>Bold </a:t>"), "{slide2}");
    assert!(slide2.contains("<a:t>Q2</a:t>"), "{slide2}");
    assert!(slide2.contains("<a:rPr b=\"1\" lang=\"en-US\"/>"), "{slide2}");
    assert!(slide2.contains("<a:rPr i=\"1\"/>"), "{slide2}");
    assert_eq!(slide2.matches("<a:r>").count(), 2, "{slide2}");
    assert_eq!(
        raw_entry(&patched, "ppt/slides/slide1.xml"),
        raw_entry(&original, "ppt/slides/slide1.xml"),
        "the first slide stays byte-identical"
    );
    assert_eq!(
        raw_entry(&patched, "ppt/presentation.xml"),
        raw_entry(&original, "ppt/presentation.xml")
    );
}

#[test]
fn ambiguous_boundary_edit_requires_the_model_selection_and_is_then_accepted() {
    let original = full_deck(&[&two_run_body("Bold ", "plain")], &[None]);
    let source = source_of(&original);
    let mut imported = load_pptx(&original).expect("import");
    let target = imported.slides[0]
        .elements
        .iter_mut()
        .find(|element| element.content.text.as_deref() == Some("Bold plain"))
        .expect("text element");
    target.content.text = Some("Bold Xplain".to_string());
    target.content.text_run = None;

    let unaddressed = model_slides(&imported);
    match preserve_pptx(&original, &source, &unaddressed).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "run_formatting_unsupported");
        }
        other => panic!("boundary ambiguity without selection must refuse: {other:?}"),
    }

    let target = imported.slides[0]
        .elements
        .iter_mut()
        .find(|element| element.content.text.as_deref() == Some("Bold Xplain"))
        .expect("edited text element");
    target.content.text_run = Some(TextRunSelection::single(0, 0));
    let selected = model_slides(&imported);
    let patched = match preserve_pptx(&original, &source, &selected).expect("preserve") {
        PreservedPptx::Patched(bytes, _) => bytes,
        other => panic!("explicit first-run selection must patch: {other:?}"),
    };
    let slide = part(&patched, "ppt/slides/slide1.xml");
    assert!(slide.contains("<a:t>Bold X</a:t>"), "{slide}");
    assert!(slide.contains("<a:t>plain</a:t>"), "{slide}");
}

#[test]
fn out_of_range_model_selection_is_refused_by_the_planner() {
    let original = full_deck(&[&two_run_body("Bold ", "plain")], &[None]);
    let source = source_of(&original);
    let mut model = model_slides(&load_pptx(&original).expect("import"));
    model[0].shapes[0].paragraphs = vec!["Bold Xplain".to_string()];
    model[0].shapes[0].run_selection = Some(TextRunSelection::single(0, 5));
    match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "run_formatting_unsupported");
            assert_eq!(report.slides_patched, 0);
        }
        other => panic!("out-of-range run selection must refuse: {other:?}"),
    }
}


fn titled_text_box(id: u32, name: &str, text: &str, y: i64) -> String {
    text_box(10, y, 400, 100, &[text], true).replace(
        "<p:sp><p:nvSpPr>",
        &format!("<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/>"),
    )
}

fn three_run_body(prefix: &str, middle: &str, suffix: &str) -> String {
    let source = format!("{prefix}{middle}{suffix}");
    let paragraphs = [source.as_str()];
    text_box(10, 20, 400, 100, &paragraphs, true).replace(
        &format!("<a:p><a:r><a:t>{source}</a:t></a:r></a:p>"),
        &format!(
            "<a:p><a:r><a:rPr b=\"1\" lang=\"en-US\"/><a:t>{prefix}</a:t></a:r>\
             <a:r><a:rPr b=\"1\"><a:solidFill><a:srgbClr val=\"0066CC\"/></a:solidFill></a:rPr><a:t>{middle}</a:t></a:r>\
             <a:r><a:rPr i=\"1\"/><a:t>{suffix}</a:t></a:r></a:p>"
        ),
    )
}

#[test]
fn cross_run_selection_preserves_styles_and_noop_save_is_byte_stable() {
    let original = full_deck(&[&three_run_body("Net ", "sales", " 2026")], &[None]);
    let source = source_of(&original);
    let mut imported = load_pptx(&original).expect("import");
    let target = imported.slides[0]
        .elements
        .iter_mut()
        .find(|element| element.content.text.as_deref() == Some("Net sales 2026"))
        .expect("three-run text element");
    target.content.text = Some("New les 2026".to_string());
    target.content.text_run = Some(TextRunSelection::range(0, 0, 1, 2, 6, "w ", Some(7)));
    let model = model_slides(&imported);
    let patched = match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{report:?}");
            assert_eq!(report.re_emitted, 1);
            assert_eq!(report.slides_patched, 1);
            bytes
        }
        other => panic!("cross-run range selection must patch: {other:?}"),
    };
    let slide = part(&patched, "ppt/slides/slide1.xml");
    assert!(slide.contains("<a:t>New </a:t>"), "{slide}");
    assert!(slide.contains("<a:t>les</a:t>"), "{slide}");
    assert!(slide.contains("<a:t> 2026</a:t>"), "{slide}");
    assert_eq!(slide.matches("<a:r>").count(), 3, "{slide}");
    assert!(slide.contains("<a:rPr b=\"1\" lang=\"en-US\"/>"), "{slide}");
    assert!(slide.contains("<a:srgbClr val=\"0066CC\"/>"), "{slide}");
    assert!(slide.contains("<a:rPr i=\"1\"/>"), "{slide}");

    let reopened = load_pptx(&patched).expect("reopen patched deck");
    let unchanged_model = model_slides(&reopened);
    match preserve_pptx(&patched, &source_of(&patched), &unchanged_model).expect("no-op") {
        PreservedPptx::Unchanged(bytes, report) => {
            assert!(report.warnings.is_empty(), "{report:?}");
            assert_eq!(bytes, patched, "a second no-op save must keep the bytes stable");
        }
        other => panic!("second no-op save must stay unchanged: {other:?}"),
    }
}

#[test]
fn cross_run_selection_handles_accented_emoji_and_escaped_text() {
    let original = full_deck(&[&three_run_body("Café 😀 ", "sales", " 2026")], &[None]);
    let source = source_of(&original);
    let mut imported = load_pptx(&original).expect("import");
    let target = imported.slides[0]
        .elements
        .iter_mut()
        .find(|element| {
            element.content.text.as_deref() == Some("Café 😀 sales 2026")
        })
        .expect("accented emoji text element");
    target.content.text = Some("Café &<β>les 2026".to_string());
    target.content.text_run = Some(TextRunSelection::range(0, 0, 1, 5, 10, "&<β>", None));
    let model = model_slides(&imported);
    let patched = match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{report:?}");
            bytes
        }
        other => panic!("accented emoji range selection must patch: {other:?}"),
    };
    let slide = part(&patched, "ppt/slides/slide1.xml");
    assert!(slide.contains("<a:t>Café &amp;&lt;β&gt;</a:t>"), "{slide}");
    assert!(slide.contains("<a:t>les</a:t>"), "{slide}");
    assert!(slide.contains("<a:t> 2026</a:t>"), "{slide}");
    assert_eq!(slide.matches("<a:r>").count(), 3, "{slide}");
}

#[test]
fn cross_run_selection_refuses_split_surrogate_bad_anchor_field_link_and_break() {
    let original = full_deck(&[&three_run_body("A😀B", "CD", " 2026")], &[None]);
    let source = source_of(&original);
    let original_slide = part(&original, "ppt/slides/slide1.xml");
    let mut imported = load_pptx(&original).expect("import");
    let target = imported.slides[0]
        .elements
        .iter_mut()
        .find(|element| element.content.text.as_deref() == Some("A😀BCD 2026"))
        .expect("emoji text element");
    target.content.text = Some("AXD 2026".to_string());
    // UTF-16 offset 2 splits the emoji surrogate pair.
    target.content.text_run = Some(TextRunSelection::range(0, 0, 1, 2, 5, "X", None));
    match preserve_pptx(&original, &source, &model_slides(&imported)).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "run_formatting_unsupported");
            assert_eq!(report.slides_patched, 0);
        }
        other => panic!("split surrogate must refuse: {other:?}"),
    }
    let mut lost = imported.clone();
    let lost_target = lost.slides[0]
        .elements
        .iter_mut()
        .find(|element| element.content.text.as_deref() == Some("A😀BCD 2026"))
        .expect("text element");
    lost_target.content.text = Some("AXD 2026".to_string());
    lost_target.content.text_run = Some(TextRunSelection::range(0, 0, 9, 1, 5, "X", None));
    match preserve_pptx(&original, &source, &model_slides(&lost)).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "run_formatting_unsupported");
            assert_eq!(report.slides_patched, 0);
        }
        other => panic!("lost run anchor must refuse: {other:?}"),
    }
    assert_eq!(part(&original, "ppt/slides/slide1.xml"), original_slide);

    let link_body = text_box(10, 20, 400, 100, &["Net sales"], true).replace(
        "<a:p><a:r><a:t>Net sales</a:t></a:r></a:p>",
        "<a:p><a:r><a:rPr b=\"1\"/><a:t>Net </a:t></a:r>\
         <a:r><a:rPr><a:hlinkClick r:id=\"rId7\"/></a:rPr><a:t>sales</a:t></a:r></a:p>",
    );
    let link_deck = full_deck(&[&link_body], &[None]);
    let mut link_model = model_slides(&load_pptx(&link_deck).expect("import link deck"));
    link_model[0].shapes[0].paragraphs = vec!["New les".to_string()];
    link_model[0].shapes[0].run_selection =
        Some(TextRunSelection::range(0, 0, 1, 2, 6, "w ", None));
    match preserve_pptx(&link_deck, &source_of(&link_deck), &link_model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "run_formatting_unsupported");
        }
        other => panic!("link crossing selection must refuse: {other:?}"),
    }

    let break_body = text_box(10, 20, 400, 100, &["Net sales"], true).replace(
        "<a:p><a:r><a:t>Net sales</a:t></a:r></a:p>",
        "<a:p><a:r><a:rPr b=\"1\"/><a:t>Net </a:t></a:r>\
         <a:br/><a:r><a:rPr/><a:t>sales</a:t></a:r></a:p>",
    );
    let break_deck = full_deck(&[&break_body], &[None]);
    let mut break_model = model_slides(&load_pptx(&break_deck).expect("import break deck"));
    break_model[0].shapes[0].paragraphs = vec!["New les".to_string()];
    break_model[0].shapes[0].run_selection =
        Some(TextRunSelection::range(0, 0, 1, 2, 6, "w ", None));
    match preserve_pptx(&break_deck, &source_of(&break_deck), &break_model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "run_formatting_unsupported");
        }
        other => panic!("line break crossing selection must refuse: {other:?}"),
    }
}

#[test]
fn single_run_range_inside_link_preserves_hyperlink() {
    let link_body = text_box(10, 20, 400, 100, &["Net sales"], true).replace(
        "<a:p><a:r><a:t>Net sales</a:t></a:r></a:p>",
        "<a:p><a:r><a:rPr b=\"1\"/><a:t>Net </a:t></a:r>\
         <a:r><a:rPr><a:hlinkClick r:id=\"rId7\"/></a:rPr><a:t>sales</a:t></a:r></a:p>",
    );
    let link_deck = full_deck(&[&link_body], &[None]);
    let mut link_model = model_slides(&load_pptx(&link_deck).expect("import link deck"));
    link_model[0].shapes[0].paragraphs = vec!["Net Sles".to_string()];
    link_model[0].shapes[0].run_selection =
        Some(TextRunSelection::range(0, 1, 1, 4, 6, "S", None));
    let patched = match preserve_pptx(&link_deck, &source_of(&link_deck), &link_model)
        .expect("preserve single-run range")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{report:?}");
            bytes
        }
        other => panic!("single-run range inside link must patch: {other:?}"),
    };
    let slide = part(&patched, "ppt/slides/slide1.xml");
    assert!(slide.contains("<a:t>Net </a:t>"), "{slide}");
    assert!(slide.contains("<a:t>Sles</a:t>"), "{slide}");
    assert!(slide.contains("<a:hlinkClick r:id=\"rId7\"/>"), "{slide}");
}

#[test]
fn same_shape_id_on_two_slides_and_identical_titles_edit_only_the_target() {
    let first = titled_text_box(4, "Title", "First slide Q1", 20);
    let second = format!(
        "{}{}",
        titled_text_box(4, "Title", "Q1", 20),
        titled_text_box(5, "Title", "Q1", 140)
    );
    let original = full_deck(&[&first, &second], &[None, None]);
    let source = source_of(&original);
    let untouched_parts = [
        "ppt/slides/slide1.xml",
        "ppt/presentation.xml",
        "ppt/_rels/presentation.xml.rels",
        "ppt/slideMasters/slideMaster1.xml",
        "[Content_Types].xml",
    ];
    let original_parts: Vec<Vec<u8>> = untouched_parts
        .iter()
        .map(|part_name| raw_entry(&original, *part_name))
        .collect();

    let mut model = model_slides(&load_pptx(&original).expect("import"));
    assert_eq!(model.len(), 2);
    assert_eq!(model[1].shapes.len(), 2);
    model[1].shapes[1].paragraphs = vec!["Q2".to_string()];

    let patched = match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{report:?}");
            assert_eq!(report.re_emitted, 1);
            assert_eq!(report.slides_patched, 1);
            bytes
        }
        other => panic!("two identically titled shapes must patch: {other:?}"),
    };
    let slide2 = part(&patched, "ppt/slides/slide2.xml");
    assert_eq!(slide2.matches("<a:t>Q1</a:t>").count(), 1, "{slide2}");
    assert_eq!(slide2.matches("<a:t>Q2</a:t>").count(), 1, "{slide2}");
    assert!(!slide2.contains("First slide Q1"), "{slide2}");
    for (part_name, before) in untouched_parts.iter().zip(original_parts) {
        assert_eq!(raw_entry(&patched, *part_name), before, "{part_name} must stay identical");
    }

    let reopened = crate::ooxml::load_pptx_preserving(&patched).expect("cold reopen");
    assert_eq!(
        reopened.slides[0].shapes.iter().map(|shape| shape.id).collect::<Vec<_>>(),
        vec![Some(4)]
    );
    assert_eq!(
        reopened.slides[1].shapes.iter().map(|shape| shape.id).collect::<Vec<_>>(),
        vec![Some(4), Some(5)]
    );
    assert_eq!(reopened.slides[0].texts, vec!["First slide Q1".to_string()]);
    assert_eq!(
        reopened.slides[1].texts,
        vec!["Q1".to_string(), "Q2".to_string()]
    );
    let imported = load_pptx(&patched).expect("reopen editor model");
    assert_eq!(
        imported.slides[1]
            .elements
            .iter()
            .filter_map(|element| element.content.text.as_deref())
            .collect::<Vec<_>>(),
        vec!["Q1", "Q2"]
    );
}
