//! #3268 — structural edits are patched into the original package: a shape the
//! editor added or removed, and a table whose row/column count changed.
//!
//! Both used to be typed refusals (`shape_count_changed`,
//! `table_structure_changed`) that forced a full regeneration of the deck. The
//! package already holds the XML they need, so the patch clones the nearest
//! source slot and writes the model's text and rectangle into the copy.

use super::preserve::{preserve_pptx, PreservedPptx};
use super::test_support::{full_deck, model, part, shape, source_of, table, text_box};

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
