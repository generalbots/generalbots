//! S02 #4694 — explicit run selection for multi-run paragraph edits.

use std::io::{Cursor, Read, Write};

use super::paragraphs::plan_shape;
use super::plan::{ParagraphOp, ShapePatch, SlidePatch};
use super::scan::scan_shapes;
use super::update_pptx_parts;
use crate::types::TextRunSelection;
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

const S1: &str = "ppt/slides/slide1.xml";

fn package(entries: &[(&str, &str)]) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (name, content) in entries {
            zip.start_file(*name, options).expect("entry");
            zip.write_all(content.as_bytes()).expect("write");
        }
        zip.finish().expect("finish");
    }
    buf.into_inner()
}

fn part(bytes: &[u8], name: &str) -> String {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let mut content = String::new();
    archive
        .by_name(name)
        .expect("part")
        .read_to_string(&mut content)
        .expect("read");
    content
}

fn slide_xml(body: &str) -> String {
    format!("<p:sld><p:cSld><p:spTree>{body}</p:spTree></p:cSld></p:sld>")
}

fn shape_xml(runs: &str) -> String {
    format!("<p:sp><p:txBody><a:p>{runs}</a:p></p:txBody></p:sp>")
}

fn apply(body: &str, run: Option<usize>, text: &str) -> Result<String, String> {
    let original = package(&[(S1, slide_xml(body).as_str())]);
    let plan = SlidePatch {
        part: S1.to_string(),
        shapes: vec![ShapePatch {
            shape: 0,
            shape_id: None,
            paragraphs: vec![ParagraphOp::Rewrite {
                index: 0,
                run,
                text: text.to_string(),
            }],
            geometry: None,
            format: None,
            fill: None,
        }],
        tables: Vec::new(),
    };
    match update_pptx_parts(&original, &[plan]) {
        Ok(patched) => Ok(part(&patched.bytes, S1)),
        Err(error) => Err(error),
    }
}

fn three_runs() -> String {
    shape_xml(
        "<a:r><a:rPr b=\"1\" lang=\"en-US\"/><a:t>Bold </a:t></a:r>\
         <a:r><a:rPr i=\"1\" lang=\"pt-BR\"/><a:t>Q1</a:t></a:r>\
         <a:r><a:rPr u=\"sng\"/><a:t> tail</a:t></a:r>",
    )
}

fn boundary_runs() -> String {
    shape_xml(
        "<a:r><a:rPr b=\"1\"/><a:t>Bold </a:t></a:r>\
         <a:r><a:rPr i=\"1\"/><a:t>plain</a:t></a:r>",
    )
}

#[test]
fn an_explicit_run_patch_changes_only_that_run_and_keeps_properties() {
    let content = apply(&three_runs(), Some(1), "Bold Q2 tail").expect("selected run patch");
    assert!(content.contains("<a:t>Bold </a:t>"), "{content}");
    assert!(content.contains("<a:t>Q2</a:t>"), "{content}");
    assert!(content.contains("<a:t> tail</a:t>"), "{content}");
    assert_eq!(content.matches("<a:r>").count(), 3, "{content}");
    assert!(content.contains("<a:rPr b=\"1\" lang=\"en-US\"/>"), "{content}");
    assert!(content.contains("<a:rPr i=\"1\" lang=\"pt-BR\"/>"), "{content}");
    assert!(content.contains("<a:rPr u=\"sng\"/>"), "{content}");
}

#[test]
fn an_ambiguous_boundary_insert_requires_explicit_run_selection() {
    let body = boundary_runs();
    let error = apply(&body, None, "Bold Xplain").expect_err("boundary insert is ambiguous");
    assert!(error.contains("ambiguous"), "{error}");
    assert!(error.contains("select a run explicitly"), "{error}");

    let first = apply(&body, Some(0), "Bold Xplain").expect("insert into run 0");
    assert!(first.contains("<a:t>Bold X</a:t>"), "{first}");
    assert!(first.contains("<a:t>plain</a:t>"), "{first}");
    assert!(first.contains("<a:rPr b=\"1\"/>") && first.contains("<a:rPr i=\"1\"/>"));

    let second = apply(&body, Some(1), "Bold Xplain").expect("insert into run 1");
    assert!(second.contains("<a:t>Bold </a:t>"), "{second}");
    assert!(second.contains("<a:t>Xplain</a:t>"), "{second}");
    assert!(second.contains("<a:rPr b=\"1\"/>") && second.contains("<a:rPr i=\"1\"/>"));

    let crossed = apply(&body, None, "Changed").expect_err("edit crosses runs");
    assert!(crossed.contains("spans multiple runs"), "{crossed}");
}

#[test]
fn out_of_range_and_mismatched_run_selection_are_refused() {
    let body = boundary_runs();
    let out_of_range = apply(&body, Some(2), "Bold changed").expect_err("run 2 does not exist");
    assert!(out_of_range.contains("run 2"), "{out_of_range}");
    assert!(out_of_range.contains("out of range"), "{out_of_range}");

    let mismatch = apply(&body, Some(1), "Changed plain").expect_err("edit is in run 0");
    assert!(mismatch.contains("selected run 1 does not contain"), "{mismatch}");
}

#[test]
fn planner_selects_the_unique_run_or_refuses_ambiguous_edits() {
    let shape = scan_shapes(&three_runs()).remove(0);
    let plan = plan_shape(&shape, &["Bold Q2 tail".to_string()], None);
    assert_eq!(
        plan.ops,
        vec![ParagraphOp::Rewrite {
            index: 0,
            run: Some(1),
            text: "Bold Q2 tail".to_string(),
        }]
    );
    assert_eq!(plan.re_emitted, 1);

    let ambiguous_shape = scan_shapes(&boundary_runs()).remove(0);
    let ambiguous = plan_shape(&ambiguous_shape, &["Bold Xplain".to_string()], None);
    assert!(ambiguous.ops.is_empty(), "ambiguous edits must not guess a run");
    assert_eq!(ambiguous.run_formatting_unsupported, Some(0));
}

