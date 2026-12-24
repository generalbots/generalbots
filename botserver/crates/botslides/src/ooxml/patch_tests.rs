//! Byte-level contract of the slide patch (#3268): which bytes may change and
//! which must not.

use std::io::{Cursor, Read, Write};

use super::plan::{GeometryPx, ParagraphOp, ShapePatch, SlidePatch};
use super::update_pptx_parts;
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

fn text_shape(x: i64, y: i64, cx: i64, cy: i64, paragraphs: &[&str]) -> String {
    let body: String = paragraphs
        .iter()
        .map(|text| {
            format!(
                "<a:p><a:pPr marL=\"228600\" lvl=\"1\"/><a:r><a:rPr b=\"1\" sz=\"2000\"/><a:t>{text}</a:t></a:r></a:p>"
            )
        })
        .collect();
    format!(
        "<p:sp><p:spPr><a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm></p:spPr>\
         <p:txBody><a:bodyPr/>{body}</p:txBody></p:sp>"
    )
}

fn slide_xml(shapes: &[String]) -> String {
    format!(
        "<p:sld><p:cSld><p:spTree>{}</p:spTree></p:cSld></p:sld>",
        shapes.join("")
    )
}

fn identified_text_shape(
    id: u32,
    x: i64,
    y: i64,
    cx: i64,
    cy: i64,
    paragraphs: &[&str],
) -> String {
    text_shape(x, y, cx, cy, paragraphs).replace(
        "<p:sp><p:spPr>",
        &format!(
            "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"Box {id}\"/></p:nvSpPr><p:spPr>"
        ),
    )
}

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

fn shape_count(xml: &str) -> usize {
    xml.matches("<a:p>").count()
}

#[test]
fn only_the_planned_part_changes() {
    let one = slide_xml(&[text_shape(0, 0, 5_080_000, 1_270_000, &["One"])]);
    let two = slide_xml(&[text_shape(0, 0, 5_080_000, 1_270_000, &["Two"])]);
    let original = package(&[
        ("ppt/slides/slide1.xml", &one),
        ("ppt/slides/slide2.xml", &two),
        ("ppt/theme/theme1.xml", "<a:theme/>"),
    ]);
    let plan = SlidePatch {
        part: "ppt/slides/slide2.xml".to_string(),
        shapes: vec![ShapePatch {
            shape: 0,
            shape_id: None,
            paragraphs: vec![ParagraphOp::Rewrite {
                index: 0,
                text: "Two edited".to_string(),
            }],
            geometry: None,
            format: None,
        }],
        tables: Vec::new(),
    };
    let patched = update_pptx_parts(&original, &[plan]).expect("patch");

    assert_eq!(patched.slides_patched, 1);
    assert_eq!(part(&patched.bytes, "ppt/slides/slide1.xml"), one);
    assert_eq!(part(&patched.bytes, "ppt/theme/theme1.xml"), "<a:theme/>");
    assert!(part(&patched.bytes, "ppt/slides/slide2.xml").contains("Two edited"));
}

#[test]
fn an_inserted_paragraph_inherits_its_neighbour_formatting() {
    let xml = slide_xml(&[text_shape(
        0,
        0,
        5_080_000,
        1_270_000,
        &["First", "Second"],
    )]);
    let original = package(&[("ppt/slides/slide1.xml", &xml)]);
    let plan = SlidePatch {
        part: "ppt/slides/slide1.xml".to_string(),
        shapes: vec![ShapePatch {
            shape: 0,
            shape_id: None,
            paragraphs: vec![ParagraphOp::Insert {
                anchor: 0,
                after: true,
                text: "Inserted".to_string(),
            }],
            geometry: None,
            format: None,
        }],
        tables: Vec::new(),
    };
    let patched = update_pptx_parts(&original, &[plan]).expect("patch");
    let content = part(&patched.bytes, "ppt/slides/slide1.xml");

    assert_eq!(shape_count(&content), 3, "one paragraph was added");
    let inserted = content
        .split("</a:p>")
        .find(|chunk| chunk.contains("Inserted"))
        .expect("the new paragraph");
    assert!(
        inserted.contains("<a:pPr marL=\"228600\" lvl=\"1\"/>"),
        "the new bullet keeps the paragraph properties: {inserted}"
    );
    assert!(
        inserted.contains("<a:rPr b=\"1\" sz=\"2000\"/>"),
        "the new run keeps the run properties: {inserted}"
    );
    let order: Vec<usize> = ["First", "Inserted", "Second"]
        .iter()
        .map(|text| content.find(text).expect("text present"))
        .collect();
    assert!(order[0] < order[1] && order[1] < order[2], "model order kept");
}

