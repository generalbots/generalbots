//! Shape-geometry, run-preservation and shape-identity slide patch tests.

use super::super::plan::{GeometryPx, ParagraphOp, ShapePatch, SlidePatch};
use super::super::update_pptx_parts;
use super::{identified_text_shape, package, part, slide_xml, text_shape};

#[test]
fn a_zero_height_line_stays_zero_height_when_moved() {
    let xml = slide_xml(&[text_shape(0, 0, 1_270_000, 0, &["Line"])]);
    let original = package(&[("ppt/slides/slide1.xml", &xml)]);
    let plan = SlidePatch {
        part: "ppt/slides/slide1.xml".to_string(),
        shapes: vec![ShapePatch {
            shape: 0,
            shape_id: None,
            paragraphs: Vec::new(),
            geometry: Some(GeometryPx {
                x: 10.0,
                y: 0.0,
                width: 100.0,
                height: 0.5,
            }),
            format: None,
        }],
        tables: Vec::new(),
    };
    let patched = update_pptx_parts(&original, &[plan]).expect("patch");
    let content = part(&patched.bytes, "ppt/slides/slide1.xml");
    assert!(content.contains("<a:off x=\"127000\" y=\"0\"/>"), "{content}");
    assert!(
        content.contains("<a:ext cx=\"1270000\" cy=\"0\"/>"),
        "the minimum UI extent must never be serialized as authored geometry: {content}"
    );
}

#[test]
fn a_multi_run_edit_inside_one_run_preserves_other_runs_and_properties() {
    let body = "<p:sp><p:spPr><a:xfrm><a:off x=\"127000\" y=\"254000\"/><a:ext cx=\"5080000\" cy=\"1270000\"/></a:xfrm></p:spPr>\
        <p:txBody><a:p><a:r><a:rPr b=\"1\" lang=\"en-US\"/><a:t>Bold </a:t></a:r>\
        <a:r><a:rPr i=\"1\" lang=\"pt-BR\"/><a:t>Q1</a:t></a:r></a:p></p:txBody></p:sp>";
    let xml = slide_xml(&[body.to_string()]);
    let original = package(&[("ppt/slides/slide1.xml", &xml)]);
    let plan = SlidePatch {
        part: "ppt/slides/slide1.xml".to_string(),
        shapes: vec![ShapePatch {
            shape: 0,
            shape_id: None,
            paragraphs: vec![ParagraphOp::Rewrite {
                index: 0,
                text: "Bold Q2".to_string(),
            }],
            geometry: None,
            format: None,
        }],
        tables: Vec::new(),
    };
    let patched = update_pptx_parts(&original, &[plan]).expect("patch");
    let content = part(&patched.bytes, "ppt/slides/slide1.xml");
    assert!(content.contains("<a:t>Q2</a:t>"), "{content}");
    assert!(content.contains("<a:t>Bold </a:t>"), "the first run is unchanged: {content}");
    assert!(content.contains("<a:rPr b=\"1\" lang=\"en-US\"/>"), "{content}");
    assert!(content.contains("<a:rPr i=\"1\" lang=\"pt-BR\"/>"), "run properties stay: {content}");
    assert_eq!(content.matches("<a:r>").count(), 2, "{content}");
}

#[test]
fn a_multi_run_edit_in_the_first_run_keeps_later_runs_verbatim() {
    let body = "<p:sp><p:txBody><a:p><a:r><a:rPr b=\"1\"/><a:t>Q1</a:t></a:r>\
        <a:r><a:t> &amp; notes</a:t></a:r></a:p></p:txBody></p:sp>";
    let xml = slide_xml(&[body.to_string()]);
    let original = package(&[("ppt/slides/slide1.xml", &xml)]);
    let plan = SlidePatch {
        part: "ppt/slides/slide1.xml".to_string(),
        shapes: vec![ShapePatch {
            shape: 0,
            shape_id: None,
            paragraphs: vec![ParagraphOp::Rewrite {
                index: 0,
                text: "Q2 & notes".to_string(),
            }],
            geometry: None,
            format: None,
        }],
        tables: Vec::new(),
    };
    let patched = update_pptx_parts(&original, &[plan]).expect("patch");
    let content = part(&patched.bytes, "ppt/slides/slide1.xml");
    assert!(content.contains("<a:t>Q2</a:t>"), "{content}");
    assert!(content.contains("<a:t> &amp; notes</a:t>"), "escaped second run stays: {content}");
}

