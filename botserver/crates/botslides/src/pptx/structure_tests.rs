//! #3268 — structural edits are patched into the original package: a shape the
//! editor added or removed, and a table whose row/column count changed.
//!
//! Both used to be typed refusals (`shape_count_changed`,
//! `table_structure_changed`) that forced a full regeneration of the deck. The
//! package already holds the XML they need, so the patch clones the nearest
//! source slot and writes the model's text and rectangle into the copy.

use super::preserve::{preserve_pptx, PreservedPptx};
use super::shape_plan::plan_shapes;
use super::test_support::{full_deck, model, part, shape, source_of, table, text_box};
use crate::ooxml::{
    update_pptx_parts_and_structure, GeometryPx, ShapeInsert, ShapeRemoval, ShapeStructure,
    SlideStructure,
};
use crate::types::PptxPatchReport;

const SLIDE1: &str = "ppt/slides/slide1.xml";

fn rect() -> (f64, f64, f64, f64) {
    (10.0, 20.0, 400.0, 100.0)
}

fn identified_box(id: u32, text: &str, y: i64) -> String {
    text_box(10, y, 400, 100, &[text], true).replace(
        "<p:sp><p:nvSpPr>",
        &format!("<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"Box {id}\"/>"),
    )
}

fn shape_structure(removed: Vec<ShapeRemoval>, inserted: Vec<ShapeInsert>) -> SlideStructure {
    SlideStructure {
        part: SLIDE1.to_string(),
        shapes: ShapeStructure { inserted, removed },
        tables: Vec::new(),
        groups: Vec::new(),
    }
}

fn insert_at(anchor: usize, anchor_id: Option<u32>, after: bool, text: &str) -> ShapeInsert {
    ShapeInsert {
        anchor,
        anchor_id,
        after,
        paragraphs: vec![text.to_string()],
        geometry: None,
        format: None,
        fill: None,
    }
}

fn two_identified_boxes(first_id: u32, second_id: u32) -> Vec<u8> {
    let body = format!("{}{}", identified_box(first_id, "First", 20), identified_box(second_id, "Second", 200));
    full_deck(&[&body], &[None])
}

#[test]
fn a_new_shape_is_patched_as_a_clone_of_its_neighbour() {
    let original = full_deck(&[&text_box(10, 20, 400, 100, &["Body"], true)], &[None]);
    let patched = match preserve_pptx(
        &original,
        &source_of(&original),
        &[model(vec![
            shape(&["Body"], (10.0, 20.0, 400.0, 100.0)),
            shape(&["New box"], (10.0, 200.0, 400.0, 100.0)),
        ])],
    )
    .expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            assert_eq!(report.re_emitted, 1, "one new shape paragraph");
            bytes
        }
        other => panic!("an added shape must patch, not regenerate: {other:?}"),
    };
    let xml = part(&patched, "ppt/slides/slide1.xml");
    assert_eq!(xml.matches("<p:sp>").count(), 2, "one shape was added: {xml}");
    assert!(xml.contains("<a:t>Body</a:t>"), "the original shape stays: {xml}");
    let added = xml
        .split("<p:sp>")
        .find(|block| block.contains("New box"))
        .unwrap_or_else(|| panic!("the new shape is in the package: {xml}"));
    assert!(
        added.contains("txBox=\"1\""),
        "the clone keeps the anchor's text-box frame: {added}"
    );
    assert!(
        added.contains("<a:off x=\"127000\" y=\"2540000\"/>"),
        "the clone takes the model rectangle: {added}"
    );
}

#[test]
fn a_new_shape_with_a_different_rotation_is_refused() {
    let original = full_deck(&[&text_box(10, 20, 400, 100, &["Body"], true)], &[None]);
    let mut added = shape(&["Rotated"], (10.0, 200.0, 400.0, 100.0));
    added.rotation = 30.0;
    match preserve_pptx(
        &original,
        &source_of(&original),
        &[model(vec![
            shape(&["Body"], (10.0, 20.0, 400.0, 100.0)),
            added,
        ])],
    )
    .expect("preserve")
    {
        PreservedPptx::Refused(report) => assert_eq!(
            report.warning_codes(),
            "shape_rotation_unsupported",
            "a rotated inserted shape cannot inherit the anchor rotation"
        ),
        other => panic!("a rotated new shape must be refused: {other:?}"),
    }
}