#[test]
fn a_removed_paragraph_leaves_the_others_verbatim() {
    let kept_first = "<a:p><a:r><a:t>First</a:t></a:r></a:p>";
    let kept_last = "<a:p><a:r><a:t>Last</a:t></a:r></a:p>";
    let xml = slide_xml(&[format!(
        "<p:sp><p:txBody>{kept_first}<a:p><a:r><a:t>Gone</a:t></a:r></a:p>{kept_last}</p:txBody></p:sp>"
    )]);
    let original = package(&[("ppt/slides/slide1.xml", &xml)]);
    let plan = SlidePatch {
        part: "ppt/slides/slide1.xml".to_string(),
        shapes: vec![ShapePatch {
            shape: 0,
            shape_id: None,
            paragraphs: vec![ParagraphOp::Remove { index: 1 }],
            geometry: None,
            format: None,
        }],
        tables: Vec::new(),
    };
    let patched = update_pptx_parts(&original, &[plan]).expect("patch");
    let content = part(&patched.bytes, "ppt/slides/slide1.xml");

    assert!(!content.contains("Gone"), "{content}");
    assert!(content.contains(kept_first), "the other paragraphs stay: {content}");
    assert!(content.contains(kept_last));
}

#[test]
fn a_moved_shape_writes_only_the_rectangle_numbers() {
    let xml = slide_xml(&[text_shape(
        127_000,
        254_000,
        5_080_000,
        1_270_000,
        &["Text"],
    )]);
    let original = package(&[("ppt/slides/slide1.xml", &xml)]);
    let plan = SlidePatch {
        part: "ppt/slides/slide1.xml".to_string(),
        shapes: vec![ShapePatch {
            shape: 0,
            shape_id: None,
            paragraphs: Vec::new(),
            // Pixels: 50/20 at 200x100 (the source is 10/20 at 400x100).
            geometry: Some(GeometryPx {
                x: 50.0,
                y: 20.0,
                width: 200.0,
                height: 100.0,
            }),
            format: None,
        }],
        tables: Vec::new(),
    };
    let patched = update_pptx_parts(&original, &[plan]).expect("patch");
    let content = part(&patched.bytes, "ppt/slides/slide1.xml");

    assert!(content.contains("<a:off x=\"635000\" y=\"254000\"/>"), "{content}");
    assert!(content.contains("<a:ext cx=\"2540000\" cy=\"1270000\"/>"), "{content}");
    assert!(content.contains("<a:t>Text</a:t>"), "text untouched");
}

#[test]
fn a_plan_that_resolves_to_nothing_keeps_the_package() {
    let xml = slide_xml(&[text_shape(0, 0, 5_080_000, 1_270_000, &["Same"])]);
    let original = package(&[("ppt/slides/slide1.xml", &xml)]);
    let plan = SlidePatch {
        part: "ppt/slides/slide1.xml".to_string(),
        shapes: vec![ShapePatch {
            shape: 0,
            shape_id: None,
            paragraphs: vec![ParagraphOp::Rewrite {
                index: 0,
                text: "Same".to_string(),
            }],
            geometry: None,
            format: None,
        }],
        tables: Vec::new(),
    };
    let patched = update_pptx_parts(&original, &[plan]).expect("patch");
    assert_eq!(patched.slides_patched, 0);
    assert_eq!(patched.bytes, original, "an unchanged save keeps the bytes");
}

#[test]
fn moving_one_editor_pixel_writes_exactly_12700_emu_and_is_idempotent() {
    let xml = slide_xml(&[text_shape(127_000, 254_000, 5_080_000, 1_270_000, &["Text"])]);
    let original = package(&[("ppt/slides/slide1.xml", &xml)]);
    let geometry = GeometryPx {
        x: 11.0,
        y: 20.0,
        width: 400.0,
        height: 100.0,
    };
    let plan = SlidePatch {
        part: "ppt/slides/slide1.xml".to_string(),
        shapes: vec![ShapePatch {
            shape: 0,
            shape_id: None,
            paragraphs: Vec::new(),
            geometry: Some(geometry),
            format: None,
        }],
        tables: Vec::new(),
    };
    let patched = update_pptx_parts(&original, &[plan]).expect("patch");
    let content = part(&patched.bytes, "ppt/slides/slide1.xml");
    assert!(content.contains("<a:off x=\"139700\" y=\"254000\"/>"), "{content}");
    assert!(content.contains("<a:ext cx=\"5080000\" cy=\"1270000\"/>"), "{content}");

    let again = update_pptx_parts(
        &patched.bytes,
        &[SlidePatch {
            part: "ppt/slides/slide1.xml".to_string(),
            shapes: vec![ShapePatch {
                shape: 0,
                shape_id: None,
                paragraphs: Vec::new(),
                geometry: Some(geometry),
                format: None,
            }],
            tables: Vec::new(),
        }],
    )
    .expect("second patch");
    assert_eq!(
        again.bytes, patched.bytes,
        "a repeated save of the same position must not drift"
    );
}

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
