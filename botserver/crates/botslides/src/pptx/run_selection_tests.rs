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
    target.content.text_run = Some(TextRunSelection { paragraph: 0, run: 1 });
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
    target.content.text_run = Some(TextRunSelection { paragraph: 0, run: 0 });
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
    model[0].shapes[0].run_selection = Some(TextRunSelection { paragraph: 0, run: 5 });
    match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "run_formatting_unsupported");
            assert_eq!(report.slides_patched, 0);
        }
        other => panic!("out-of-range run selection must refuse: {other:?}"),
    }
}