#[test]
fn a_removed_shape_drops_only_that_shape() {
    let original = full_deck(
        &[&text_box(10, 20, 400, 100, &["Keep", "Gone"], true)],
        &[None],
    );
    let patched = match preserve_pptx(
        &original,
        &source_of(&original),
        &[model(vec![shape(&["Keep"], (10.0, 20.0, 400.0, 100.0))])],
    )
    .expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            bytes
        }
        other => panic!("a deleted shape must patch, not regenerate: {other:?}"),
    };
    let xml = part(&patched, "ppt/slides/slide1.xml");
    assert!(!xml.contains("Gone"), "the deleted paragraph is gone: {xml}");
    assert!(xml.contains("Keep"), "{xml}");
}

#[test]
fn a_new_table_row_rebuilds_only_the_table() {
    let original = full_deck(&[&table(&[&["Name", "Total"], &["Rice", "10"]])], &[None]);
    let mut slide = model(Vec::new());
    slide.tables = vec![super::model::ModelTable {
        rows: vec![
            vec!["Name".to_string(), "Total".to_string()],
            vec!["Rice".to_string(), "10".to_string()],
            vec!["Beans".to_string(), "8".to_string()],
        ],
    }];
    let patched = match preserve_pptx(&original, &source_of(&original), &[slide]).expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            // The rebuilt grid is reported as re-emitted cells; the exact
            // preserved/re-emitted split of a rebuild is still being tuned.
            assert!(
                report.re_emitted >= 2,
                "the two new cells are counted: {report:?}"
            );
            bytes
        }
        other => panic!("a new table row must patch, not regenerate: {other:?}"),
    };
    let xml = part(&patched, "ppt/slides/slide1.xml");
    assert_eq!(xml.matches("<a:tr").count(), 3, "one row added: {xml}");
    assert!(xml.contains("<a:t>Beans</a:t>"), "{xml}");
    // The surviving row keeps its exact cell XML, not a re-rendered copy.
    assert!(
        xml.contains(
            "<a:tc><a:txBody><a:p><a:r><a:t>Rice</a:t></a:r></a:p></a:txBody></a:tc>"
        ),
        "the untouched cells keep their bytes: {xml}"
    );
    assert_eq!(
        xml.matches("<a:gridCol").count(),
        2,
        "a row edit keeps the column count: {xml}"
    );
}

#[test]
fn a_new_table_column_rebuilds_the_grid_and_the_frame_width() {
    let original = full_deck(&[&table(&[&["Name", "Total"], &["Rice", "10"]])], &[None]);
    let mut slide = model(Vec::new());
    slide.tables = vec![super::model::ModelTable {
        rows: vec![
            vec!["Name".to_string(), "Total".to_string(), "Note".to_string()],
            vec!["Rice".to_string(), "10".to_string(), "ok".to_string()],
        ],
    }];
    let patched = match preserve_pptx(&original, &source_of(&original), &[slide]).expect("preserve")
    {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            bytes
        }
        other => panic!("a new table column must patch, not regenerate: {other:?}"),
    };
    let xml = part(&patched, "ppt/slides/slide1.xml");
    assert_eq!(xml.matches("<a:gridCol").count(), 3, "one column added: {xml}");
    assert!(xml.contains("<a:t>Note</a:t>"), "{xml}");
    assert!(
        xml.contains("<a:ext cx=\"381000\""),
        "the frame follows the wider grid: {xml}"
    );
}

#[test]
fn a_deleted_table_row_and_column_rebuild_the_grid() {
    let original = full_deck(
        &[&table(&[
            &["Name", "Total", "Note"],
            &["Rice", "10", "ok"],
            &["Beans", "8", "ok"],
        ])],
        &[None],
    );
    let mut slide = model(Vec::new());
    slide.tables = vec![super::model::ModelTable {
        rows: vec![
            vec!["Name".to_string(), "Total".to_string()],
            vec!["Rice".to_string(), "10".to_string()],
        ],
    }];
    match preserve_pptx(&original, &source_of(&original), &[slide]).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            let xml = part(&bytes, "ppt/slides/slide1.xml");
            assert_eq!(xml.matches("<a:tr").count(), 2, "one row dropped: {xml}");
            assert_eq!(xml.matches("<a:tc>").count(), 4, "one column dropped: {xml}");
            assert!(!xml.contains("Beans"), "{xml}");
            assert!(!xml.contains("Note"), "{xml}");
        }
        other => panic!("a shrunken table must patch, not regenerate: {other:?}"),
    }
}