#[test]
fn a_shape_patch_resolves_by_persisted_shape_id_not_positional_index() {
    let xml = slide_xml(&[
        identified_text_shape(10, 0, 0, 1_270_000, 127_000, &["First"]),
        identified_text_shape(20, 0, 127_000, 1_270_000, 127_000, &["Second"]),
    ]);
    let original = package(&[("ppt/slides/slide1.xml", &xml)]);
    let plan = SlidePatch {
        part: "ppt/slides/slide1.xml".to_string(),
        shapes: vec![ShapePatch {
            // Deliberately points at the positional index of shape id 10 while
            // carrying the persisted id of shape id 20.
            shape: 0,
            shape_id: Some(20),
            paragraphs: vec![ParagraphOp::Rewrite {
                index: 0,
                text: "Second edited".to_string(),
            }],
            geometry: None,
            format: None,
        }],
        tables: Vec::new(),
    };
    let patched = update_pptx_parts(&original, &[plan]).expect("patch");
    let content = part(&patched.bytes, "ppt/slides/slide1.xml");
    assert!(content.contains("<a:t>Second edited</a:t>"), "{content}");
    assert!(content.contains("<a:t>First</a:t>"), "positional index 0 must stay untouched: {content}");
    assert!(!content.contains(">Second<"), "{content}");
}

#[test]
fn a_shape_patch_with_a_missing_persisted_id_is_refused() {
    let xml = slide_xml(&[identified_text_shape(
        10,
        0,
        0,
        1_270_000,
        127_000,
        &["First"],
    )]);
    let original = package(&[("ppt/slides/slide1.xml", &xml)]);
    let plan = SlidePatch {
        part: "ppt/slides/slide1.xml".to_string(),
        shapes: vec![ShapePatch {
            shape: 0,
            shape_id: Some(99),
            paragraphs: vec![ParagraphOp::Rewrite {
                index: 0,
                text: "Changed".to_string(),
            }],
            geometry: None,
            format: None,
        }],
        tables: Vec::new(),
    };
    let error = update_pptx_parts(&original, &[plan]).expect_err("missing shape id must refuse");
    assert!(error.contains("shape id 99 is not in the source package"), "{error}");
}

#[test]
fn a_shape_patch_with_a_duplicate_persisted_id_is_refused() {
    let xml = slide_xml(&[
        identified_text_shape(7, 0, 0, 1_270_000, 127_000, &["First"]),
        identified_text_shape(7, 0, 127_000, 1_270_000, 127_000, &["Second"]),
    ]);
    let original = package(&[("ppt/slides/slide1.xml", &xml)]);
    let plan = SlidePatch {
        part: "ppt/slides/slide1.xml".to_string(),
        shapes: vec![ShapePatch {
            shape: 0,
            shape_id: Some(7),
            paragraphs: vec![ParagraphOp::Rewrite {
                index: 0,
                text: "Changed".to_string(),
            }],
            geometry: None,
            format: None,
        }],
        tables: Vec::new(),
    };
    let error = update_pptx_parts(&original, &[plan]).expect_err("duplicate shape id must refuse");
    assert!(error.contains("ambiguous"), "{error}");
}

#[test]
fn out_of_range_geometry_is_refused_instead_of_skipped() {
    let xml = slide_xml(&[text_shape(0, 0, 1_270_000, 127_000, &["Text"])]);
    let original = package(&[("ppt/slides/slide1.xml", &xml)]);
    let plan = SlidePatch {
        part: "ppt/slides/slide1.xml".to_string(),
        shapes: vec![ShapePatch {
            shape: 0,
            shape_id: None,
            paragraphs: Vec::new(),
            geometry: Some(GeometryPx {
                x: f64::NAN,
                y: 0.0,
                width: 100.0,
                height: 10.0,
            }),
            format: None,
        }],
        tables: Vec::new(),
    };
    let error = update_pptx_parts(&original, &[plan]).expect_err("NaN must be refused");
    assert!(error.contains("EMU range"), "{error}");
}