#[test]
fn an_inferred_multi_run_edit_keeps_other_runs_and_properties() {
    let content = apply(&three_runs(), None, "Bold Q2 tail").expect("unique run inference");
    assert!(content.contains("<a:t>Bold </a:t>"), "{content}");
    assert!(content.contains("<a:t>Q2</a:t>"), "{content}");
    assert!(content.contains("<a:t> tail</a:t>"), "{content}");
    assert_eq!(content.matches("<a:r>").count(), 3, "{content}");
    assert!(content.contains("<a:rPr b=\"1\" lang=\"en-US\"/>"), "{content}");
    assert!(content.contains("<a:rPr i=\"1\" lang=\"pt-BR\"/>"), "{content}");
    assert!(content.contains("<a:rPr u=\"sng\"/>"), "{content}");
}

#[test]
fn an_inferred_first_run_edit_keeps_later_runs_verbatim() {
    let body = shape_xml(
        "<a:r><a:rPr b=\"1\"/><a:t>Q1</a:t></a:r>\
         <a:r><a:t> &amp; notes</a:t></a:r>",
    );
    let content = apply(&body, None, "Q2 & notes").expect("unique first-run inference");
    assert!(content.contains("<a:t>Q2</a:t>"), "{content}");
    assert!(content.contains("<a:t> &amp; notes</a:t>"), "{content}");
    assert!(content.contains("<a:rPr b=\"1\"/>"), "{content}");
}

#[test]
fn explicit_selection_resolves_an_ambiguous_boundary_insert() {
    let shape = scan_shapes(&boundary_runs()).remove(0);
    let plan = plan_shape(
        &shape,
        &["Bold Xplain".to_string()],
        Some(TextRunSelection { paragraph: 0, run: 1 }),
    );
    assert_eq!(
        plan.ops,
        vec![ParagraphOp::Rewrite {
            index: 0,
            run: Some(1),
            text: "Bold Xplain".to_string(),
        }]
    );
    assert!(plan.run_formatting_unsupported.is_none());
}

#[test]
fn planner_refuses_out_of_range_paragraph_or_run_selection() {
    let shape = scan_shapes(&three_runs()).remove(0);
    let bad_paragraph = plan_shape(
        &shape,
        &["Bold Q2 tail".to_string()],
        Some(TextRunSelection { paragraph: 3, run: 0 }),
    );
    assert!(bad_paragraph.ops.is_empty());
    assert_eq!(bad_paragraph.run_formatting_unsupported, Some(3));

    let bad_run = plan_shape(
        &shape,
        &["Bold Q2 tail".to_string()],
        Some(TextRunSelection { paragraph: 0, run: 2 }),
    );
    assert!(bad_run.ops.is_empty());
    assert_eq!(bad_run.run_formatting_unsupported, Some(0));

    let single = shape_xml("<a:r><a:t>Only</a:t></a:r>");
    let single_shape = scan_shapes(&single).remove(0);
    let bad_single = plan_shape(
        &single_shape,
        &["Edited".to_string()],
        Some(TextRunSelection { paragraph: 0, run: 1 }),
    );
    assert!(bad_single.ops.is_empty());
    assert_eq!(bad_single.run_formatting_unsupported, Some(0));
}


#[test]
fn a_run_edit_keeps_bullets_hyperlinks_line_breaks_end_properties_and_language() {
    let body = shape_xml(
        "<a:pPr marL=\"228600\" lvl=\"1\"><a:buChar char=\"\u{2022}\"/></a:pPr>\
         <a:r><a:rPr b=\"1\" lang=\"en-US\"><a:hlinkClick r:id=\"rId7\"/></a:rPr><a:t>Q1</a:t></a:r>\
         <a:br/><a:r><a:rPr i=\"1\" lang=\"pt-BR\"/><a:t>continued</a:t></a:r>\
         <a:endParaRPr lang=\"en-US\"/>",
    );
    let original = package(&[(S1, slide_xml(&body).as_str())]);
    let original_slide = part(&original, S1);
    let plan = SlidePatch {
        part: S1.to_string(),
        shapes: vec![ShapePatch {
            shape: 0,
            shape_id: None,
            paragraphs: vec![ParagraphOp::Rewrite {
                index: 0,
                run: Some(0),
                text: "Q2continued".to_string(),
            }],
            geometry: None,
            format: None,
            fill: None,
        }],
        tables: Vec::new(),
    };
    let patched = update_pptx_parts(&original, &[plan]).expect("selected rich run patch");
    let content = part(&patched.bytes, S1);
    assert_eq!(
        content,
        original_slide.replace("<a:t>Q1</a:t>", "<a:t>Q2</a:t>"),
        "only the selected run's text span may change"
    );
    for marker in [
        "<a:pPr marL=\"228600\" lvl=\"1\">",
        "<a:buChar char=\"\u{2022}\"/>",
        "<a:hlinkClick r:id=\"rId7\"/>",
        "<a:br/>",
        "<a:rPr b=\"1\" lang=\"en-US\">",
        "<a:rPr i=\"1\" lang=\"pt-BR\"/>",
        "<a:endParaRPr lang=\"en-US\"/>",
    ] {
        assert!(content.contains(marker), "run edit lost {marker}: {content}");
    }
}