#[test]
fn a_table_with_merged_cells_refuses_a_grid_edit() {
    let merged = "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"254000\" cy=\"742000\"/></p:xfrm>\
         <a:graphic><a:graphicData><a:tbl><a:tblGrid><a:gridCol w=\"127000\"/><a:gridCol w=\"127000\"/></a:tblGrid>\
         <a:tr><a:tc gridSpan=\"2\"><a:txBody><a:p><a:r><a:t>Name</a:t></a:r></a:p></a:txBody></a:tc></a:tr>\
         <a:tr><a:tc><a:txBody><a:p><a:r><a:t>Rice</a:t></a:r></a:p></a:txBody></a:tc>\
         <a:tc><a:txBody><a:p><a:r><a:t>10</a:t></a:r></a:p></a:txBody></a:tc></a:tr></a:tbl>\
         </a:graphicData></a:graphic></p:graphicFrame>";
    let original = full_deck(&[merged], &[None]);
    let mut slide = model(Vec::new());
    // One extra row makes the grid change, which is what a merge forbids.
    slide.tables = vec![super::model::ModelTable {
        rows: vec![
            vec!["Name".to_string(), "Name".to_string()],
            vec!["Rice".to_string(), "10".to_string()],
            vec!["Beans".to_string(), "8".to_string()],
        ],
    }];
    match preserve_pptx(&original, &source_of(&original), &[slide]).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "table_grid_merged");
        }
        other => panic!("a merged grid cannot be rebuilt: {other:?}"),
    }
}

#[test]
fn a_moved_grouped_shape_is_refused() {
    let grouped = format!(
        "<p:grpSp><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"127000\" cy=\"127000\"/>\
         <a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"127000\" cy=\"127000\"/></a:xfrm></p:grpSpPr>{}</p:grpSp>",
        text_box(10, 20, 400, 100, &["Body"], true)
    );
    let original = full_deck(&[&grouped], &[None]);
    match preserve_pptx(
        &original,
        &source_of(&original),
        &[model(vec![shape(&["Body"], (50.0, 20.0, 400.0, 100.0))])],
    )
    .expect("preserve")
    {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "grouped_shape_geometry");
        }
        other => panic!("a grouped shape cannot be moved: {other:?}"),
    }
}

#[test]
fn a_new_table_row_is_refused_when_it_has_no_cell_to_clone() {
    // A table whose only row is a merged span: the new row would land in a grid
    // the patch refuses to rebuild.
    let merged = "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"127000\" cy=\"742000\"/></p:xfrm>\
         <a:graphic><a:graphicData><a:tbl><a:tblGrid><a:gridCol w=\"127000\"/></a:tblGrid>\
         <a:tr><a:tc rowSpan=\"2\"><a:txBody><a:p><a:r><a:t>Name</a:t></a:r></a:p></a:txBody></a:tc></a:tr>\
         </a:tbl></a:graphicData></a:graphic></p:graphicFrame>";
    let original = full_deck(&[merged], &[None]);
    let mut slide = model(Vec::new());
    slide.tables = vec![super::model::ModelTable {
        rows: vec![vec!["Name".to_string()], vec!["Beans".to_string()]],
    }];
    match preserve_pptx(&original, &source_of(&original), &[slide]).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "table_grid_merged");
        }
        other => panic!("a spanned table cannot be rebuilt: {other:?}"),
    }
}

