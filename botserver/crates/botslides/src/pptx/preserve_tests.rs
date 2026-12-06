//! #3268 — the preserve path must cover every edit the UI offers: retyped
//! text, paragraph insert/delete, a moved or resized text box and a table cell.
//! Everything else is refused with a typed warning and the source package is
//! left untouched — never a silent regeneration.

use std::io::{Cursor, Read, Write};

use super::{
    model_slides, preserve_pptx, ModelSlide, ModelShape, ModelTable, PreservedPptx, SourceTexts,
};
use crate::ooxml::load_pptx_preserving;
use crate::ooxml::plan::GeometryPx;
use crate::ooxml::update_pptx_parts;
use crate::types::{PptxPatchReport, PptxPatchWarning};
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

const PX: i64 = 12_700;

fn text_box(x: i64, y: i64, width: i64, height: i64, paragraphs: &[&str], tx_box: bool) -> String {
    let flag = if tx_box { " txBox=\"1\"" } else { "" };
    let body: String = paragraphs
        .iter()
        .map(|text| format!("<a:p><a:r><a:t>{text}</a:t></a:r></a:p>"))
        .collect();
    format!(
        "<p:sp><p:nvSpPr><p:cNvSpPr{flag}/></p:nvSpPr>\
         <p:spPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm></p:spPr>\
         <p:txBody><a:bodyPr/>{body}</p:txBody></p:sp>",
        x * PX,
        y * PX,
        width * PX,
        height * PX
    )
}

fn cell(text: &str) -> String {
    format!(
        "<a:tc><a:txBody><a:p><a:r><a:t>{text}</a:t></a:r></a:p></a:txBody></a:tc>"
    )
}

fn table(rows: &[&[&str]]) -> String {
    let grid: String = (0..rows.first().map(|row| row.len()).unwrap_or(0))
        .map(|_| "<a:gridCol w=\"127000\"/>".to_string())
        .collect();
    let body: String = rows
        .iter()
        .map(|row| {
            let cells: String = row.iter().map(|text| cell(text)).collect();
            format!("<a:tr>{cells}</a:tr>")
        })
        .collect();
    format!(
        "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"254000\" cy=\"742000\"/></p:xfrm>\
         <a:graphic><a:graphicData><a:tbl><a:tblGrid>{grid}</a:tblGrid>{body}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>"
    )
}

fn slide_xml(body: &str) -> String {
    format!("<p:sld><p:cSld><p:spTree>{body}</p:spTree></p:cSld></p:sld>")
}

fn package(slides: &[String]) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (index, xml) in slides.iter().enumerate() {
            let name = format!("ppt/slides/slide{}.xml", index + 1);
            zip.start_file(name, options).expect("entry");
            zip.write_all(xml.as_bytes()).expect("write");
        }
        zip.finish().expect("finish");
    }
    buf.into_inner()
}

fn source(original: &[u8]) -> SourceTexts {
    SourceTexts::of(&load_pptx_preserving(original).expect("parse"))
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

fn shape(paragraphs: &[&str], rect: (f64, f64, f64, f64)) -> ModelShape {
    ModelShape {
        paragraphs: paragraphs.iter().map(|text| text.to_string()).collect(),
        rect: GeometryPx {
            x: rect.0,
            y: rect.1,
            width: rect.2,
            height: rect.3,
        },
    }
}

fn model(shapes: Vec<ModelShape>) -> ModelSlide {
    ModelSlide {
        shapes,
        tables: Vec::new(),
        pictures: 0,
        charts: 0,
        other: Vec::new(),
    }
}

fn untouched_report(original: &[u8]) -> PptxPatchReport {
    let imported = crate::pptx::load_pptx(original).expect("import");
    let model = model_slides(&imported);
    match preserve_pptx(original, &source(original), &model).expect("preserve") {
        PreservedPptx::Unchanged(bytes, report) => {
            assert_eq!(bytes, original, "an untouched deck keeps its bytes");
            report
        }
        other => panic!("an untouched deck must not be rewritten: {other:?}"),
    }
}

fn single_slide(body: &str) -> Vec<u8> {
    package(&[slide_xml(body)])
}

#[test]
fn an_untouched_import_saves_the_source_bytes() {
    let original = single_slide(&text_box(10, 20, 400, 100, &["Title", "Body"], true));
    let report = untouched_report(&original);
    assert!(report.warnings.is_empty(), "{report:?}");
    assert_eq!(report.preserved, 2, "both paragraphs are preserved");
    assert_eq!(report.re_emitted, 0);
}

#[test]
fn one_edited_paragraph_rewrites_only_that_paragraph() {
    let original = single_slide(&text_box(10, 20, 400, 100, &["Title", "Body"], true));
    let source = source(&original);
    let model = vec![model(vec![shape(
        &["Title", "Body edited"],
        (10.0, 20.0, 400.0, 100.0),
    )])];

    let patched = match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert_eq!(report.preserved, 1);
            assert_eq!(report.re_emitted, 1);
            assert_eq!(report.slides_patched, 1);
            assert!(report.warnings.is_empty());
            bytes
        }
        other => panic!("a text edit must patch: {other:?}"),
    };
    let xml = part(&patched, "ppt/slides/slide1.xml");
    assert!(xml.contains("Body edited"), "{xml}");
    assert!(xml.contains("<a:t>Title</a:t>"), "the other paragraph stays");
}

#[test]
fn an_added_paragraph_is_inserted_next_to_its_neighbour() {
    let original = single_slide(&text_box(10, 20, 400, 100, &["One", "Three"], true));
    let source = source(&original);
    let model = vec![model(vec![shape(
        &["One", "Two", "Three"],
        (10.0, 20.0, 400.0, 100.0),
    )])];

    let patched = match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert_eq!(report.preserved, 2, "the untouched bullets stay");
            assert_eq!(report.re_emitted, 1, "only the new bullet is written");
            bytes
        }
        other => panic!("an added paragraph must patch, not regenerate: {other:?}"),
    };
    let xml = part(&patched, "ppt/slides/slide1.xml");
    let order: Vec<usize> = ["One", "Two", "Three"]
        .iter()
        .map(|text| xml.find(text).expect("text present"))
        .collect();
    assert!(order[0] < order[1] && order[1] < order[2], "{xml}");
    assert_eq!(xml.matches("<a:p>").count(), 3, "{xml}");
}

#[test]
fn a_removed_paragraph_is_deleted_from_the_shape() {
    let original = single_slide(&text_box(10, 20, 400, 100, &["One", "Two", "Three"], true));
    let source = source(&original);
    let model = vec![model(vec![shape(
        &["One", "Three"],
        (10.0, 20.0, 400.0, 100.0),
    )])];

    let patched = match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert_eq!(report.preserved, 2);
            assert_eq!(report.re_emitted, 0, "a delete writes no paragraph");
            bytes
        }
        other => panic!("a deleted paragraph must patch: {other:?}"),
    };
    let xml = part(&patched, "ppt/slides/slide1.xml");
    assert!(!xml.contains(">Two<"), "{xml}");
    assert!(xml.contains(">One<") && xml.contains(">Three<"), "{xml}");
}

#[test]
fn a_moved_text_box_rewrites_only_its_rectangle() {
    let original = single_slide(&text_box(10, 20, 400, 100, &["Body"], true));
    let source = source(&original);
    let model = vec![model(vec![shape(
        &["Body"],
        (50.0, 20.0, 200.0, 120.0),
    )])];

    let patched = match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert_eq!(report.preserved, 1, "the text was not edited");
            assert_eq!(report.re_emitted, 0);
            assert_eq!(report.slides_patched, 1);
            bytes
        }
        other => panic!("a moved text box must patch: {other:?}"),
    };
    let xml = part(&patched, "ppt/slides/slide1.xml");
    assert!(xml.contains("<a:off x=\"635000\" y=\"254000\"/>"), "{xml}");
    assert!(xml.contains("<a:ext cx=\"2540000\" cy=\"1524000\"/>"), "{xml}");
    assert!(xml.contains("<a:t>Body</a:t>"), "text untouched");
}

#[test]
fn a_table_cell_edit_is_patched_in_place() {
    let original = single_slide(&table(&[&["Name", "Total"], &["Rice", "10"]]));
    let source = source(&original);
    let mut slide = model(Vec::new());
    slide.tables = vec![ModelTable {
        rows: vec![
            vec!["Name".to_string(), "Total".to_string()],
            vec!["Rice".to_string(), "12".to_string()],
        ],
    }];

    let patched = match preserve_pptx(&original, &source, &[slide]).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert_eq!(report.preserved, 3);
            assert_eq!(report.re_emitted, 1);
            bytes
        }
        other => panic!("a table cell edit must patch: {other:?}"),
    };
    let xml = part(&patched, "ppt/slides/slide1.xml");
    assert!(xml.contains("<a:t>12</a:t>"), "{xml}");
    assert!(xml.contains("<a:t>Rice</a:t>"), "the other cells stay");
}

#[test]
fn a_new_shape_is_refused_and_the_source_is_untouched() {
    let original = single_slide(&text_box(10, 20, 400, 100, &["Body"], true));
    let source = source(&original);
    let model = vec![model(vec![
        shape(&["Body"], (10.0, 20.0, 400.0, 100.0)),
        shape(&["New box"], (10.0, 200.0, 400.0, 100.0)),
    ])];

    match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(
                report.warnings,
                vec![PptxPatchWarning::ShapeCountChanged {
                    slide: 0,
                    source: 1,
                    model: 2
                }]
            );
            assert_eq!(report.warning_codes(), "shape_count_changed");
            assert_eq!(report.re_emitted, 0, "nothing was written");
        }
        other => panic!("an added shape must be refused, not regenerated: {other:?}"),
    }
    // The original bytes are still what a refused save must leave behind.
    assert_eq!(original, single_slide(&text_box(10, 20, 400, 100, &["Body"], true)));
}