#[test]
fn persisted_shape_ids_take_precedence_over_positional_anchors() {
    let original = two_identified_boxes(10, 20);
    let removal = shape_structure(
        vec![ShapeRemoval {
            shape: 0,
            shape_id: Some(20),
        }],
        Vec::new(),
    );
    let patched = update_pptx_parts_and_structure(&original, &[], &[removal])
        .expect("id-addressed removal");
    let xml = part(&patched.bytes, SLIDE1);
    assert!(xml.contains("First"), "First stays: {xml}");
    assert!(!xml.contains("Second"), "id 20 is removed despite shape 0: {xml}");

    let insertion = shape_structure(
        Vec::new(),
        vec![insert_at(0, Some(20), true, "Inserted after id 20")],
    );
    let patched = update_pptx_parts_and_structure(&original, &[], &[insertion])
        .expect("id-addressed insertion");
    let xml = part(&patched.bytes, SLIDE1);
    let second = xml.find("Second").expect("second shape kept");
    let inserted = xml.find("Inserted after id 20").expect("new shape written");
    assert!(inserted > second, "anchor id 20 wins over positional 0: {xml}");
}

#[test]
fn legacy_positional_anchors_are_used_only_when_the_id_is_explicitly_absent() {
    let original = two_identified_boxes(10, 20);
    let removal = shape_structure(
        vec![ShapeRemoval {
            shape: 0,
            shape_id: None,
        }],
        Vec::new(),
    );
    let patched = update_pptx_parts_and_structure(&original, &[], &[removal])
        .expect("legacy positional removal");
    let xml = part(&patched.bytes, SLIDE1);
    assert!(!xml.contains("First"), "position 0 is removed: {xml}");
    assert!(xml.contains("Second"), "position 1 stays: {xml}");

    let insertion = shape_structure(
        Vec::new(),
        vec![insert_at(1, None, false, "Inserted before position 1")],
    );
    let patched = update_pptx_parts_and_structure(&original, &[], &[insertion])
        .expect("legacy positional insertion");
    let xml = part(&patched.bytes, SLIDE1);
    let new_shape = xml.find("Inserted before position 1").expect("new shape written");
    let second = xml.find("Second").expect("second shape kept");
    assert!(new_shape < second, "anchor position 1 with after=false: {xml}");
}

#[test]
fn missing_or_duplicated_persisted_shape_ids_fail_closed() {
    let original = two_identified_boxes(10, 20);
    let cases = [
        (
            "missing removal id",
            shape_structure(
                vec![ShapeRemoval {
                    shape: 0,
                    shape_id: Some(99),
                }],
                Vec::new(),
            ),
        ),
        (
            "missing insert anchor id",
            shape_structure(Vec::new(), vec![insert_at(0, Some(99), true, "New")]),
        ),
    ];
    for (label, structure) in cases {
        let error = match update_pptx_parts_and_structure(&original, &[], &[structure]) {
            Ok(_) => panic!("{label} must fail"),
            Err(error) => error,
        };
        assert!(error.contains("shape id 99 is not in the source package"), "{label}: {error}");
    }

    let duplicated = two_identified_boxes(7, 7);
    let duplicate_cases = [
        (
            "duplicate removal id",
            shape_structure(
                vec![ShapeRemoval {
                    shape: 0,
                    shape_id: Some(7),
                }],
                Vec::new(),
            ),
        ),
        (
            "duplicate insert anchor id",
            shape_structure(Vec::new(), vec![insert_at(0, Some(7), true, "New")]),
        ),
    ];
    for (label, structure) in duplicate_cases {
        let error = match update_pptx_parts_and_structure(&duplicated, &[], &[structure]) {
            Ok(_) => panic!("{label} must fail"),
            Err(error) => error,
        };
        assert!(
            error.contains("duplicate p:cNvPr/@id 7 is ambiguous because it appears more than once"),
            "{label}: {error}"
        );
    }
}

#[test]
fn planned_shape_structure_carries_persisted_ids_for_removal_and_insert() {
    let original = two_identified_boxes(10, 20);
    let source = source_of(&original);
    let model_slide = model(vec![
        shape(&["Second"], (10.0, 200.0, 400.0, 100.0)),
        shape(&["Third"], (10.0, 400.0, 400.0, 100.0)),
    ]);
    let mut report = PptxPatchReport::new();
    let planned = plan_shapes(0, &source.slides[0], &model_slide, &mut report)
        .expect("shape structure plan");
    assert_eq!(
        planned.structure.removed,
        vec![ShapeRemoval {
            shape: 0,
            shape_id: Some(10),
        }]
    );
    assert_eq!(planned.structure.inserted.len(), 1);
    assert_eq!(planned.structure.inserted[0].anchor, 1);
    assert_eq!(planned.structure.inserted[0].anchor_id, Some(20));
}