#[test]
fn a_moved_grouped_shape_is_refused() {
    let grouped = format!(
        "<p:grpSp><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"127000\" cy=\"127000\"/>\
         <a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"127000\" cy=\"127000\"/></a:xfrm></p:grpSpPr>{}</p:grpSp>",
        text_box(10, 20, 400, 100, &["Body"], true)
    );
    let original = single_slide(&grouped);
    let source = source(&original);
    let model = vec![model(vec![shape(
        &["Body"],
        (50.0, 20.0, 400.0, 100.0),
    )])];

    match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "grouped_shape_geometry");
        }
        other => panic!("a grouped shape cannot be moved in slide coordinates: {other:?}"),
    }
}

#[test]
fn a_new_table_row_is_refused() {
    let original = single_slide(&table(&[&["Name", "Total"], &["Rice", "10"]]));
    let source = source(&original);
    let mut slide = model(Vec::new());
    slide.tables = vec![ModelTable {
        rows: vec![
            vec!["Name".to_string(), "Total".to_string()],
            vec!["Rice".to_string(), "10".to_string()],
            vec!["Beans".to_string(), "8".to_string()],
        ],
    }];

    match preserve_pptx(&original, &source, &[slide]).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(
                report.warnings,
                vec![PptxPatchWarning::TableStructureChanged {
                    slide: 0,
                    table: 0
                }]
            );
        }
        other => panic!("a new table row needs grid surgery: {other:?}"),
    }
}

#[test]
fn a_new_slide_is_refused() {
    let original = single_slide(&text_box(10, 20, 400, 100, &["Body"], true));
    let source = source(&original);
    let model = vec![
        model(vec![shape(&["Body"], (10.0, 20.0, 400.0, 100.0))]),
        model(vec![shape(&["Second"], (10.0, 20.0, 400.0, 100.0))]),
    ];

    match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(
                report.warnings,
                vec![PptxPatchWarning::SlideCountChanged {
                    source: 1,
                    model: 2
                }]
            );
        }
        other => panic!("a new slide needs part surgery: {other:?}"),
    }
}

#[test]
fn an_added_picture_is_refused() {
    let original = single_slide(&text_box(10, 20, 400, 100, &["Body"], true));
    let source = source(&original);
    let mut slide = model(vec![shape(&["Body"], (10.0, 20.0, 400.0, 100.0))]);
    slide.pictures = 1;

    match preserve_pptx(&original, &source, &[slide]).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(
                report.warnings,
                vec![PptxPatchWarning::ElementAdded {
                    slide: 0,
                    kind: "picture".to_string()
                }]
            );
        }
        other => panic!("an added picture cannot stay in a preserved package: {other:?}"),
    }
}

#[test]
fn the_patch_never_touches_an_unrelated_part() {
    let original = package(&[
        slide_xml(&text_box(10, 20, 400, 100, &["Body"], true)),
        slide_xml(&text_box(10, 20, 400, 100, &["Other"], true)),
    ]);
    let source = source(&original);
    let model = vec![
        model(vec![shape(&["Body edited"], (10.0, 20.0, 400.0, 100.0))]),
        model(vec![shape(&["Other"], (10.0, 20.0, 400.0, 100.0))]),
    ];
    let patched = match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Patched(bytes, _) => bytes,
        other => panic!("one edited slide must patch: {other:?}"),
    };
    assert_eq!(
        part(&patched, "ppt/slides/slide2.xml"),
        part(&original, "ppt/slides/slide2.xml"),
        "the untouched slide keeps its bytes"
    );
}

#[test]
fn the_report_counts_what_the_patch_did() {
    let original = single_slide(&text_box(10, 20, 400, 100, &["One", "Two"], true));
    let source = source(&original);
    let model = vec![model(vec![shape(
        &["One edited", "Two", "Three"],
        (10.0, 20.0, 400.0, 100.0),
    )])];
    let report = match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Patched(_, report) => report,
        other => panic!("one rewrite and one insert must patch: {other:?}"),
    };
    assert_eq!(report.preserved, 1);
    assert_eq!(report.re_emitted, 2);
    assert_eq!(report.slides_patched, 1);
    assert!(report.summary().contains("1 paragraph(s) preserved"));
}

#[test]
fn a_patched_package_still_scans_as_the_model() {
    // The patched package must read back as the model that produced it: a
    // re-save of the same deck then preserves instead of patching again.
    let original = single_slide(&text_box(10, 20, 400, 100, &["One", "Two"], true));
    let before = source(&original);
    let model = vec![model(vec![shape(
        &["One", "Two edited"],
        (50.0, 20.0, 400.0, 100.0),
    )])];
    let patched = match preserve_pptx(&original, &before, &model).expect("preserve") {
        PreservedPptx::Patched(bytes, _) => bytes,
        other => panic!("must patch: {other:?}"),
    };
    let again = source(&patched);
    assert_eq!(again.paragraphs, vec![vec!["One".to_string(), "Two edited".to_string()]]);
    let plan = update_pptx_parts(&patched, &[]).expect("empty plan");
    assert_eq!(plan.bytes, patched, "an empty plan keeps the package");
}
